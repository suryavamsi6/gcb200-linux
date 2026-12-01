use std::error::Error;
use std::path::Path;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::worker::WorkerConfig;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "GCB200";

pub fn install(worker: &WorkerConfig) -> Result<(), Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let command = startup_command(&exe, worker);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    key.set_value(VALUE_NAME, &command)?;
    Ok(())
}

fn startup_command(exe: &Path, worker: &WorkerConfig) -> String {
    let mut command = quote(&exe.display().to_string());
    if let Some(port) = &worker.port {
        command.push_str(" --port ");
        command.push_str(&quote(port));
    }
    if let Some(cpu) = worker.cpu_override {
        command.push_str(&format!(" --cpu-temp {cpu}"));
    }
    if let Some(gpu) = worker.gpu_override {
        command.push_str(&format!(" --gpu-temp {gpu}"));
    }
    command
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_quotes_spaces() {
        assert_eq!(
            startup_command(
                Path::new(r"C:\Users\A User\Apps\GCB200.exe"),
                &WorkerConfig::default()
            ),
            r#""C:\Users\A User\Apps\GCB200.exe""#
        );
    }

    #[test]
    fn startup_command_preserves_worker_options() {
        let worker = WorkerConfig {
            port: Some("COM3".to_string()),
            cpu_override: Some(45.0),
            gpu_override: Some(52.0),
        };
        assert_eq!(
            startup_command(Path::new(r"C:\Apps\GCB200.exe"), &worker),
            r#""C:\Apps\GCB200.exe" --port "COM3" --cpu-temp 45 --gpu-temp 52"#
        );
    }
}
