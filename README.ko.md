[English](README.md) · [한국어](README.ko.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

# bacscan — BACnet/IP 장비 검색과 포인트 읽기를 바이너리 하나로

bacscan은 빌딩 자동제어·공조(HVAC) 엔지니어를 위한 단일 실행 파일 커맨드라인 도구예요. Who-Is로 BACnet/IP 장비를 찾고, ReadProperty로 어떤 속성이든 읽고, 컨트롤러의 object list를 몇 초 만에 포인트 리스트(이름, 현재값, 단위)로 만들어 줘요. 내장 시뮬레이션 장비가 있어서 실제 장비 없이도 모든 기능을 써 보고, 시연하고, 직접 만든 연동을 테스트할 수 있어요. BACnet 인코딩(BVLC, NPDU, APDU, 모든 application tag)은 처음부터 직접 구현했고, 프로토콜 라이브러리는 쓰지 않아요.

## 핵심 기능

- **몇 초 만에 포인트 리스트** — `bacscan points <ip> [device]`가 object-list를 읽은 뒤 모든 객체의 object-name, present-value, units를 읽어서 표, CSV, JSON으로 내보내요. 장비가 object-list를 한 번에 보내지 못하면(세그멘테이션 미지원, 작은 max APDU) 자동으로 요소 하나씩 읽는 방식(인덱스 0 = 개수, 그다음 1..N)으로 바꿔요. Binary 값은 `active`/`inactive`로, multi-state 값은 상태 텍스트(`2 (Cool)`)로 보여 줘요.
- **변화 강조 감시 모드** — `bacscan read <ip> ai:1,ai:3,bi:1 --watch 2`로 여러 포인트를 주기적으로 읽고, 바뀐 값을 ▲/▼와 변화량으로 강조해요.
- **내장 시뮬레이터** — `bacscan sim`은 값이 계속 바뀌는 객체 9개를 가진 작은 AHU 컨트롤러를 흉내 내고, Who-Is와 ReadProperty에 응답해요. `--max-apdu 50`을 주면 작은 컨트롤러처럼 동작해서 인덱스 읽기 경로도 시험할 수 있어요.

## 기능

- `discover`: Who-Is(인스턴스 범위 지정 가능)를 전역 브로드캐스트로 보내고, 장비 인스턴스, IP:포트, max APDU, 세그멘테이션, 벤더(자주 쓰는 벤더 ID는 이름으로, 나머지는 번호로)를 보여 줘요. BACnet 라우터 뒤 장비의 소스 네트워크/MAC도 표시하고, BBMD의 Forwarded-NPDU도 이해해요. `--json`으로 JSON 출력이 돼요.
- `read`: 이름이나 번호로 지정한 속성을 ReadProperty로 읽어요. 배열 인덱스도 지정할 수 있어요(`object-list[0]`). null, boolean, unsigned, signed, real, double, octet string, character string(UTF-8, UCS-2, ISO 8859-1), bit string, enumerated, date, time, object identifier와 구조형 값을 해석해요. 단위, 객체 종류, 세그멘테이션, 벤더 ID는 이름으로 보여 줘요.
- 객체 줄임말: `analog-input:1`, `ai:1`, `ai1`, `msv:2`, 숫자형 `130:5`. 속성 줄임말: `pv`, `name`, `desc`.
- 라우터 뒤 장비(MS/TP 등): `--dnet 5 --dadr 0A`.
- `points`에서는 장비 인스턴스를 생략할 수 있어요. 이때 와일드카드 인스턴스 4194303을 써요.
- BACnet Error / Reject / Abort 응답과 타임아웃을 알기 쉬운 메시지로 알려 줘요. 재시도 횟수와 타임아웃은 바꿀 수 있어요.
- 순수 Rust, 바이너리 하나, Windows / macOS / Linux 지원.

## 설치

```sh
cargo build --release
# 바이너리: target/release/bacscan  (Windows에서는 bacscan.exe)
```

## 사용법

먼저 터미널 하나에서 시뮬레이터를 실행하세요(실제 현장 네트워크에서는 기본 포트 47808을 그대로 쓰세요).

```sh
bacscan sim --bind 127.0.0.1 --port 47900 --instance 2001
```

장비 검색:

```text
$ bacscan discover --bind 127.0.0.1 --broadcast 127.0.0.1 --port 47900 --timeout 1
Device  Address          Max APDU  Segmentation     Vendor
------  ---------------  --------  ---------------  ----------
2001    127.0.0.1:47900  1476      no-segmentation  ASHRAE (0)
1 device(s) in 1.0s
```

현장 네트워크에서는 보통 `bacscan discover`(255.255.255.255:47808로 브로드캐스트)나 `bacscan discover --broadcast 192.168.10.255 --range 1000-1999`면 충분해요.

속성 읽기:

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

포인트 리스트 만들기:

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

장비가 object-list를 한 번에 보내지 못하면 이렇게 표시돼요.
`device:3003: 9 objects in 0.00s (object-list read element by element: device can't send it in one piece)`

포인트 감시(터미널에서는 바뀐 값이 강조돼요):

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

시각은 UTC예요. `--count 0`(기본값)이면 Ctrl+C를 누를 때까지 계속 읽어요.

참고:

- `discover`는 장비가 브로드캐스트로 보내는 I-Am도 받으려고 UDP 47808에 바인드해요. 그 포트를 이미 다른 BACnet 도구가 쓰고 있으면 임의 포트를 쓰고 그 사실을 알려 줘요. 유니캐스트 응답은 그대로 받지만, 브로드캐스트 응답은 놓칠 수 있어요.
- bacscan은 읽기만 하고 장비에 절대 쓰지 않아요. 세그먼트로 나뉜 응답은 다시 합치지 않고, 큰 object list는 인덱스 읽기로 처리해요.
- 벤더 이름 표는 자주 쓰는 벤더 ID만 담고 있어요. 정확해야 할 때는 ASHRAE 공식 벤더 ID 목록을 확인하세요.

## 라이선스

[Apache License 2.0](LICENSE-APACHE)과 [MIT 라이선스](LICENSE-MIT) 중 원하는 쪽을 골라 쓸 수 있어요.
