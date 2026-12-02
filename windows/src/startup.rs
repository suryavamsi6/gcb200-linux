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
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu.create_subkey(RUN_KEY)?;

    if ensure_logon_task(&exe).is_ok() {
        let _ = run_key.delete_value(VALUE_NAME);
    } else {
        let command = startup_command(&exe);
        run_key.set_value(VALUE_NAME, &command)?;
    }

    let (config, _) = hkcu.create_subkey(CONFIG_KEY)?;
    set_or_delete(&config, "Port", worker.port.as_deref())?;
    let _ = config.delete_value("CpuTemp");
    let _ = config.delete_value("GpuTemp");
    Ok(())
}

fn ensure_logon_task(exe: &Path) -> Result<(), Box<dyn Error>> {
    let action = startup_command(exe);
    let output = hidden_command("schtasks.exe")
        .args([
            "/Create", "/TN", VALUE_NAME, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F", "/TR", &action,
        ])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(())
}

#[cfg(windows)]
fn hidden_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn hidden_command(program: &str) -> std::process::Command {
    std::process::Command::new(program)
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
