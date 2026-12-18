# Monetization — bacscan

## English

**Who pays:** BAS / HVAC commissioning engineers, controls contractors and system integrators who need a quick point list or a sanity check on site; facility teams onboarding buildings into analytics, digital-twin or IoT platforms; and trainers who want a safe BACnet device to teach with (the simulator).

**Model:** free CLI for discovery, ReadProperty, point lists and the simulator. A paid **bacscan Pro** sold as a one-time license (for example on Gumroad) or as a per-seat company license. Optional sponsorship for the free CLI.

**Suggested price:** around USD 29–49 one-time per engineer for Pro, and a company license for teams. These are starting points to test, not researched numbers.

**Pro ideas:**
1. **Write and command tools:** WriteProperty with priority and relinquish, with a confirmation step and an audit log of every command sent on site.
2. **Site survey report:** scan a whole network (all devices, all objects) and produce a commissioning-ready Excel/PDF point schedule, with a diff against the previous survey.
3. **Segmentation, COV and trend reads:** reassemble segmented replies, subscribe to COV for live watch without polling, and export trend-log buffers to CSV.

**To do before launch (your steps):**
- [ ] Test against real controllers from several vendors (including devices behind MS/TP routers and BBMDs). So far it only ran against its own simulator on 127.0.0.1.
- [ ] Check the vendor-id table against the official ASHRAE vendor list and extend it.
- [ ] Test on real Windows and macOS machines (broadcast and port 47808 behavior differs between OSes and firewalls).
- [ ] Check the license terms of every dependency (`cargo tree`): today they are MIT and/or Apache-2.0, plus Unlicense-or-MIT (memchr) and Unicode-3.0 data in unicode-ident (a build-time dependency).
- [ ] Decide price and store; check the store's current fees yourself.
- [ ] Code-sign the Windows and macOS binaries.
- [ ] Write a short EULA, and note that the tool is read-only.
- [ ] Record a short demo of `bacscan points` against the simulator.

## 한국어

**누가 돈을 내나요:** 현장에서 포인트 리스트를 빨리 뽑거나 상태를 확인해야 하는 BAS/공조 시운전 엔지니어, 자동제어 업체와 시스템 통합(SI) 업체, 건물을 분석·디지털 트윈·IoT 플랫폼에 연동하는 시설 관리 팀, 그리고 안전하게 실습할 BACnet 장비가 필요한 교육 담당자(시뮬레이터)예요.

**모델:** 검색, ReadProperty, 포인트 리스트, 시뮬레이터는 무료 CLI로 제공해요. 유료 **bacscan Pro**는 일회성 라이선스(예: Gumroad)나 회사 단위 좌석 라이선스로 판매해요. 무료 CLI를 위한 후원도 선택 사항이에요.

**추천 가격:** Pro는 엔지니어 1인당 일회성 약 29~49달러, 팀에는 회사 라이선스를 제안해요. 조사된 숫자가 아니라 시험해 볼 출발점이에요.

**Pro 아이디어:**
1. **쓰기와 명령 기능:** 우선순위 지정과 relinquish를 지원하는 WriteProperty, 확인 단계, 그리고 현장에서 보낸 모든 명령의 감사 로그.
2. **현장 조사 보고서:** 네트워크 전체(모든 장비, 모든 객체)를 스캔해서 시운전용 Excel/PDF 포인트 스케줄을 만들고, 이전 조사와의 차이를 보여 줘요.
3. **세그멘테이션, COV, 트렌드 읽기:** 세그먼트 응답 재조립, 폴링 없는 실시간 감시를 위한 COV 구독, trend-log 버퍼를 CSV로 내보내기.

**출시 전 할 일 (직접 하실 일):**
- [ ] 여러 제조사의 실제 컨트롤러로 테스트하세요(MS/TP 라우터와 BBMD 뒤의 장비 포함). 지금까지는 127.0.0.1에서 자체 시뮬레이터로만 실행했어요.
- [ ] 벤더 ID 표를 ASHRAE 공식 벤더 목록과 대조하고 보완하세요.
- [ ] 실제 Windows와 macOS 컴퓨터에서 테스트하세요(브로드캐스트와 47808 포트 동작은 OS와 방화벽마다 달라요).
- [ ] 모든 의존성의 라이선스 조건을 확인하세요(`cargo tree`). 현재는 MIT 및/또는 Apache-2.0이고, Unlicense-or-MIT(memchr)와 unicode-ident의 Unicode-3.0 데이터(빌드 시점 의존성)가 있어요.
- [ ] 가격과 판매처를 정하고, 판매처의 현재 수수료는 직접 확인하세요.
- [ ] Windows와 macOS 바이너리에 코드 서명을 하세요.
- [ ] 짧은 최종 사용자 라이선스(EULA)를 작성하고, 읽기 전용 도구라는 점을 적어 두세요.
- [ ] 시뮬레이터를 대상으로 `bacscan points`를 실행하는 짧은 데모를 녹화하세요.
