# GCB200 Windows

A native Windows controller for the Ant Esports GCB200 GPU-bracket LCD, written
in Rust with a [zgx](https://github.com/zeronsh/zgx) interface.

It streams the reverse-engineered command-169 packet every 500 ms, auto-detects
the panel's USB serial port by its `USB35INCHIPSV2` serial number (the shared
`1a86:5722` IDs also appear on Turing Rev A panels), reconnects when
the device disappears, and shows the values being sent.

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

Optional arguments and environment variables:

```powershell
.\target\release\gcb200-windows.exe --port COM3
.\target\release\gcb200-windows.exe --cpu-temp 45 --gpu-temp 52

$env:GCB200_PORT = "COM3"
$env:GCB200_CPU_TEMP = "45"
$env:GCB200_GPU_TEMP = "52"
```

## Sensor support

Windows has no universal user-mode CPU or GPU temperature API.

- CPU temperature uses `MSAcpi_ThermalZoneTemperature` through WMI when the
  firmware exposes it. Many desktop boards do not.
- NVIDIA GPU temperature uses `nvidia-smi` when available.
- Both sensors also read WMI published by a running LibreHardwareMonitor or
  OpenHardwareMonitor instance (`root\LibreHardwareMonitor` or
  `root\OpenHardwareMonitor`). This is the practical backend for AMD/Intel
  GPUs and motherboard-specific CPU sensors.
- If either sensor is unavailable, the card shows `sensor unavailable` and the
  app sends `0` for that value unless a manual override is supplied.

A direct LibreHardwareMonitor driver integration would remove the need to run
that app separately, but requires administrator access and a sensor driver; it
is intentionally not bundled yet.
