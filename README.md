[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# bacscan — BACnet/IP device discovery and point reader in one binary

bacscan is a single self-contained command-line binary for building-automation and HVAC engineers. It finds BACnet/IP devices with Who-Is, reads any property with ReadProperty, and turns a controller's object list into a point list (name, present value, units) in seconds. A built-in simulated device lets you try everything, demo it, or test your own integration without real hardware. The BACnet encoding (BVLC, NPDU, APDU and all application tags) is written from scratch; no protocol library is used.

## Killer features

- **Point list in seconds** — `bacscan points <ip> [device]` reads the object-list and then object-name, present-value and units of every object, and exports a table, CSV or JSON. If the device can't send the whole object-list in one message (no segmentation, small max APDU), bacscan automatically falls back to reading it element by element (index 0 = count, then 1..N). Binary values show as `active`/`inactive`, multi-state values show their state text (`2 (Cool)`).
- **Watch mode with change highlight** — `bacscan read <ip> ai:1,ai:3,bi:1 --watch 2` polls several points and highlights what changed, with ▲/▼ and the delta.
- **Built-in simulator** — `bacscan sim` runs a small simulated AHU controller (9 objects with changing values) that answers Who-Is and ReadProperty. Use `--max-apdu 50` to imitate a small controller and test the fallback path.

## Features

- `discover`: Who-Is (optionally with an instance range) as a global broadcast; lists device instance, IP:port, max APDU, segmentation and vendor (names for common vendor ids, otherwise the number). Shows the source network/MAC for devices behind a BACnet router and understands Forwarded-NPDU from BBMDs. JSON output with `--json`.
- `read`: ReadProperty of any property, by name or number, with optional array index (`object-list[0]`). Decodes null, boolean, unsigned, signed, real, double, octet string, character string (UTF-8, UCS-2, ISO 8859-1), bit string, enumerated, date, time and object identifier, plus constructed values. Units, object types, segmentation and vendor ids are shown with names.
- Object shortcuts: `analog-input:1`, `ai:1`, `ai1`, `msv:2`, or numeric `130:5`. Property shortcuts: `pv`, `name`, `desc`.
- Devices behind routers (MS/TP etc.): `--dnet 5 --dadr 0A`.
- Device instance can be omitted in `points`: the wildcard instance 4194303 is used.
- Clear error messages for BACnet Error / Reject / Abort replies and timeouts; retries and timeouts are configurable.
- Pure Rust, one binary, Windows / macOS / Linux.

## Install

```sh
cargo build --release
# binary: target/release/bacscan  (bacscan.exe on Windows)
```

## Usage

Start the simulator in one terminal (on a real network leave the default port 47808):

```sh
bacscan sim --bind 127.0.0.1 --port 47900 --instance 2001
```

Discover devices:

```text
$ bacscan discover --bind 127.0.0.1 --broadcast 127.0.0.1 --port 47900 --timeout 1
Device  Address          Max APDU  Segmentation     Vendor
------  ---------------  --------  ---------------  ----------
2001    127.0.0.1:47900  1476      no-segmentation  ASHRAE (0)
1 device(s) in 1.0s
```

On a site network you usually only need `bacscan discover` (broadcast to 255.255.255.255:47808), or `bacscan discover --broadcast 192.168.10.255 --range 1000-1999`.

Read properties:

```text
$ bacscan read 127.0.0.1:47900 analog-input:1 present-value
22.39
$ bacscan read 127.0.0.1:47900 ai:1 units
degrees-celsius (°C)
$ bacscan read 127.0.0.1:47900 dev:2001 local-date
2026-12-18 (Fri)
$ bacscan read 127.0.0.1:47900 msv:1 state-text
state-text (4 items)
  [1] Off
  [2] Cool
  [3] Heat
  [4] Fan only
```

Build a point list:

```text
$ bacscan points 127.0.0.1:47900 2001 --desc
Object               Name          Present value  Units  Description
-------------------  ------------  -------------  -----  ---------------------------
device:2001          bacscan-sim                         Simulated AHU controller
analog-input:1       AHU1-ZN-T     23.32          °C     Zone temperature
analog-input:2       AHU1-SA-T     14.79          °C     Supply air temperature
analog-input:3       AHU1-SA-P     266.84         Pa     Supply duct static pressure
analog-output:1      AHU1-CLG-VLV  61.37          %      Cooling valve command
analog-value:1       AHU1-ZN-SP    22.5           °C     Zone temperature setpoint
binary-input:1       AHU1-SF-S     active                Supply fan status
binary-output:1      AHU1-SF-C     active                Supply fan command
multi-state-value:1  AHU1-MODE     1 (Off)               Operating mode
device:2001: 9 objects in 0.00s

$ bacscan points 192.168.10.21 --format csv -o ahu1-points.csv
$ bacscan points 192.168.10.21 --format json
```

When the device can't send the object-list in one piece, you will see:
`device:3003: 9 objects in 0.00s (object-list read element by element: device can't send it in one piece)`.

Watch points (changed values are highlighted in a terminal):

```text
$ bacscan read 127.0.0.1:47900 ai:1,ai:3,bi:1,msv:1 --watch 1 --count 2
── poll 1 at 2026-12-18T01:35:27.819Z
  analog-input:1       23.32
  analog-input:3       266.82
  binary-input:1       active
  multi-state-value:1  1 (Off)
── poll 2 at 2026-12-18T01:35:28.819Z
  analog-input:1       23.38  ▲ +0.06
  analog-input:3       264.2  ▼ -2.62
  binary-input:1       active
  multi-state-value:1  1 (Off)
```

Timestamps are UTC. `--count 0` (default) polls until Ctrl+C.

Notes:

- `discover` binds to UDP 47808 so it also hears I-Am replies that devices broadcast. If that port is busy (for example another BACnet tool is running), it uses a random port and tells you; unicast replies still arrive, broadcast replies may be missed.
- bacscan reads only; it never writes to devices. Segmented responses are not reassembled; the index fallback covers large object lists.
- The vendor-name table covers common vendor ids only; check the official ASHRAE vendor id list when it matters.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in this project, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
