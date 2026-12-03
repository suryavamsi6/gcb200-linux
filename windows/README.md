# GCB200 Windows

A native Windows controller for the Ant Esports GCB200 GPU-bracket LCD, written
in Rust with a [zgx](https://github.com/zeronsh/zgx) interface.

It streams the reverse-engineered command-169 packet at an adjustable rate (250 ms to 5 s, 500 ms by default), auto-detects
the panel's USB serial port by its `USB35INCHIPSV2` serial number (the shared
`1a86:5722` IDs also appear on Turing Rev A panels), reconnects when
the device disappears, and shows the values being sent.

## Download

Tagged releases publish both files on the
[GitHub Releases page](https://github.com/suryavamsi6/gcb200-linux/releases):

- `GCB200-Setup-<version>.exe` — recommended installer. It installs under
  `C:\Program Files\GCB200`, creates a Start Menu shortcut, installs the
  signed PawnIO hardware-access driver, registers an elevated logon task, and
  can be removed from Windows' installed-apps list. Installation requires one
  administrator approval because CPU temperature is not available to ordinary
  user-mode applications.
- `gcb200-windows.exe` — portable executable. Move it to the folder where you
  want to keep it, then run it once normally so it can register itself for
  login startup. Portable startup is not elevated, so direct AMD CPU readings
  require starting it as administrator.

The executables are unsigned, so Windows SmartScreen may warn before the first
run.

## Build

Install stable Rust and Visual Studio Build Tools with the C++ workload and a
Windows SDK, then:

```powershell
cd windows
cargo build --release
```

The executable is `target\release\gcb200-windows.exe`.

To build the installer, install Inno Setup 6 and run:

```powershell
& 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe' `
  /DMyAppVersion=0.1.2 installer\GCB200.iss
```

The installer is written to `windows\target\installer\`.

## Run

```powershell
.\target\release\gcb200-windows.exe
```

The app starts in the background, keeps only a system-tray icon visible, and
registers itself to start at login. When installed in Program Files it uses an
elevated scheduled task so CPU sensors remain available without a login UAC
prompt; otherwise it falls back to the standard per-user Run key. Left-click the tray icon to
open the temperature window; close the window to return it to the tray. The
tray menu has **Open GCB200** and **Exit**. Only one instance runs at a time.

Move `gcb200-windows.exe` to the folder where you want to keep it before the
first normal run; the login entry points at that executable path. Running it
again after a move updates the entry. An explicit port is saved separately so
login startup uses the same worker configuration without a long command line.
Use `--no-startup` for a one-off run that must not update the
login entry, and `--show` when debugging with the window initially visible.

Optional arguments and environment variables:

```powershell
.\target\release\gcb200-windows.exe --show --no-startup
.\target\release\gcb200-windows.exe --port COM3
.\target\release\gcb200-windows.exe --refresh-ms 1000
.\target\release\gcb200-windows.exe --cpu-temp 45 --gpu-temp 52

$env:GCB200_PORT = "COM3"
$env:GCB200_REFRESH_MS = "1000"
$env:GCB200_CPU_TEMP = "45"
$env:GCB200_GPU_TEMP = "52"
```

## Sensor support

Windows has no universal unprivileged user-mode CPU or GPU temperature API.

- On supported AMD family 17h-1Ah processors, CPU temperature is read directly
  from the `THM_TCON_CUR_TMP` SMN register through the signed PawnIO driver and
  the official `AMDFamily17` module. The installer bundles the unmodified
  redistributable PawnIO 2.2.0 installer; the driver remains installed if
  GCB200 is uninstalled and can be removed separately as **PawnIO**.
- CPU temperature falls back to WMI published by a running LibreHardwareMonitor
  or OpenHardwareMonitor instance (`root\LibreHardwareMonitor` or
  `root\OpenHardwareMonitor`), then to `MSAcpi_ThermalZoneTemperature` when the
  firmware exposes it. Many desktop boards do not.
- NVIDIA GPU temperature uses `nvidia-smi` when available; GPU temperature also
  falls back to the same hardware-monitor WMI for AMD/Intel GPUs.
- If either sensor is unavailable, the card shows `sensor unavailable` and the
  app sends `0` for that value unless a manual override is supplied.

PawnIO's device is intentionally restricted to administrators. The installer
therefore uses an elevated logon task rather than weakening the driver's access
control. The portable executable can still run without it, but CPU temperature
will only work when it is started with enough privilege to open the PawnIO
device and register the elevated task.
