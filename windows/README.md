# GCB200 Windows

A native Windows controller for the Ant Esports GCB200 GPU-bracket LCD, written
in Rust with a [zgx](https://github.com/zeronsh/zgx) interface.

It streams the reverse-engineered command-169 packet every 500 ms, auto-detects
the panel's USB serial port by its `USB35INCHIPSV2` serial number (the shared
`1a86:5722` IDs also appear on Turing Rev A panels), reconnects when
the device disappears, and shows the values being sent.

## Download

Tagged releases publish a portable `gcb200-windows.exe` on the
[GitHub Releases page](https://github.com/suryavamsi6/gcb200-linux/releases).
No installer is required: download the executable, move it to the folder where
you want to keep it, then run it once normally so it can register itself for
login startup.

## Build

Install stable Rust and Visual Studio Build Tools with the C++ workload and a
Windows SDK, then:

```powershell
cd windows
cargo build --release
```

The executable is `target\release\gcb200-windows.exe`.

## Run

```powershell
.\target\release\gcb200-windows.exe
```

The app starts in the background, keeps only a system-tray icon visible, and
registers the current executable to start at login. Left-click the tray icon to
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
.\target\release\gcb200-windows.exe --cpu-temp 45 --gpu-temp 52

$env:GCB200_PORT = "COM3"
$env:GCB200_CPU_TEMP = "45"
$env:GCB200_GPU_TEMP = "52"
```

## Sensor support

Windows has no universal user-mode CPU or GPU temperature API.

- CPU temperature prefers WMI published by a running LibreHardwareMonitor or
  OpenHardwareMonitor instance (`root\LibreHardwareMonitor` or
  `root\OpenHardwareMonitor`), then falls back to `MSAcpi_ThermalZoneTemperature`
  when the firmware exposes it. Many desktop boards do not.
- NVIDIA GPU temperature uses `nvidia-smi` when available; GPU temperature also
  falls back to the same hardware-monitor WMI for AMD/Intel GPUs.
- If either sensor is unavailable, the card shows `sensor unavailable` and the
  app sends `0` for that value unless a manual override is supplied.

A direct LibreHardwareMonitor driver integration would remove the need to run
that app separately, but requires administrator access and a sensor driver; it
is intentionally not bundled yet.
