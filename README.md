# MoiraiFlow — Manipulation-Resistant Multi-Agent Indian Market (NSE) Analyzer

**PromptWaves Hackathon Submission**  
Rust(`eframe`/`egui`) 기반 2D 노드 캔버스 GUI 위에서 **실시간 및 과거 인도 주식시장(NSE `.NS` / NIFTY 50) 데이터**를 수집하고, 프롬프트 인젝션 방어·문단 인용 교차검증·동점자 타이브레이커·Brier 확률 보정을 거쳐 리스크 제약(종목·섹터·최대낙폭)을 준수하는 모의 포트폴리오를 설계하는 다중 에이전트 시스템입니다.

---

## 1. 아키텍처 요약 (4-Stage Anti-Manipulation Pipeline)

단순히 에이전트 수만 늘리지 않고 **전처리 보안 방어**와 **사후 인용 검증·동점 판결**을 토론 에이전트로부터 분리했습니다.

1. **Sentinel / Sanitizer 에이전트 (`src/agents/sentinel.rs`)**
   - 뉴스·소셜 피드에서 **프롬프트 인젝션**(난독화·공백 삽입 포함), **출처 불명 루머**(공식 해명 공시는 오탐 제외), **과장 광고/리딩방 홍보**를 1차 격리합니다.
   - 통과한 원문만 문단 단위로 분할하여 `[DOC-ID:P#]` 태그를 부여해 다음 단계로 전달합니다.
2. **3인 토론 에이전트 — Bull / Bear / Macro-Quant (`src/agents/debate.rs`, `src/ai_client.rs`)**
   - 내장 규칙 엔진 또는 외부 AI API(OpenAI 호환 / Google Gemini / Anthropic Claude)를 통해 Sentinel이 태깅한 `[DOC-ID:P#]` 근거만을 인용하여 강세·약세·거시 관점에서 논쟁합니다.
3. **Fact-Checker & Judge 에이전트 (`src/agents/judge.rs`)**
   - **인용 교차 검증**: 인용 누락(`DiscardedUncited`), 문서 미존재(`DiscardedMismatch`), 원문 성향·어휘 왜곡(`DiscardedDistorted`) 주장을 즉시 폐기합니다.
   - **동점자 타이브레이커**: `|Bull - Bear| <= 0.15` 동점 구간에서는 조작 방어 원칙에 따라 `Macro-Quant`(`^NSEI` / RBI 거시 지표) 앵커 기준 `NeutralHold` 판결을 내립니다.
   - **확률 보정**: 과신 벌점을 줄이도록 사전 확률 `0.5` 방향으로 수축 및 `[0.15, 0.85]` 클램핑하여 **Brier Score** 대비 보정 상승 확률을 산출합니다.
4. **Portfolio & Explainer 에이전트 (`src/agents/portfolio.rs`)**
   - 인도 NSE 상장 대형주(`TCS.NS`, `INFY.NS`, `RELIANCE.NS`, `HDFCBANK.NS`, `SUNPHARMA.NS`)와 방어형 ETF(`GOLDBEES.NS`, `LIQUIDBEES.NS`)를 대상으로 **단일 종목 비중 상한**, **섹터 비중 상한**, **실측 3개월 최대 낙폭(Drawdown) 상한**을 동시에 만족하는 루피(`₹ INR`) 기준 모의 포트폴리오와 초보 투자자용 쉬운 설명·투자 유의 고지를 생성합니다.

---

## 2. 인도 시장 데이터 소스 및 출처 명시 (Data Sources & Attribution)

PromptWaves 해커톤 가이드라인에 따라 본 프로젝트는 아래의 **실시간 및 과거 인도 시장 데이터(Live & Historical Indian Market Data)** 소스를 사용하며 출처를 명확히 밝힙니다.

| 우선순위 | 데이터 소스 | 구현 위치 | 대상 티커 (NSE) | 활용 지표 및 출처 설명 |
| :---: | :--- | :--- | :--- | :--- |
| **1 (기본)** | **`yfinance`** (Python 오픈소스 라이브러리) | `scripts/fetch_nse_yfinance.py`<br/>`src/market_data.rs` | `^NSEI` (NIFTY 50), `TCS.NS`, `INFY.NS`, `RELIANCE.NS`, `HDFCBANK.NS`, `SUNPHARMA.NS`, `GOLDBEES.NS`, `LIQUIDBEES.NS` | Yahoo Finance 공개 시장 데이터를 통해 최근 3개월 일봉(OHLCV), 현재가(`₹ INR`), 일간 등락률(`1D %`), 1개월 수익률(`1M %`), 연율화 변동성, **실측 3개월 최대 낙폭(Max Drawdown %)** 산출 (별도 API 키 불필요) |
| **2 (폴백)** | **Yahoo Finance v8 Chart REST** | `src/market_data.rs` (`fetch_via_yahoo_rest`) | 동일 (`.NS` 및 `^NSEI`) | Python 미설치 환경에서 순수 Rust(`ureq`)로 동일 3개월 인도 NSE 시계열 및 리스크 지표 산출 |
| **3 (선택)** | **Upstox Developer API v2** | `src/market_data.rs` (`fetch_via_upstox`) | `NSE_INDEX\|Nifty 50` 및 `NSE_EQ\|INE...` ISIN 키 | 사용자가 본인 계정의 `UPSTOX_ACCESS_TOKEN`을 입력한 경우에 한해 실시간 최종체결가(LTP) 조회 |
| **4 (오프라인)** | **Historical NSE Baseline Snapshot** | `src/market_data.rs` (`default_historical_nse_snapshot`) | 동일 8개 NSE 자산 | 네트워크 단절 환경에서도 즉시 재현 가능한 과거 NSE 3개월 실측 기준 스냅샷 제공 |

### 데이터 출처 표기 (Attribution)
- **National Stock Exchange of India (NSE)**: 대상 종목 및 NIFTY 50 지수의 원시 상장 시장입니다. 본 프로젝트는 NSE의 공식 보증이나 제휴를 받지 않은 독립 해커톤 연구 프로젝트입니다.
- **`yfinance` / Yahoo Finance**: Ran Aroussi의 오픈소스 `yfinance` 라이브러리 및 Yahoo Finance 공개 차트 데이터를 비상업적·교육·연구 목적으로 참조합니다.
- **Upstox Developer API**: RKSV Securities India Pvt. Ltd. (Upstox)의 개발자 API 규격을 따릅니다.

---

## 3. 데이터 제공업체 이용약관 준수 및 법적 고지 (Terms of Service & Disclaimer)

1. **비상업적·개인 연구 용도 한정 (Personal & Educational Use Only)**
   - 본 애플리케이션이 조회하는 모든 인도 시장 시세 데이터는 해커톤 시연, 학술 연구 및 개인 학습 용도로만 사용되며, 제3자에게 상업적으로 재판매·재배포하거나 공개 데이터 피드로 중계하지 않습니다.
2. **Upstox 데이터 개인 사용 원칙 준수**
   - Upstox Developer API 이용약관에 따라 Upstox 시세 데이터는 **토큰을 발급받은 계정 소유자 본인의 개인적 용도(Personal Use)**로만 사용해야 합니다.
   - 보안을 위해 MoiraiFlow는 기본적으로 `Upstox Access Token`과 외부 `AI API Key`를 디스크(`moirai_settings.json`)에 평문 저장하지 않고 메모리 또는 로컬 환경변수(`UPSTOX_ACCESS_TOKEN`)에서만 읽습니다.
3. **투자 유의 고지 (Not Investment Advice / Non-SEBI Advisory)**
   - 본 소프트웨어의 출력 결과는 교육 및 알고리즘 검증을 위한 **모의 포트폴리오 시뮬레이션**이며, 인도 증권거래위원회(SEBI) 또는 금융 당국에 등록된 투자 자문·매매 추천·수익 보장이 아닙니다.

---

## 4. 설치 및 실행 방법 (Build & Run)

### 사전 요구사항
- **Rust**: `rustc` / `cargo` (Edition 2021 이상)
- **Python 3 + `yfinance`** *(권장 — 미설치 시에도 내장 Rust REST 폴백으로 동작)*:
  ```powershell
  pip install yfinance
  ```

### 테스트 및 GUI 실행
```powershell
cd C:\Users\USER\OneDrive\Desktop\MoiraiFlow

# 단위 테스트 실행 (보안 필터, 인용 왜곡 차단, 타이브레이커, NSE 포트폴리오 제약 검증)
cargo test

# 2D 노드 캔버스 GUI 실행 (실행 시 백그라운드에서 인도 NSE 시세 자동 동기화)
cargo run
```

### 주요 GUI 사용법
- **`🇮🇳 NSE 시세 동기화`**: 설정된 데이터 소스(`yfinance` 기본)에서 최신 `^NSEI` 및 `.NS` 종목 시세·3개월 최대낙폭을 갱신합니다.
- **`+ 실시간 NSE 피드 주입`**: 동기화된 실제 인도 시장 수치 리포트(`NSE-NIFTY50`, `NSE-EQ-POS`, `NSE-EQ-RISK`)를 입력 피드로 주입해 에이전트 토론과 판결에 즉시 반영합니다.
- **`⚙ AI & 데이터 설정`**:
  - 인도 시장 데이터 소스(`yfinance` / `Yahoo REST` / `Upstox API` / `오프라인 스냅샷`) 전환
  - 외부 LLM API(OpenAI 호환 / Google Gemini / Anthropic Claude) 설정 및 **`API 모델 목록 조회`** 버튼으로 각 API 서버의 실시간 지원 모델 목록을 조회·검색하여 드롭다운에서 즉시 선택·적용 지원
