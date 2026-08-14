# GCB200 wire protocol

Unofficial notes from decompiling `GCB200.exe` (TURZX `usb_hid`, Dotfuscated).
That binary hardcodes device type **11**.

The panel is **not** a Turing Smart Screen bitmap device. Official Windows
software never sends command 197 (display bitmap). Firmware draws CPU | GPU
itself. With no host app it sits at **20°C**.

## Transport

| | |
|---|---|
| USB | `1a86:5722` QinHeng, product `UsbMonitor`, serial `USB35INCHIPSV2` |
| Kernel | CDC ACM (`/dev/ttyACM*`) |
| Serial | 115200 8N1, DTR on, RTS on, **no** RTS/CTS handshake |
| Linux | Clear `HUPCL` so close does not drop DTR and reboot the MCU |

## Packet (command 169)

20 bytes, every 500 ms. Bytes 0–5 are the Turing-style packed header; the rest
is payload. Windows overwrites the first 6 bytes of a `new byte[20]` buffer:

```
buf[0] = x >> 2
buf[1] = ((x & 3) << 6) + (y >> 4)
buf[2] = ((y & 15) << 4) + (ex >> 6)
buf[3] = ((ex & 63) << 2) + (ey >> 8)
buf[4] = ey & 0xFF
buf[5] = 169
```

Type 11 fill:

| Field | Windows GCB200.exe | This driver |
|---|---|---|
| `x`, `ex` | CPU temperature | CPU temperature |
| `y` | GPU *load* | GPU temperature |
| `buf[6]`, `buf[7]` | CPU load tens/ones | CPU °C tens/ones |
| `buf[8]`, `buf[9]` | GPU load tens/ones | GPU °C tens/ones |
| `buf[10]`, `buf[11]` | animation frame 0–7 | same |
| `buf[12]`–`buf[19]` | 0 | 0 |

Windows putting **load** in bytes 6–9 makes the LCD show 1–2 at idle, which
looks like 1–2°C. The firmware paints those BCD digits as the big numbers, so
this driver sends temperatures there.

Digits are `(value % 100) / 10` and `value % 10`, truncated toward zero like
C# `(byte)` casts.
