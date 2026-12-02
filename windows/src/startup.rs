use std::error::Error;
use std::fs;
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
    set_or_delete(
        &config,
        "RefreshMs",
        worker.refresh_ms.map(|value| value.to_string()).as_deref(),
    )?;
    let _ = config.delete_value("CpuTemp");
    let _ = config.delete_value("GpuTemp");
    Ok(())
}

fn ensure_logon_task(exe: &Path) -> Result<(), Box<dyn Error>> {
    if !protected_install_location(exe) {
        return Err("refusing to elevate an executable outside Program Files".into());
    }

    let xml_path = std::env::temp_dir().join(format!(
        "gcb200-task-{}-{}.xml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or_default()
    ));
    write_utf16_file(&xml_path, &task_xml(exe))?;

    let output = hidden_command("schtasks.exe")
        .args([
            "/Create",
            "/TN",
            VALUE_NAME,
            "/XML",
            &xml_path.to_string_lossy(),
            "/F",
        ])
        .output();
    let _ = fs::remove_file(&xml_path);
    let output = output?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr }.into());
    }
    Ok(())
}

fn task_xml(exe: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Principals>
    <Principal id="Author">
      <GroupId>S-1-5-4</GroupId>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
  </Settings>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
    </Exec>
  </Actions>
</Task>
"#,
        xml_escape(&exe.to_string_lossy())
    )
}

fn write_utf16_file(path: &Path, value: &str) -> Result<(), Box<dyn Error>> {
    let mut bytes = vec![0xff, 0xfe];
    for unit in value.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn protected_install_location(exe: &Path) -> bool {
    let exe = normalized_lower(exe);
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|root| {
            let root = normalized_lower(Path::new(&root));
            exe.starts_with(&(root + "\\"))
        })
}

fn normalized_lower(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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
    if worker.refresh_ms.is_none() && std::env::var_os("GCB200_REFRESH_MS").is_none() {
        if let Ok(refresh_ms) = config.get_value::<String, _>("RefreshMs") {
            if let Ok(value) = refresh_ms.parse::<u64>() {
                worker.refresh_ms = Some(crate::worker::clamp_refresh_ms(value));
            }
        }
    }
}

pub fn save_refresh_ms(refresh_ms: u64) {
    if let Ok((config, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CONFIG_KEY) {
        let _ = config.set_value("RefreshMs", &refresh_ms.to_string());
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

    #[test]
    fn task_xml_uses_interactive_group_and_continuous_power_settings() {
        let xml = task_xml(Path::new(r"C:\Program Files\GCB200\gcb200-windows.exe"));
        assert!(xml.contains("<GroupId>S-1-5-4</GroupId>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(!xml.contains("&quot;"));
    }

    #[test]
    fn task_xml_escapes_path_characters() {
        let xml = task_xml(Path::new(r"C:\Program Files\A&B\app.exe"));
        assert!(xml.contains(r"C:\Program Files\A&amp;B\app.exe"));
    }
}
