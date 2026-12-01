use std::process::Command;
use std::time::{Duration, Instant};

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
  (($zones | Measure-Object -Property CurrentTemperature -Maximum).Maximum / 10.0) - 273.15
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
  $package = @($rows | Where-Object {{ $_.Name -match 'Package|Tctl|Tdie' }} | Select-Object -First 1)
  if ($package.Count -gt 0) {{
    $package[0].Value
  }} else {{
    $preferred = @($rows | Where-Object {{ $_.Name -match 'Edge|Hot Spot|Core' }} | Select-Object -First 1)
    if ($preferred.Count -gt 0) {{ $preferred[0].Value }} else {{ ($rows | Measure-Object -Property Value -Maximum).Maximum }}
  }}
}}
"#
    );
    let output = run_hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )?;
    parse_first_float(&output)
        .filter(|value| (-20.0..=125.0).contains(value))
        .map(|value| {
            (
                value,
                "LibreHardwareMonitor/OpenHardwareMonitor WMI".to_string(),
            )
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
}
