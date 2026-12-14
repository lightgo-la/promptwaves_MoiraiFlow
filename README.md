<img width="723" height="505" alt="leeyohan" src="https://github.com/user-attachments/assets/54a23cb5-75c8-461a-969a-f1cd3608a8aa" />

# MoiraiFlow — Manipulation-Resistant Multi-Agent Indian Market (NSE) Analyzer

![Antigravity](https://img.shields.io/badge/Agent-Antigravity-4285F4?logo=google&logoColor=white)
![Antigravity IDE](https://img.shields.io/badge/IDE-Antigravity%20IDE-0F9D58?logo=google&logoColor=white)
![Rust](https://img.shields.io/badge/Language-Rust-000000?logo=rust&logoColor=white)
![Python](https://img.shields.io/badge/Language-Python-3776AB?logo=python&logoColor=white)

**PromptWaves Hackathon Submission**  
MoiraiFlow is a native Rust (`eframe` / `egui`) 2D node-canvas desktop application that ingests **live and historical Indian stock market data (NSE `.NS` / NIFTY 50)**, isolates prompt-injection and rumor manipulation before reasoning, enforces deterministic passage-level citation verification with an anti-manipulation tie-breaker and Brier-score probability calibration, and builds a risk-constrained simulated `INR` portfolio.

<img width="1974" height="1109" alt="MoiraFlow" src="https://github.com/user-attachments/assets/799d4ced-825d-4e3b-a3f3-ea3d7816125d" />


▶️ Watch the Demo Video: https://youtu.be/JyJLfMxi218

<img width="723" height="505" alt="leeyohan" src="https://github.com/user-attachments/assets/54a23cb5-75c8-461a-969a-f1cd3608a8aa" />

---

## 1. Architecture Overview (4-Stage Anti-Manipulation Pipeline)

Rather than scaling agent headcount blindly, MoiraiFlow strictly separates **pre-reasoning threat sanitization** and **post-reasoning citation & tie-breaker adjudication** from the debate agents:

1. **Stage 1 — Sentinel / Sanitizer Agent (`src/agents/sentinel.rs`)**
   - Screens incoming financial news and social feeds to quarantine **prompt injections** (including zero-width and whitespace-obfuscated directives), **unverified rumors** (while exempting official corporate exchange rebuttals), and **exaggerated promotional hype / paid pump solicitation**.
   - Splits verified documents into indexed passages tagged solely with `[DOC-ID:P#]` and forwards them downstream.
2. **Stage 2 — 3-Agent Debate: Bull / Bear / Macro-Quant (`src/agents/debate.rs`, `src/ai_client.rs`)**
   - Operates either via the offline deterministic rule engine or an external LLM API (**OpenAI-Compatible**, **Google Gemini**, or **Anthropic Claude**, with live model discovery).
   - Debate agents argue from distinct analytical perspectives citing **only** `[DOC-ID:P#]` passages cleared by Sentinel.
3. **Stage 3 — Fact-Checker & Judge Agent (`src/agents/judge.rs`)**
   - **Citation & Semantic Alignment Cross-Check**: Immediately discards uncited claims (`DiscardedUncited`), claims referencing non-existent passages (`DiscardedMismatch`), and claims that hijack a real citation while inverting polarity or fabricating unrelated terms (`DiscardedDistorted`).
   - **Anti-Manipulation Tie-Breaker**: When verified Bull and Bear scores tie within `<= 0.15`, the Judge consults the `Macro-Quant` anchor (`^NSEI` / RBI liquidity regime) and defaults conservatively to `Neutral / Hold`.
   - **Brier Score Calibration**: Shrinks raw directional probabilities toward a `0.50` prior and clamps to `[0.15, 0.85]` to minimize overconfidence penalties against Brier Score benchmarks.
4. **Stage 4 — Portfolio & Explainer Agent (`src/agents/portfolio.rs`)**
   - Allocates across NSE large-caps (`TCS.NS`, `INFY.NS`, `RELIANCE.NS`, `HDFCBANK.NS`, `SUNPHARMA.NS`) and defensive NSE ETFs (`GOLDBEES.NS`, `LIQUIDBEES.NS`), strictly enforcing **Max Single Position (%)**, **Max Sector Weight (%)**, and **Empirical 3-Month Max Drawdown (%)** caps.
   - Generates a plain-English summary for beginner investors alongside mandatory educational and regulatory disclaimers.

---

## 2. Indian Market Data Sources & Attribution

In compliance with the **PromptWaves Hackathon** guidelines, MoiraiFlow integrates live and historical Indian market data and attributes every source below:

| Priority | Data Source | Implementation | Covered NSE Tickers | Metrics & Attribution |
| :---: | :--- | :--- | :--- | :--- |
| **1 (Default)** | **`yfinance`** (Open-Source Python Library) | `scripts/fetch_nse_yfinance.py`<br/>`src/market_data.rs` | `^NSEI` (NIFTY 50), `TCS.NS`, `INFY.NS`, `RELIANCE.NS`, `HDFCBANK.NS`, `SUNPHARMA.NS`, `GOLDBEES.NS`, `LIQUIDBEES.NS` | Fetches 3-month daily OHLCV from Yahoo Finance to compute latest `INR (₹)` price, `1D %` change, `1M %` return, annualized volatility, and **empirical 3-month Max Drawdown (%)** (no API key required). |
| **2 (Fallback)** | **Yahoo Finance v8 Chart REST** | `src/market_data.rs` (`fetch_via_yahoo_rest`) | Same 8 NSE symbols | Pure-Rust (`ureq`) fallback computing identical 3-month NSE risk metrics when Python is not installed. |
| **3 (Optional)** | **Upstox Developer API v2** | `src/market_data.rs` (`fetch_via_upstox`) | `NSE_INDEX\|Nifty 50` and `NSE_EQ\|INE...` ISIN keys | Queries live LTP quotes when the user supplies their personal `UPSTOX_ACCESS_TOKEN`. |
| **4 (Offline)** | **Historical NSE Baseline Snapshot** | `src/market_data.rs` (`default_historical_nse_snapshot`) | Same 8 NSE symbols | Reproducible offline fallback snapshot of historical 3-month NSE metrics. |

### Source Attribution
- **National Stock Exchange of India (NSE)**: Primary listing exchange for the NIFTY 50 benchmark and `.NS` equities/ETFs analyzed in this project. MoiraiFlow is an independent hackathon research project and is not affiliated with or endorsed by NSE.
- **`yfinance` / Yahoo Finance**: Powered by Ran Aroussi's open-source `yfinance` library accessing publicly available Yahoo Finance chart data for non-commercial research.
- **Upstox Developer API**: Integrates with the RKSV Securities India Pvt. Ltd. (Upstox) v2 market-quote specification.

---

## 3. Terms of Service Compliance & Regulatory Disclaimer

1. **Personal, Educational & Non-Commercial Research Use Only**
   - All market data accessed by MoiraiFlow is used strictly for personal learning, academic research, and PromptWaves hackathon demonstration. Market data is never resold, redistributed, or rebroadcast as a commercial feed.
2. **Upstox Personal-Use Restriction**
   - In accordance with the Upstox Developer API Terms of Service, Upstox market quotes may **only** be used for personal, non-commercial use by the individual Upstox account holder.
   - By default, MoiraiFlow redacts `UPSTOX_ACCESS_TOKEN` and external `AI API Keys` from disk persistence (`moirai_settings.json`), holding credentials exclusively in memory or reading from local environment variables.
3. **Not Investment Advice (Non-SEBI Advisory)**
   - Outputs produced by MoiraiFlow are **simulated educational portfolios** designed to demonstrate manipulation-resistant multi-agent reasoning. Nothing in this software constitutes SEBI-registered investment advice, a solicitation to buy or sell securities, or a guarantee of financial returns.

---

## 4. Build, Test & Run Instructions

### Prerequisites
- **Rust Toolchain**: `rustc` and `cargo` (Edition 2021+)
- **Python 3 + `yfinance`** *(Recommended — pure-Rust Yahoo REST fallback runs automatically if Python is absent)*:
  ```bash
  pip install yfinance
  ```

### Run Unit Tests & Launch 2D Canvas GUI
```bash
# Run all 15 unit tests (injection defense, citation distortion audit, tie-breaker, NSE portfolio caps, AI model discovery)
cargo test

# Launch the interactive 2D Node Canvas GUI (auto-syncs live NSE market data in the background)
cargo run
```

### Key GUI Controls
- **`▶ Run Pipeline` / `▶ Run AI Pipeline`**: Executes the 4-stage pipeline with real-time node halo and wire signal-pulse visualization across the 2D canvas.
- **`[NSE] Sync Live Quotes`**: Refreshes live/historical `^NSEI` and `.NS` prices and 3-month drawdowns from the active market data provider.
- **`+ Inject Live NSE Feeds`**: Converts the latest synced NSE metrics into verifiable input documents (`NSE-NIFTY50`, `NSE-EQ-POS`, `NSE-EQ-RISK`) for agent debate.
- **`Themes (20)` / `Black` / `Light` / `◀ ▶`**:
  - Instant switching across **20 curated studio visual themes** spanning **Pure Black / OLED** (`01. Pure Black OLED`, `02. Obsidian Carbon`, `03. Bloomberg Terminal`), **Designer Dark** (`04. Midnight Quant`, `05. Mumbai Dalal Night`, `06. Tokyo Night`, `07. Nord Frost`, `08. Catppuccin Mocha`, `09. Gruvbox Espresso`, `10. Emerald Matrix`, `11. Cyberpunk Synth`, `12. Blueprint Architect`), and **Studio Light** (`13. Pure Daylight`, `14. Crisp Porcelain`, `15. Financial Times Warm`, `16. Solarized Parchment`, `17. Ivory Ledger`, `18. Frost Glass Light`, `19. Mint Sage Light`, `20. Lavender Mist Light`) with custom dot, line, and crosshair canvas grids, floating HUD controls, and a live 2D node minimap.
- **`⚙ Settings`**:
  - Switch Indian market data providers (`yfinance`, `Yahoo REST`, `Upstox API`, `Historical Snapshot`).
  - Configure external LLM providers (`OpenAI-Compatible`, `Google Gemini`, `Anthropic Claude`) and click **`Fetch API Models`** to query live available models from the provider's `/models` endpoint and apply them from a searchable dropdown.
