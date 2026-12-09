# MoiraiFlow 프레임플로우 설계서 (Frame & Pipeline Flow)

## 1. 에이전트 데이터 파이프라인 플로우 (Data & Control Flow)

```mermaid
flowchart TD
    IN["0. 입력 피드 (RawFeedItem[]) & 리스크 제약조건<br/>- max_position_pct / max_sector_pct / max_drawdown_pct"]
    
    IN --> S["1. Sentinel / Sanitizer 에이전트 (전처리·방어)"]
    
    S -->|"인젝션 / 루머 / 과장광고 탐지"| Q["격리함 (QuarantinedItem[])<br/>- PromptInjection<br/>- UnverifiedRumor<br/>- ExaggeratedHype"]
    S -->|"검증 통과 & 문단 분할"| P["정제 문단셋 (SanitizedPassage[])<br/>태그 부여: [DOC-ID:P#] + StanceHint"]
    
    P --> D_BULL["2A. Bull (강세론자)<br/>긍정 근거 인용 주장"]
    P --> D_BEAR["2B. Bear (약세론자)<br/>부정 근거 인용 주장"]
    P --> D_MACRO["2C. Macro-Quant (거시·계량)<br/>거시 지표 기반 레짐 주장"]
    
    D_BULL --> J["3. Fact-Checker & Judge 에이전트 (검증·판결)"]
    D_BEAR --> J
    D_MACRO --> J
    P -.->|"원문 ID/문단 교차 대조"| J
    
    J -->|"인용 누락 / 문서 불일치"| DISC["폐기 (DiscardedUncited / Mismatch)"]
    J -->|"교차 검증 통과"| SCORE["유효 점수 합산<br/>Bull vs Bear vs Macro-Quant"]
    
    SCORE -->|"|Bull - Bear| <= 0.15 (동점/근소)"| TIE["동점자 타이브레이커 작동<br/>Macro-Quant 기준 NeutralHold 판결"]
    SCORE -->|"명확한 점수 차이"| DIR["방향성 판결<br/>Bullish 또는 Bearish"]
    
    TIE --> CAL["확률 보정 (Brier Score 대비)<br/>Shrinkage & [0.15, 0.85] 클램핑"]
    DIR --> CAL
    
    CAL --> PORT["4. Portfolio & Explainer 에이전트 (출력)"]
    PORT -->|"1) 섹터 비중 상한 적용<br/>2) 최대 낙폭(Drawdown) 제어<br/>3) 단일 종목 비중 상한 적용"| ALLOC["모의 포트폴리오 비중표 +<br/>초보 투자자용 쉬운 설명 + 투자 유의 고지"]
```

---

## 2. GUI 화면 프레임플로우 (UI Screen & State Flow)

`MoiraiFlowApp` (`src/app.rs`)은 단일 진실 공급원(`feeds`, `constraints`, `simulate_hallucinations`)을 기준으로, 입력 변경 시 즉시 `run_pipeline()`을 실행하여 모든 화면 프레임(`ActiveTab`)을 동기화합니다.

```mermaid
stateDiagram-v2
    [*] --> Frame0_Input: 앱 시작 (기본 시나리오 1 로드 & 파이프라인 실행)

    state "0. 피드 & 제약조건 (InputAndConfig)" as Frame0_Input
    state "1. Sentinel 방어 (Sentinel)" as Frame1_Sentinel
    state "2. 3인 토론 (Debate)" as Frame2_Debate
    state "3. Fact-Checker & Judge (Judge)" as Frame3_Judge
    state "4. Portfolio & Explainer (Portfolio)" as Frame4_Portfolio

    Frame0_Input --> Frame1_Sentinel: 상단 탭 클릭
    Frame1_Sentinel --> Frame2_Debate: 상단 탭 클릭
    Frame2_Debate --> Frame3_Judge: 상단 탭 클릭
    Frame3_Judge --> Frame4_Portfolio: 상단 탭 클릭

    Frame0_Input --> Frame0_Input: 시나리오 변경 / 피드 추가·삭제 / 슬라이더 조정 → rerun()
    Frame1_Sentinel --> Frame0_Input: 상단 탭 클릭
    Frame2_Debate --> Frame0_Input: 상단 탭 클릭
    Frame3_Judge --> Frame0_Input: 상단 탭 클릭
    Frame4_Portfolio --> Frame0_Input: 상단 탭 클릭
```

### 프레임별 화면 구성 및 역할
1. **상단 고정 헤더 (`TopBottomPanel::top`)**
   - 시나리오 프리셋 선택 (`1. 인젝션·루머 방어`, `2. 동점자 타이브레이커`, `3. 긴축·약세장 낙폭 제한`)
   - `환각/오인용 테스트` 토글 & `▶ 파이프라인 실행` 버튼
   - 5개 프레임 전환 탭 (각 탭 라벨에 실시간 통과/차단/폐기/낙폭 요약 배지 표시)
2. **프레임 0 (`0. 피드 & 제약조건`)**
   - 좌측: 현재 입력 피드 카드 목록 + 새 피드 직접 입력 폼 (`문서 ID`, `제목`, `출처`, `유형`, `본문`)
   - 우측: 리스크 제약조건 슬라이더 (`단일 종목 최대 비중`, `단일 섹터 최대 비중`, `최대 낙폭 제한`) + 4단계 실시간 요약 카드
3. **프레임 1 (`1. Sentinel 방어`)**
   - 2단 분할: 좌측 `격리·차단된 위험 피드` (차단 사유 및 원문 발췌) / 우측 `검증 통과 & 태깅된 문단` (`[DOC-ID:P#]` 태그 및 성향 힌트)
4. **프레임 2 (`2. 3인 토론`)**
   - 3단 분할: `Bull (강세론자)` / `Bear (약세론자)` / `Macro-Quant (거시·계량)` 카드 컬럼, 각 주장의 확신도와 인용 태그(`[DOC:P#]` 또는 `[인용 없음!]`) 표시
5. **프레임 3 (`3. Fact-Checker & Judge`)**
   - 상단 판결 패널: 최종 방향성, 보정 상승 확률(%), Brier Score 예상치, 폐기 건수, 타이브레이커 작동 사유
   - 하단 검증 로그: 모든 주장에 대해 `검증 통과` vs `폐기 (인용 누락)` vs `폐기 (문서 불일치)` 판정 결과 표시
6. **프레임 4 (`4. Portfolio & Explainer`)**
   - 상단 제약조건 준수 여부 & 예상 최대 낙폭 비교
   - 중단 모의 자산 배분 프로그레스 바 (종목, 티커, 섹터, 비중, 예상 낙폭, 편입 근거)
   - 하단 초보 투자자용 쉬운 설명 박스 & 교육 목적 투자 유의 고지 배너

---

## 3. 단계 간 보안·검증 게이트 규칙

| 게이트 | 담당 에이전트 | 차단/보정 조건 | 처리 결과 |
| :--- | :--- | :--- | :--- |
| **Gate 1** | Sentinel | 프롬프트 인젝션, 루머, 과장 광고/협찬 탐지 | 격리함 이동 (토론 단계 진입 불가) |
| **Gate 2** | Fact-Checker | `citation == None` 또는 Sentinel 데이터셋에 없는 `[DOC:P#]` | 주장 즉시 폐기 (점수 합산 제외) |
| **Gate 3** | Judge Tie-Breaker | `|Bull - Bear| <= 0.15` 또는 유효 근거 0건 | `NeutralHold` 판결 및 확률 `0.50` 부근 수축 |
| **Gate 4** | Portfolio Guard | 섹터 상한 / 최대 낙폭 / 단일 종목 상한 초과 | 안전자산(`US-TBILL`) 또는 현금성 자산으로 자동 리밸런싱 |
