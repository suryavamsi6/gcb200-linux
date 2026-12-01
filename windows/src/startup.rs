use std::error::Error;
use std::path::Path;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::worker::WorkerConfig;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CONFIG_KEY: &str = r"Software\GCB200";
const VALUE_NAME: &str = "GCB200";

pub fn install(worker: &WorkerConfig) -> Result<(), Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let command = startup_command(&exe);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    key.set_value(VALUE_NAME, &command)?;

    let (config, _) = hkcu.create_subkey(CONFIG_KEY)?;
    set_or_delete(&config, "Port", worker.port.as_deref())?;
    set_or_delete(
        &config,
        "CpuTemp",
        worker
            .cpu_override
            .map(|value| value.to_string())
            .as_deref(),
    )?;
    set_or_delete(
        &config,
        "GpuTemp",
        worker
            .gpu_override
            .map(|value| value.to_string())
            .as_deref(),
    )?;
    Ok(())
}

pub fn load_worker_options(worker: &mut WorkerConfig) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(config) = hkcu.open_subkey(CONFIG_KEY) else {
        return;
    };
    if worker.port.is_none() && std::env::var_os("GCB200_PORT").is_none() {
        if let Ok(port) = config.get_value::<String, _>("Port") {
            if !port.trim().is_empty() {
                worker.port = Some(port);
            }
        }
    }
    if worker.cpu_override.is_none() && std::env::var_os("GCB200_CPU_TEMP").is_none() {
        worker.cpu_override = config
            .get_value::<String, _>("CpuTemp")
            .ok()
            .and_then(|value| value.parse().ok());
    }
    if worker.gpu_override.is_none() && std::env::var_os("GCB200_GPU_TEMP").is_none() {
        worker.gpu_override = config
            .get_value::<String, _>("GpuTemp")
            .ok()
            .and_then(|value| value.parse().ok());
    }
}

fn set_or_delete(config: &RegKey, name: &str, value: Option<&str>) -> Result<(), Box<dyn Error>> {
    if let Some(value) = value {
        config.set_value(name, &value)?;
    } else {
        let _ = config.delete_value(name);
    }
    Ok(())
}

fn startup_command(exe: &Path) -> String {
    quote(&exe.display().to_string())
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_quotes_spaces_without_worker_options() {
        assert_eq!(
            startup_command(Path::new(r"C:\Users\A User\Apps\GCB200.exe")),
            r#""C:\Users\A User\Apps\GCB200.exe""#
        );
    }

    #[test]
    fn quotes_embedded_quotes() {
        assert_eq!(quote(r#"a"b"#), r#""a\"b""#);
    }
}
