# MoiraiFlow — Frame & Pipeline Flow Architecture

## 1. End-to-End Multi-Agent Data & Control Flow

```mermaid
flowchart TD
    MKT["Live / Historical NSE Market Sync<br/>(^NSEI, TCS.NS, INFY.NS, RELIANCE.NS, HDFCBANK.NS, SUNPHARMA.NS, GOLDBEES.NS, LIQUIDBEES.NS)"]
    MKT -->|"3M Empirical Max Drawdown & INR Quotes"| PORT
    MKT -.->|"+ Inject Live NSE Feeds"| IN

    IN["0. Input Feeds (RawFeedItem[]) & Risk Guardrails<br/>- max_position_pct / max_sector_pct / max_drawdown_pct"]
    IN --> S["1. Sentinel / Sanitizer Agent (Pre-Processing & Defense)"]

    S -->|"Injection / Rumor / Hype Detected"| Q["Quarantine Vault (QuarantinedItem[])<br/>- PromptInjection<br/>- UnverifiedRumor<br/>- ExaggeratedHype"]
    S -->|"Verified & Split into Passages"| P["Sanitized Dataset (SanitizedPassage[])<br/>Tagged: [DOC-ID:P#] + StanceHint"]

    P --> D_BULL["2A. Bull (Growth Advocate)<br/>Cites verified upside passages"]
    P --> D_BEAR["2B. Bear (Risk Skeptic)<br/>Cites verified downside passages"]
    P --> D_MACRO["2C. Macro-Quant (Regime Anchor)<br/>Cites RBI / CPI / NIFTY 50 passages"]

    D_BULL --> J["3. Fact-Checker & Judge Agent (Audit & Verdict)"]
    D_BEAR --> J
    D_MACRO --> J
    P -.->|"Gate 2: Doc ID & Semantic Alignment Cross-Check"| J

    J -->|"Uncited / Missing Doc / Distorted Polarity"| DISC["Discarded Claims<br/>(Zero score impact)"]
    J -->|"Cross-Verified"| SCORE["Verified Score Aggregation<br/>Bull vs Bear vs Macro-Quant"]

    SCORE -->|"|Bull - Bear| <= 0.15 (Deadlock)"| TIE["Anti-Manipulation Tie-Breaker<br/>Macro-Quant Anchor -> Neutral / Hold"]
    SCORE -->|"Clear Verified Lead"| DIR["Directional Verdict<br/>Bullish or Bearish"]

    TIE --> CAL["Brier Score Probability Calibration<br/>Shrinkage toward 0.50 & [0.15, 0.85] Clamp"]
    DIR --> CAL

    CAL --> PORT["4. Portfolio & Explainer Agent (INR Output)"]
    PORT -->|"1) Sector Cap Projection<br/>2) Empirical 3M Drawdown Guard<br/>3) Single-Position Cap & Cash Reserve"| ALLOC["Simulated NSE Portfolio +<br/>Beginner Plain-English Guide + ToS / Non-SEBI Disclaimer"]
```

---

## 2. Interactive 2D Node Canvas UI Flow (`src/app.rs`)

`MoiraiFlowApp` renders an interactive pannable/zoomable 2D canvas paired with a context-sensitive right-hand Inspector panel and a floating Settings window.

```mermaid
stateDiagram-v2
    [*] --> CanvasReady: App Launch (Load Preset 1 + Background NSE Sync)

    state "2D Node Canvas + Right Inspector" as CanvasReady {
        Node0_Input --> Node1_Sentinel: Stage 1 Signal Pulse
        Node1_Sentinel --> Node2_Debate: Stage 2 Fan-Out Pulses (Bull / Bear / Macro)
        Node2_Debate --> Node3_Judge: Stage 3 Convergence + Gate 2 Cross-Check Arc
        Node3_Judge --> Node4_Portfolio: Stage 4 Calibrated Prob & Brier Pulse
    }

    CanvasReady --> SettingsModal: Click [AI & Data Settings]
    SettingsModal --> CanvasReady: Fetch API Models / Test Connection / Save
```

### Canvas & Inspector Components
1. **Top Control Bar (`TopBottomPanel::top`)**
   - Scenario preset selector, `Hallucination Test` toggle, and **`▶ Run Pipeline` / `▶ Run AI Pipeline`** trigger with live stage counter.
   - **`[NSE] Sync Live Quotes`**, **`+ Inject Live NSE Feeds`**, and live `NIFTY 50: ₹...` ticker badge.
   - **`⚙ AI & Data Settings`** modal toggle, active engine badge, and canvas camera controls (`Reset View`, `Auto-Align`, `Zoom %`).
2. **Central 2D Node Canvas (`CentralPanel`)**
   - 7 draggable node cards connected by cubic Bezier wires with directional arrowheads, midpoint metric pills, and animated glowing signal pulses during execution.
3. **Right Inspector Panel (`SidePanel::right`)**
   - Dynamically displays and edits the selected node: live NSE quote table, risk guardrail sliders, custom feed editor, quarantined threats, agent debate cards, citation verification audit log, and simulated NSE `INR` allocations.

---

## 3. Deterministic Security & Risk Gates

| Gate | Owner Agent | Trigger Condition | Deterministic Action |
| :--- | :--- | :--- | :--- |
| **Gate 1** | Sentinel | Obfuscated prompt injection, unverified rumor, or paid hype | Quarantined before reaching debate agents or external LLMs |
| **Gate 2** | Fact-Checker | `citation == None`, non-existent `[DOC:P#]`, or semantic/polarity distortion | Claim discarded (`0.0` weight in Judge aggregation) |
| **Gate 3** | Judge Tie-Breaker | `|Bull - Bear| <= 0.15` or zero surviving directional claims | Enforces `Neutral / Hold` and shrinks probability to `0.50` |
| **Gate 4** | Portfolio Guard | Sector cap, 3M max drawdown limit, or single-position cap exceeded | Shifts excess weight into `LIQUIDBEES.NS` and `INR-CASH` |
