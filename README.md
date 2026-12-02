# GCB200 Linux

Unofficial Linux driver for the **Ant Esports GCB200** GPU sag-bracket LCD
(and the same OEM panel sold as Power Train Z-X6 and similar). It shows live
**CPU** and **GPU** temperatures.

The Windows installer (`GCB200.msi`) never shipped a Linux app. This driver
was reverse-engineered from that exe. It is not affiliated with Ant Esports
or TURZX.

With no host program the firmware stays at **20°C**. That is normal.

## Windows

A native Rust + zgx Windows app now lives in [`windows/`](windows/). Download
the per-user installer or portable executable from
[GitHub Releases](https://github.com/suryavamsi6/gcb200-linux/releases). It uses
the same command-169 packet and serial auto-detection, with build and sensor
notes in [`windows/README.md`](windows/README.md).

## Hardware

| | |
|---|---|
| USB | `1a86:5722` QinHeng **UsbMonitor** |
| Serial | `USB35INCHIPSV2` → `/dev/ttyACM*` |
| ARGB | Separate 5V 3-pin header — this repo does not touch lighting |

Confirm the device is on the bus:

```bash
lsusb | grep -i 1a86
ls -l /dev/serial/by-id/usb-Turing_UsbMonitor_USB35INCHIPSV2-if00
```

## What this is not

Do **not** use [turing-smart-screen-python](https://github.com/mathoudebine/turing-smart-screen-python)
on this bracket. The USB IDs match a Turing Rev A screen, but GCB200 firmware
ignores bitmap frames (command 197) and only accepts the small **command 169**
stats packet. See [PROTOCOL.md](PROTOCOL.md).

## Install (generic Linux)

Needs Python 3.9+, [pyserial](https://pypi.org/project/pyserial/), and (for
NVIDIA) `nvidia-smi` on `PATH`. CPU temp comes from hwmon (`k10temp` /
`coretemp`). GPU temp prefers `nvidia-smi`, then `amdgpu`.

```bash
sudo usermod -aG dialout "$USER"
# log out and back in so dialout applies

sudo cp dist/99-gcb200.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger

git clone https://github.com/suryavamsi6/gcb200-linux.git
cd gcb200-linux
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt

python3 gcb200.py
```

The two big numbers on the bracket should leave 20°C and track real temps.
Ctrl-C stops the process; the last values stay on the panel.

### systemd

```bash
sudo cp gcb200.py /usr/local/bin/gcb200.py
sudo cp dist/gcb200.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now gcb200.service
journalctl -u gcb200 -f
```

The unit runs as an unprivileged `DynamicUser` in the `dialout` group with
systemd sandboxing, so it can only open USB serial ttys (and `/dev/nvidia*`
for `nvidia-smi`). `/home` is hidden from it: install pyserial system-wide
(e.g. `python3-serial`), not in a venv or `pip --user`.
On distros without a `dialout` group (Arch uses `uucp`), replace `dialout` in
both `dist/gcb200.service` and `dist/99-gcb200.rules`, or the unit fails to start.

If auto-detect misses the port, set `GCB200_PORT` in the unit (see the
commented line in `dist/gcb200.service`) or pass `--port /dev/ttyACM0`.

## Install (NixOS)

Add the flake input and import the module. Enable it on the host that has the
bracket plugged into an internal USB header.

```nix
{
  inputs.gcb200-linux.url = "github:suryavamsi6/gcb200-linux";
  inputs.gcb200-linux.inputs.nixpkgs.follows = "nixpkgs";

  outputs = { nixpkgs, gcb200-linux, ... }: {
    nixosConfigurations.yourhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        gcb200-linux.nixosModules.default
        {
          services.gcb200.enable = true;
          # Optional if auto-detect fails:
          # services.gcb200.port = "/dev/serial/by-id/usb-Turing_UsbMonitor_USB35INCHIPSV2-if00";
        }
      ];
    };
  };
}
```

Then rebuild:

```bash
sudo nixos-rebuild switch
# or: nh os switch
```

The module:

- installs a `gcb200.service` that restarts on failure
- adds a udev rule for `1a86:5722`
- puts `nvidia-smi` on the unit `PATH` when `hardware.nvidia.enable` is true

Run once without enabling the service:

```bash
nix run github:suryavamsi6/gcb200-linux
```

### Flake-parts / existing `flake.modules`

Import `gcb200-linux.nixosModules.default` from the host file the same way as
any other NixOS module, then set `services.gcb200.enable = true`.

## Sensors

| Value | Source |
|---|---|
| CPU °C | `k10temp` Tctl, else `zenpower` / `coretemp` Package |
| GPU °C | first `nvidia-smi` GPU, else `amdgpu` edge |
| CPU % | `/proc/stat` (logged only) |

NVIDIA on NixOS needs the proprietary driver so `nvidia-smi` works inside the
unit. The AMD iGPU is ignored when NVIDIA is present.

## Troubleshooting

| Symptom | Likely cause |
|---|---|
| Stuck at 20°C | Driver not running, or wrong USB device |
| 1–2° at idle | Old packet that sent **load** as the digits; this repo sends °C |
| `Permission denied` on `/dev/ttyACM0` | User not in `dialout`, or udev rule missing |
| GPU stays 0°C | `nvidia-smi` missing from the service `PATH` |
| Port vanishes on service restart | DTR drop; this driver clears `HUPCL` |

```bash
journalctl -u gcb200 -n 50 --no-pager
python3 gcb200.py --port /dev/ttyACM0
```

## License

MIT. Protocol details in [PROTOCOL.md](PROTOCOL.md).
