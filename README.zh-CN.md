[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# bacscan — 一个程序完成 BACnet/IP 设备发现和点位读取

bacscan 是一个面向楼宇自控和暖通空调（HVAC）工程师的独立命令行工具。它用 Who-Is 发现 BACnet/IP 设备，用 ReadProperty 读取任意属性，并能在几秒内把控制器的对象列表整理成点表（名称、当前值、单位）。内置的模拟设备让你无需真实硬件就能试用全部功能、做演示，或测试你自己的集成。BACnet 编码（BVLC、NPDU、APDU 以及全部应用标签）完全从零实现，没有使用任何协议库。

## 杀手级功能

- **几秒生成点表** — `bacscan points <ip> [device]` 先读取 object-list，再读取每个对象的 object-name、present-value 和 units，并导出为表格、CSV 或 JSON。如果设备无法一次发送完整的 object-list（不支持分段、max APDU 较小），bacscan 会自动改为逐个元素读取（索引 0 = 数量，然后 1..N）。二进制值显示为 `active`/`inactive`，多态值显示状态文本（`2 (Cool)`）。
- **带变化高亮的监视模式** — `bacscan read <ip> ai:1,ai:3,bi:1 --watch 2` 定时轮询多个点位，并用 ▲/▼ 和变化量高亮变化的值。
- **内置模拟器** — `bacscan sim` 模拟一个小型 AHU 控制器（9 个数值不断变化的对象），会响应 Who-Is 和 ReadProperty。加上 `--max-apdu 50` 可以模拟小型控制器，用来测试逐元素读取的路径。

## 功能

- `discover`：以全局广播发送 Who-Is（可指定实例范围），列出设备实例号、IP:端口、max APDU、分段能力和厂商（常见厂商 ID 显示名称，其余显示编号）。对 BACnet 路由器后面的设备会显示源网络/MAC，也能解析 BBMD 的 Forwarded-NPDU。`--json` 输出 JSON。
- `read`：按名称或编号用 ReadProperty 读取属性，可指定数组索引（`object-list[0]`）。可解码 null、boolean、unsigned、signed、real、double、octet string、character string（UTF-8、UCS-2、ISO 8859-1）、bit string、enumerated、date、time、object identifier 以及构造类型的值。单位、对象类型、分段能力和厂商 ID 都显示为名称。
- 对象简写：`analog-input:1`、`ai:1`、`ai1`、`msv:2`，或数字形式 `130:5`。属性简写：`pv`、`name`、`desc`。
- 路由器后面的设备（MS/TP 等）：`--dnet 5 --dadr 0A`。
- `points` 可以省略设备实例号，此时使用通配实例 4194303。
- 对 BACnet 的 Error / Reject / Abort 应答和超时给出清晰的提示；重试次数和超时时间可调。
- 纯 Rust，单个可执行文件，支持 Windows / macOS / Linux。

## 安装

```sh
cargo build --release
# 可执行文件：target/release/bacscan （Windows 上为 bacscan.exe）
```

## 用法

先在一个终端中启动模拟器（在真实现场网络中请保留默认端口 47808）：

```sh
bacscan sim --bind 127.0.0.1 --port 47900 --instance 2001
```

发现设备：

```text
$ bacscan discover --bind 127.0.0.1 --broadcast 127.0.0.1 --port 47900 --timeout 1
Device  Address          Max APDU  Segmentation     Vendor
------  ---------------  --------  ---------------  ----------
2001    127.0.0.1:47900  1476      no-segmentation  ASHRAE (0)
1 device(s) in 1.0s
```

在现场网络中，通常只需要 `bacscan discover`（广播到 255.255.255.255:47808），或 `bacscan discover --broadcast 192.168.10.255 --range 1000-1999`。

读取属性：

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

生成点表：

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

当设备无法一次发送 object-list 时，会显示：
`device:3003: 9 objects in 0.00s (object-list read element by element: device can't send it in one piece)`

监视点位（在终端中变化的值会高亮）：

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

时间为 UTC。`--count 0`（默认）会一直轮询，直到按下 Ctrl+C。

说明：

- `discover` 绑定 UDP 47808，以便同时收到设备以广播方式发回的 I-Am。如果该端口已被其他 BACnet 工具占用，它会改用随机端口并提示你；单播应答仍能收到，但广播应答可能会漏掉。
- bacscan 只读，从不向设备写入。它不重组分段应答，大型对象列表通过逐元素读取来处理。
- 厂商名称表只包含常见的厂商 ID。需要准确时，请核对 ASHRAE 官方厂商 ID 列表。

## 许可证

可任选 [Apache License 2.0](LICENSE-APACHE) 或 [MIT License](LICENSE-MIT) 使用。
