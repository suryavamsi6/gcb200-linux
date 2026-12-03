#!/usr/bin/env python3
"""Drive the Ant Esports GCB200 GPU-bracket LCD on Linux.

Reverse-engineered from GCB200.exe (Dotfuscated TURZX usb_hid). That Windows
build hardcodes device type 11 and never sends Turing bitmap frames. The
panel firmware draws CPU | GPU itself and stays at 20°C until the host
streams command 169 every 500 ms.

USB: QinHeng 1a86:5722, product UsbMonitor, serial USB35INCHIPSV2
Serial: 115200 8N1, DTR+RTS asserted, no handshake
"""
from __future__ import annotations

import argparse
import errno
import math
import os
import subprocess
import sys
import termios
import time
from pathlib import Path

import serial
from serial.tools import list_ports

CMD_STATS = 169
INTERVAL_S = 0.5
VID = 0x1A86
PID = 0x5722
SERIAL_NEEDLE = "USB35INCHIPSV2"


def pack_cmd(cmd: int, x: int, y: int, ex: int, ey: int, payload: bytes) -> bytes:
    buf = bytearray(payload)
    if len(buf) < 6:
        buf.extend(b"\x00" * (6 - len(buf)))
    buf[0] = (x >> 2) & 0xFF
    buf[1] = (((x & 3) << 6) + (y >> 4)) & 0xFF
    buf[2] = (((y & 15) << 4) + (ex >> 6)) & 0xFF
    buf[3] = (((ex & 63) << 2) + (ey >> 8)) & 0xFF
    buf[4] = ey & 0xFF
    buf[5] = cmd & 0xFF
    return bytes(buf)


def two_digits(value: float) -> tuple[int, int]:
    value = float(value)
    return int((value % 100.0) / 10.0) & 0xFF, int(value % 10.0) & 0xFF


def temp_byte(celsius: float) -> int:
    t = int(celsius)
    if t > 99:
        t = 99
    if t < 0:
        t = 0
    return t


def find_port(explicit: str | None) -> str:
    if explicit:
        return explicit
    env = os.environ.get("GCB200_PORT")
    if env:
        return env
    by_id = Path("/dev/serial/by-id")
    if by_id.is_dir():
        matches = sorted(by_id.glob(f"*{SERIAL_NEEDLE}*"))
        if matches:
            return str(matches[0])
    for info in list_ports.comports():
        if info.vid == VID and info.pid == PID:
            return info.device
        if info.serial_number and SERIAL_NEEDLE in info.serial_number:
            return info.device
    raise FileNotFoundError(
        "GCB200 serial port not found (USB 1a86:5722 / USB35INCHIPSV2). "
        "Pass --port or set GCB200_PORT."
    )


def read_proc_stat() -> tuple[int, int]:
    with open("/proc/stat", encoding="utf-8") as f:
        parts = f.readline().split()
    nums = [int(x) for x in parts[1:]]
    idle = nums[3] + (nums[4] if len(nums) > 4 else 0)
    return idle, sum(nums)


class CpuUsage:
    def __init__(self) -> None:
        self._idle, self._total = read_proc_stat()

    def poll(self) -> float:
        idle, total = read_proc_stat()
        didle = idle - self._idle
        dtotal = total - self._total
        self._idle, self._total = idle, total
        if dtotal <= 0:
            return 0.0
        return max(0.0, min(100.0, (1.0 - didle / dtotal) * 100.0))


def _read_hwmon_temp(hwmon: Path) -> float | None:
    preferred = ("Tctl", "Tdie", "Package id 0")
    labeled: list[tuple[str, float]] = []
    for inp in sorted(hwmon.glob("temp*_input")):
        try:
            raw = int(inp.read_text(encoding="utf-8")) / 1000.0
        except (ValueError, OSError):
            continue
        label_path = inp.with_name(inp.name.replace("_input", "_label"))
        try:
            label = (
                label_path.read_text(encoding="utf-8").strip()
                if label_path.is_file()
                else ""
            )
        except (ValueError, OSError):
            label = ""
        if label in preferred:
            return raw
        labeled.append((label, raw))
    return labeled[0][1] if labeled else None


def cpu_temp_c() -> float:
    chips = ("k10temp", "zenpower", "coretemp", "cpu_thermal", "acpitz")
    by_name: dict[str, Path] = {}
    for hwmon in Path("/sys/class/hwmon").glob("hwmon*"):
        name_path = hwmon / "name"
        try:
            by_name[name_path.read_text(encoding="utf-8").strip()] = hwmon
        except (ValueError, OSError):
            continue
    for chip in chips:
        if chip in by_name:
            value = _read_hwmon_temp(by_name[chip])
            if value is not None:
                return value
    return 0.0


def nvidia_gpu() -> tuple[float, float] | None:
    try:
        out = subprocess.check_output(
            [
                "nvidia-smi",
                "--query-gpu=temperature.gpu,utilization.gpu",
                "--format=csv,noheader,nounits",
            ],
            text=True,
            timeout=3,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return parse_nvidia_smi(out)


def parse_nvidia_smi(out: str) -> tuple[float, float] | None:
    lines = [ln.strip() for ln in out.splitlines() if ln.strip()]
    if not lines:
        return None
    fields = [p.strip() for p in lines[0].split(",")]
    if len(fields) != 2:
        return None
    try:
        temp, util = float(fields[0]), float(fields[1])
    except ValueError:
        return None
    if not (math.isfinite(temp) and math.isfinite(util)):
        return None
    return temp, util


def amdgpu_temp_c() -> float:
    for hwmon in Path("/sys/class/hwmon").glob("hwmon*"):
        try:
            if (hwmon / "name").read_text(encoding="utf-8").strip() != "amdgpu":
                continue
            return int((hwmon / "temp1_input").read_text(encoding="utf-8")) / 1000.0
        except (ValueError, OSError):
            continue
    return 0.0


def gpu_stats() -> tuple[float, float]:
    nv = nvidia_gpu()
    if nv is not None:
        return nv
    return amdgpu_temp_c(), 0.0


def open_port(path: str) -> serial.Serial:
    ser = serial.Serial(
        path,
        115200,
        timeout=1,
        write_timeout=5,
        bytesize=serial.EIGHTBITS,
        parity=serial.PARITY_NONE,
        stopbits=serial.STOPBITS_ONE,
        rtscts=False,
        dsrdtr=False,
    )
    ser.dtr = True
    ser.rts = True
    fd = ser.fileno()
    attrs = termios.tcgetattr(fd)
    attrs[2] &= ~termios.HUPCL
    termios.tcsetattr(fd, termios.TCSANOW, attrs)
    return ser


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="GCB200 GPU-bracket LCD driver")
    parser.add_argument(
        "--port",
        default=None,
        help="Serial device (default: auto-detect USB35INCHIPSV2 / 1a86:5722)",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    cpu_usage = CpuUsage()
    ser = None
    frame = 0
    port = None
    print("gcb200: starting", flush=True)
    while True:
        try:
            if ser is None or not ser.is_open:
                port = find_port(args.port)
                ser = open_port(port)
                print(f"gcb200: opened {port}, streaming cmd 169", flush=True)
            cpu_c = cpu_temp_c()
            gpu_c, gpu_pct = gpu_stats()
            cpu_pct = cpu_usage.poll()
            cpu_t = temp_byte(cpu_c)
            gpu_t = temp_byte(gpu_c)
            # Bytes 6–9 are the two big numbers the firmware paints.
            # Windows stuffed CPU/GPU *load* there (idle shows as 1–2°C).
            payload = bytearray(20)
            payload[6], payload[7] = two_digits(cpu_t)
            payload[8], payload[9] = two_digits(gpu_t)
            payload[10] = frame
            payload[11] = frame
            pkt = pack_cmd(CMD_STATS, cpu_t, gpu_t, cpu_t, 0, payload)
            ser.write(pkt)
            ser.flush()
            if frame == 0:
                print(
                    f"gcb200: CPU {cpu_t}°C {cpu_pct:.0f}%  GPU {gpu_t}°C {gpu_pct:.0f}%",
                    flush=True,
                )
            frame = 0 if frame >= 7 else frame + 1
            time.sleep(INTERVAL_S)
        except FileNotFoundError as e:
            print(f"gcb200: {e}", flush=True)
            time.sleep(3)
        except serial.SerialException as e:
            print(f"gcb200: serial error: {e}", flush=True)
            if e.errno in (errno.EPERM, errno.EACCES):
                # Exit so systemd restarts the unit and re-resolves its
                # DeviceAllow= groups (e.g. cdc_acm loaded after start).
                return 1
            if ser is not None:
                try:
                    ser.close()
                except Exception:
                    pass
                ser = None
            time.sleep(2)
        except KeyboardInterrupt:
            break
    if ser is not None:
        ser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
