[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# bacscan — BACnet/IP の機器検索とポイント読み取りを 1 つのバイナリで

bacscan は、ビルディングオートメーションや空調（HVAC）のエンジニア向けの、単体で動くコマンドラインツールです。Who-Is で BACnet/IP 機器を見つけ、ReadProperty で任意のプロパティを読み、コントローラーのオブジェクトリストを数秒でポイントリスト（名称・現在値・単位）にします。シミュレーション機器を内蔵しているので、実機がなくてもすべての機能を試したり、デモしたり、自作の連携をテストしたりできます。BACnet のエンコード（BVLC、NPDU、APDU、すべてのアプリケーションタグ）はゼロから実装しており、プロトコルライブラリは使っていません。

## 注目の機能

- **数秒でポイントリスト** — `bacscan points <ip> [device]` は object-list を読み、続けて各オブジェクトの object-name、present-value、units を読み取り、表・CSV・JSON で出力します。機器が object-list を 1 回で送れない場合（セグメンテーション非対応、小さい max APDU）は、自動的に要素ごとの読み取り（インデックス 0 = 要素数、続いて 1..N）に切り替えます。バイナリ値は `active`/`inactive`、マルチステート値はステートテキスト（`2 (Cool)`）で表示します。
- **変化を強調するウォッチモード** — `bacscan read <ip> ai:1,ai:3,bi:1 --watch 2` で複数のポイントを定期的に読み、変化した値を ▲/▼ と差分付きで強調します。
- **内蔵シミュレーター** — `bacscan sim` は値が変化する 9 個のオブジェクトを持つ小さな AHU コントローラーを模擬し、Who-Is と ReadProperty に応答します。`--max-apdu 50` を付けると小型コントローラーのように振る舞い、インデックス読み取りの経路も試せます。

## 機能

- `discover`：Who-Is（インスタンス範囲の指定も可）をグローバルブロードキャストで送り、機器インスタンス、IP:ポート、max APDU、セグメンテーション、ベンダー（よく使われるベンダー ID は名称、それ以外は番号）を一覧表示します。BACnet ルーター配下の機器の送信元ネットワーク/MAC も表示し、BBMD の Forwarded-NPDU も解釈します。`--json` で JSON 出力。
- `read`：名前または番号で指定したプロパティを ReadProperty で読みます。配列インデックスも指定できます（`object-list[0]`）。null、boolean、unsigned、signed、real、double、octet string、character string（UTF-8、UCS-2、ISO 8859-1）、bit string、enumerated、date、time、object identifier と構造化された値をデコードします。単位、オブジェクト種別、セグメンテーション、ベンダー ID は名称で表示します。
- オブジェクトの省略形：`analog-input:1`、`ai:1`、`ai1`、`msv:2`、数値形式 `130:5`。プロパティの省略形：`pv`、`name`、`desc`。
- ルーター配下の機器（MS/TP など）：`--dnet 5 --dadr 0A`。
- `points` では機器インスタンスを省略できます。その場合はワイルドカードインスタンス 4194303 を使います。
- BACnet の Error / Reject / Abort 応答とタイムアウトをわかりやすいメッセージで表示します。リトライ回数とタイムアウトは変更できます。
- Pure Rust、単一バイナリ、Windows / macOS / Linux 対応。

## インストール

```sh
cargo build --release
# バイナリ: target/release/bacscan （Windows では bacscan.exe）
```

## 使い方

まず別のターミナルでシミュレーターを起動します（実際の現場ネットワークではデフォルトのポート 47808 のままにしてください）。

```sh
bacscan sim --bind 127.0.0.1 --port 47900 --instance 2001
```

機器の検索：

```text
$ bacscan discover --bind 127.0.0.1 --broadcast 127.0.0.1 --port 47900 --timeout 1
Device  Address          Max APDU  Segmentation     Vendor
------  ---------------  --------  ---------------  ----------
2001    127.0.0.1:47900  1476      no-segmentation  ASHRAE (0)
1 device(s) in 1.0s
```

現場のネットワークでは、通常 `bacscan discover`（255.255.255.255:47808 へブロードキャスト）か `bacscan discover --broadcast 192.168.10.255 --range 1000-1999` で十分です。

プロパティの読み取り：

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

ポイントリストの作成：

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

機器が object-list を 1 回で送れない場合は、次のように表示されます。
`device:3003: 9 objects in 0.00s (object-list read element by element: device can't send it in one piece)`

ポイントのウォッチ（ターミナルでは変化した値が強調されます）：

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

時刻は UTC です。`--count 0`（デフォルト）なら Ctrl+C まで読み続けます。

補足：

- `discover` は、機器がブロードキャストで返す I-Am も受け取れるよう UDP 47808 にバインドします。そのポートを他の BACnet ツールが使用中の場合はランダムなポートを使い、その旨を表示します。ユニキャストの応答は届きますが、ブロードキャストの応答は取りこぼす可能性があります。
- bacscan は読み取り専用で、機器に書き込むことはありません。セグメント化された応答の再組み立ては行わず、大きなオブジェクトリストはインデックス読み取りで対応します。
- ベンダー名の表はよく使われるベンダー ID のみです。正確さが必要な場合は ASHRAE 公式のベンダー ID 一覧を確認してください。

## ライセンス

[Apache License 2.0](LICENSE-APACHE) または [MIT License](LICENSE-MIT) のいずれかを選んで利用できます。
