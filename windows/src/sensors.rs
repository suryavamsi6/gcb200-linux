use std::process::Command;
use std::time::{Duration, Instant};

use crate::pawnio::PawnIo;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu_c: Option<f32>,
    pub gpu_c: Option<f32>,
    pub cpu_source: Option<String>,
    pub gpu_source: Option<String>,
}

pub struct Sensors {
    cached: Reading,
    refreshed_at: Option<Instant>,
    cpu_override: Option<f32>,
    gpu_override: Option<f32>,
    next_acpi_probe: Option<Instant>,
    next_cpu_monitor_probe: Option<Instant>,
    next_gpu_monitor_probe: Option<Instant>,
    pawnio: Option<PawnIo>,
    next_pawnio_probe: Option<Instant>,
}

impl Sensors {
    pub fn new(cpu_override: Option<f32>, gpu_override: Option<f32>) -> Self {
        Self {
            cached: Reading::default(),
            refreshed_at: None,
            cpu_override: cpu_override.or_else(|| env_temp("GCB200_CPU_TEMP")),
            gpu_override: gpu_override.or_else(|| env_temp("GCB200_GPU_TEMP")),
            next_acpi_probe: None,
            next_cpu_monitor_probe: None,
            next_gpu_monitor_probe: None,
            pawnio: None,
            next_pawnio_probe: None,
        }
    }

    pub fn refresh(&mut self) -> Reading {
        self.refreshed_at = None;
        self.poll()
    }

    pub fn poll(&mut self) -> Reading {
        let refresh_after = Duration::from_secs(2);
        if self
            .refreshed_at
            .is_some_and(|instant| instant.elapsed() < refresh_after)
        {
            return self.cached.clone();
        }

        let cpu = if let Some(value) = self.cpu_override {
            Some((value, "manual override".to_string()))
        } else {
            self.cpu_temperature()
        };
        let gpu = if let Some(value) = self.gpu_override {
            Some((value, "manual override".to_string()))
        } else {
            self.gpu_temperature()
        };
        let (cpu_c, cpu_source) = cpu
            .map(|(value, source)| (Some(value), Some(source)))
            .unwrap_or((None, None));
        let (gpu_c, gpu_source) = gpu
            .map(|(value, source)| (Some(value), Some(source)))
            .unwrap_or((None, None));
        self.cached = Reading {
            cpu_c,
            gpu_c,
            cpu_source,
            gpu_source,
        };
        self.refreshed_at = Some(Instant::now());
        self.cached.clone()
    }

    fn cpu_temperature(&mut self) -> Option<(f32, String)> {
        if probe_due(self.next_pawnio_probe) {
            if self.pawnio.is_none() {
                self.pawnio = PawnIo::open();
                self.next_pawnio_probe = self.pawnio.is_none().then(probe_backoff);
            }
            if let Some(value) = self
                .pawnio
                .as_ref()
                .and_then(|pawnio| pawnio.amd_cpu_temperature())
            {
                return Some((value, "PawnIO AMD SMN".to_string()));
            }
        }

        if probe_due(self.next_cpu_monitor_probe) {
            if let Some(reading) = monitor_temperature("cpu") {
                self.next_cpu_monitor_probe = None;
                return Some(reading);
            }
            self.next_cpu_monitor_probe = Some(probe_backoff());
        }

        if probe_due(self.next_acpi_probe) {
            if let Some(reading) = acpi_cpu_temperature() {
                self.next_acpi_probe = None;
                return Some(reading);
            }
            self.next_acpi_probe = Some(probe_backoff());
        }
        None
    }

    fn gpu_temperature(&mut self) -> Option<(f32, String)> {
        if let Some(reading) = nvidia_gpu_temperature() {
            return Some(reading);
        }
        if probe_due(self.next_gpu_monitor_probe) {
            if let Some(reading) = monitor_temperature("gpu") {
                self.next_gpu_monitor_probe = None;
                return Some(reading);
            }
            self.next_gpu_monitor_probe = Some(probe_backoff());
        }
        None
    }
}

fn probe_due(next_probe: Option<Instant>) -> bool {
    next_probe.is_none_or(|instant| Instant::now() >= instant)
}

fn probe_backoff() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn env_temp(name: &str) -> Option<f32> {
    std::env::var(name).ok()?.trim().parse::<f32>().ok()
}

fn acpi_cpu_temperature() -> Option<(f32, String)> {
    let script = r#"
$zones = @(Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue)
if ($zones.Count -gt 0) {
  $value = (($zones | Measure-Object -Property CurrentTemperature -Maximum).Maximum / 10.0) - 273.15
  $value.ToString([System.Globalization.CultureInfo]::InvariantCulture)
}
"#;
    let output = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )?;
    parse_first_float(&output)
        .filter(|value| (-20.0..=125.0).contains(value))
        .map(|value| (value, "ACPI thermal zone".to_string()))
}

fn nvidia_gpu_temperature() -> Option<(f32, String)> {
    let nvidia = run_hidden(
        "nvidia-smi.exe",
        &[
            "--query-gpu=temperature.gpu",
            "--format=csv,noheader,nounits",
        ],
    )
    .and_then(|output| parse_first_float(&output));
    nvidia.map(|value| (value, "nvidia-smi".to_string()))
}

fn monitor_temperature(kind: &str) -> Option<(f32, String)> {
    let script = format!(
        r#"
$rows = @()
foreach ($ns in 'root\LibreHardwareMonitor', 'root\OpenHardwareMonitor') {{
  $rows = @(Get-CimInstance -Namespace $ns -ClassName Sensor -ErrorAction SilentlyContinue |
    Where-Object {{ $_.SensorType -eq 'Temperature' -and $_.Parent -match '{kind}' -and $_.Value -gt 0 }})
  if ($rows.Count -gt 0) {{ break }}
}}
if ($rows.Count -gt 0) {{
  $rows | ForEach-Object {{
    $number = [double]$_.Value
    "$($_.Name)|$($number.ToString([System.Globalization.CultureInfo]::InvariantCulture))"
  }}
}}
"#
    );
    let output = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )?;
    let rows = parse_monitor_rows(&output);
    select_monitor_temperature(&rows, kind).map(|value| {
        (
            value,
            "LibreHardwareMonitor/OpenHardwareMonitor WMI".to_string(),
        )
    })
}

fn parse_monitor_rows(output: &str) -> Vec<(String, f32)> {
    output
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('|')?;
            Some((name.trim().to_string(), value.trim().parse::<f32>().ok()?))
        })
        .collect()
}

fn select_monitor_temperature(rows: &[(String, f32)], kind: &str) -> Option<f32> {
    if kind == "cpu" {
        best_match(rows, |name| name.contains("tdie"))
            .or_else(|| best_match(rows, |name| name.contains("package")))
            .or_else(|| best_match(rows, |name| name.contains("tctl")))
            .or_else(|| {
                best_match(rows, |name| {
                    name.contains("core") && !name.contains("distance") && !name.contains("tjmax")
                })
            })
    } else {
        best_match(rows, |name| {
            name.contains("gpu core") || name.contains("edge")
        })
        .or_else(|| {
            best_match(rows, |name| {
                name.contains("hot spot") || name.contains("hotspot")
            })
        })
        .or_else(|| {
            best_match(rows, |name| {
                name.contains("gpu") && !name.contains("memory") && !name.contains("hot")
            })
        })
    }
}

fn best_match(rows: &[(String, f32)], predicate: impl Fn(&str) -> bool) -> Option<f32> {
    rows.iter()
        .filter(|(_, value)| value.is_finite() && *value > 0.0 && *value <= 125.0)
        .filter(|(name, _)| predicate(&name.to_lowercase()))
        .map(|(_, value)| *value)
        .fold(None, |best, value| {
            Some(best.map_or(value, |best: f32| best.max(value)))
        })
}

#[cfg(windows)]
fn run_hidden(program: &str, args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(not(windows))]
fn run_hidden(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn parse_first_float(output: &str) -> Option<f32> {
    output
        .split_whitespace()
        .find_map(|token| token.parse::<f32>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_first_numeric_line() {
        assert_eq!(parse_first_float("  47\r\n52\r\n"), Some(47.0));
        assert_eq!(parse_first_float("not-a-number\n61.5"), Some(61.5));
        assert_eq!(parse_first_float(""), None);
    }

    #[test]
    fn cpu_selection_ignores_zero_package_and_uses_valid_core() {
        let rows = parse_monitor_rows("CPU Package|0\r\nCPU Core #1|45\r\nCPU Core #2|47\r\n");
        assert_eq!(select_monitor_temperature(&rows, "cpu"), Some(47.0));
    }

    #[test]
    fn gpu_selection_prefers_core_over_hotspot_regardless_of_order() {
        let rows = parse_monitor_rows("GPU Hot Spot|82\r\nGPU Core|61\r\nGPU Memory|70\r\n");
        assert_eq!(select_monitor_temperature(&rows, "gpu"), Some(61.0));
    }

    #[test]
    fn package_temperature_wins_over_cores() {
        let rows = parse_monitor_rows("CPU Core #1|45\r\nCPU Package|52\r\n");
        assert_eq!(select_monitor_temperature(&rows, "cpu"), Some(52.0));
    }

    #[test]
    fn thermal_headroom_is_not_a_cpu_temperature() {
        let rows = parse_monitor_rows("Core #1 Distance to TjMax|55\r\nCPU Core #1|43\r\n");
        assert_eq!(select_monitor_temperature(&rows, "cpu"), Some(43.0));
    }
}
