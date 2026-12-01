use std::error::Error;
use std::path::Path;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "GCB200";

pub fn install() -> Result<(), Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let command = startup_command(&exe);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    key.set_value(VALUE_NAME, &command)?;
    Ok(())
}

fn startup_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_quotes_spaces() {
        assert_eq!(
            startup_command(Path::new(r"C:\Users\A User\Apps\GCB200.exe")),
            r#""C:\Users\A User\Apps\GCB200.exe""#
        );
    }
}
