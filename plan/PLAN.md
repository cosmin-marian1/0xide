# PLAN — 0xide (Rust DAW + AI Sound Engineer)

> **Viziune**: DAW open-source în Rust, rapid, fără abonamente, cu plugin-uri stock de mix/master by default și un **Inginer de Sunet AI** integrat prin API (OpenAI-compatible / Ollama local) care analizează audio-ul și reglează parametri DSP editabili.
> **Strategie**: *Vocal Studio First* — V0.1 funcțional end-to-end, apoi Multi-Track (V0.2) și Pattern/Piano Roll stil FL (V0.3).

---

## 0. Sumar executiv

- **Orchestrare**: groupchat, 3 agenți — `@gpt` (codex), `@deepseek` (opencode), `@gemini` (agy). Protocol în `plan/RULES.md`.
- **UI**: Tauri v2 + React/TypeScript (Liquid Glass); UI-ul legacy `egui` a fost eliminat (task T1).
- **7 taskuri V0.1** (`#1`–`#7`), organizate în valuri de paralelizare, grupate în **6 milestone-uri (M0–M6)**.
- **Sursa unică de adevăr între crate-uri**: `plan/fise/contracts.md` (tipurile `shared`).

---

## 1. Arhitectură & Ownership

| Agent | CLI / Model | Crate-uri & fișiere proprii | Responsabilitate |
|---|---|---|---|
| **gpt** | `codex` | `Cargo.toml` (workspace), `crates/shared/**`, `crates/audio-engine/**`, `plan/fise/contracts.md`, `plan/qa/bugs.md` | Contracte, audio engine (`cpal`, record/export), integrare finală + QA |
| **deepseek** | `opencode` | `crates/dsp/**` | Lanț DSP stock (EQ, Comp, De-Esser, Gate, Sat, Limiter), analyzer FFT/LUFS, teste numerice |
| **gemini** | `agy` | `crates/ai-mixer/**`, `crates/ui-tauri/web/**` | Client AI Engineer (API + Ollama + clamping), UI (Tauri v2 + React/TypeScript) |

**Graful crate-urilor** (dependențe într-o singură direcție, fără cicluri):

```
shared (serde)                    ← fără dependențe interne
   ▲
   ├── dsp (realfft, ebur128)     ← depinde de shared (VocalChainParams, AudioAnalysisReport)
   ├── audio-engine (cpal, hound/symphonia, rtrb, triple-buffer) ← depinde de shared + dsp
   ├── ai-mixer (reqwest, serde_json)                            ← depinde de shared + dsp (tipuri)
   └── ui-tauri (Tauri v2 + React/TS) ← depinde de shared + dsp + audio-engine + ai-mixer
```

> `ui` nu atinge niciodată `audio-engine`/`ai-mixer`/`dsp` pe thread-ul audio direct; comunică prin `EngineCommand` (trimis, lock-free) și `MeterSnapshot` (citit, `triple_buffer`).

---

## 2. Roadmap & Milestone-uri

| Milestone | Taskuri | Conținut | Exit gate (Definition of Done) |
|---|---|---|---|
| **M0 — Bootstrap & Contracte** | `#1` | Workspace + `shared` | `cargo check --workspace` + `cargo test -p shared` verde |
| **M1 — DSP** | `#2`, `#3` | Lanț vocal + analyzer | `cargo test -p dsp` + `clippy -D warnings` verde |
| **M2 — Engine & AI Mixer** | `#4`, `#5` | Playback/record/export + AI Engineer | `cargo test -p audio-engine` + `-p ai-mixer` verde |
| **M3 — V0.1 Vocal Studio 🚀** | `#6`, `#7` | UI + integrare end-to-end | `cargo test --workspace` verde + WAV exportat valid |
| **M4 — V0.2 Multi-Track** | (scope) | Bus-uri, sends, multi-track | vezi §5 |
| **M5 — V0.3 Pattern/Piano Roll** | (scope) | Sequencer stil FL + sampler | vezi §5 |
| **M6 — CLAP** | (backlog) | Hosting plugin-uri externe | vezi §5 |

---

## 3. Graful de dependențe (DAG) & valurile de paralelizare

```
#1 (shared) ──┬──► #2 (dsp chain) ──► #3 (analyzer) ──► #5 (ai-mixer) ──┐
              │                                                        │
              └──► #4 (audio-engine) ─────────────────────────────► #6 (ui) ──► #7 (integrate)
```

**Trac per agent** (cine face ce, în ordine):

| Agent | Trac | Blocat de |
|---|---|---|
| gpt | `#1` → `#4` → `#7` | `#4` așteaptă `#2`; `#7` așteaptă `#6` |
| deepseek | `#2` → `#3` | ambele așteaptă `#1` |
| gemini | `#5` → `#6` | `#5` așteaptă `#1` (tipuri) + `#3` (analyzer); `#6` așteaptă `#2` + `#4` + `#5` |

**Valuri de paralelizare**:

- **Wave 0 (secvențial)**: `#1` — gate global, nimic nu pornește înainte.
- **Wave 1 (paralel)**: `#2` (deepseek) și începutul lui `#4` (gpt, cu `VocalChain` stub) pornesc imediat după `#1`. `#5` (gemini) pornește după `#1` cu `AudioAnalysisReport` stubbed, se validează cu `#3` real când e gata.
- **Wave 2 (paralel)**: `#3` (deepseek, după `#2`), `#4` finalizează după `#2`, `#5` finalizează după `#3`.
- **Wave 3 (secvențial)**: `#6` (după `#2`+`#4`+`#5`), apoi `#7` (după `#6`).

> Regulă anti-deadlock: dacă un agent e blocat de altul >1 zi de lucru, face stub pe API-ul public din `contracts.md` (nu blochează firul) și notează blocajul în chat cu `@<agent>`.

---

## 4. Taskurile V0.1 (detaliate)

Format fiecare: **Fișiere** · **API/contract** · **Acceptare** · **Verificare** · **Branch**.

### M0 — #1 @gpt — Workspace + `crates/shared` [x]
- **Fișiere**: `Cargo.toml` (workspace), `.gitignore`, `crates/shared/Cargo.toml`, `crates/shared/src/{lib.rs, params.rs, analysis.rs, engine.rs, ai.rs}`, schelete goale (`Cargo.toml` + `src/lib.rs` / `src/main.rs`) pentru `crates/{dsp,audio-engine,ai-mixer,ui}`, actualizare `plan/fise/contracts.md`.
- **Notă anti-conflict**: toate cele 5 crate-uri sunt declarate din start în root `Cargo.toml`, ca niciun alt agent să nu mai atingă `Cargo.toml` din root.
- **API/contract** (din `contracts.md`, + completare):
  - `params.rs`: `EqBand`, `VocalChainParams` (exact ca în contracts.md) + `VocalChainParams::default()` (preset neutru: gate -60 dB, EQ flat, comp 2:1 / -18 dB, sat drive 0, limiter -1 dB) + `VocalChainParams::clamped()`.
  - `analysis.rs`: `AudioAnalysisReport` (toate câmpurile + benzi spectrale).
  - `engine.rs`: `EngineCommand` (enum cu variantele din contracts.md) + `MeterSnapshot` (`Copy`).
  - `ai.rs`: **`AiEngineerRequest`** și **`AiEngineerResponse`** (NOI — de adăugat în contracts.md):
    ```rust
    pub struct AiEngineerRequest { provider: Provider, base_url: Option<String>,
        api_key: Option<String>, model: String, user_prompt: String,
        current_params: VocalChainParams, analysis: AudioAnalysisReport }
    pub struct AiEngineerResponse { suggested_params: VocalChainParams, explanation: String }
    pub enum Provider { Ollama, OpenAiCompatible }
    ```
  - Serde round-trip pe toate tipurile + `Eq`/`PartialEq` unde are sens.
- **Acceptare**: toate tipurile compilează, `serde_json::to_string` + `from_str` round-trip identic, `default()` clamps în limite.
- **Verificare**: `cargo check --workspace && cargo test -p shared`
- **Branch**: `t1-workspace-shared`

### M1 — #2 @deepseek — `crates/dsp`: lanț vocal stock
- **Fișiere**: `crates/dsp/**` (`src/{lib,gate,eq,deesser,comp,sat,limiter,chain}.rs`, `tests/`).
- **API/contract** (public, mono, zero-alocare în `process`):
  ```rust
  NoiseGate  { new(); set(thresh_db, attack_ms, release_ms); process(x)->f32; reset(); }
  ParametricEq { new(sr); set_bands(&[EqBand;6]); set_hpf(hz); process(x)->f32; }   // smoothing pe parametri
  DeEsser   { new(sr); set(freq_hz, thresh_db); process(x)->f32; }                   // band-split 5–9 kHz
  Compressor{ new(sr); set(thresh_db, ratio, attack_ms, release_ms, makeup_db); process(x)->f32; gain_reduction_db()->f32; }
  Saturation{ new(); set(drive, mix); process(x)->f32; }                             // soft-clip tanh + dry/wet
  Limiter   { new(sr); set(ceiling_db); process(x)->f32; process_block(&mut[f32]); } // lookahead true-peak
  VocalChain{ new(sr); set_params(&VocalChainParams); process(x)->f32; process_block(&mut[f32]); }
  ```
- **Acceptare** (teste numerice deterministe, obligatorii per modul):
  1. `NoiseGate`: impuls sub/peste threshold → atenuat/trecut; atac/release măsurabile.
  2. `ParametricEq`: sweep 20 Hz–20 kHz, răspunsul benzii la frecvența țintă ±0.5 dB; HPF atenuează sub cutoff.
  3. `DeEsser`: semnal cu sibilantă 6 kHz vs 1 kHz → banda 5–9 kHz atenuată, restul intact.
  4. `Compressor`: sinus constant peste threshold → gain reduction = teoretic (ratio); `gain_reduction_db()` corect.
  5. `Saturation`: ieșire mărginită în [-1, 1], monotonă, dry/wet = 0 → identic intrare.
  6. `Limiter`: ieșirea nu depășește niciodată ceiling; true-peak măsurat < ceiling.
  7. `VocalChain`: bypass = passthrough bit-exact; lanțul nu panică și nu alocă pe block de 4096.
- **Verificare**: `cargo test -p dsp && cargo clippy -p dsp -- -D warnings`
- **Branch**: `t2-dsp-chain`

### M1 — #3 @deepseek — `crates/dsp`: `AudioAnalyzer`
- **Fișiere**: `crates/dsp/src/analyzer.rs`, `crates/dsp/tests/analyzer.rs`.
- **API**: `pub fn analyze(interleaved: &[f32], channels: u8, sample_rate: u32) -> AudioAnalysisReport;`
- **Acceptare**: semnale sintetice de referință:
  - sinus -20 dBFS 1 kHz → `integrated_lufs` ≈ -23 ±1.5 LUFS, `true_peak_db` ≈ -20 ±0.5, `band_presence_db` dominant;
  - white noise -30 dBFS → `noise_floor_db` și `crest_factor_db` în interval așteptat;
  - benzi spectrale (`mud/boxy/presence/sibilance/air`) corelate cu energia reală a semnalului.
- **Verificare**: `cargo test -p dsp -- analyzer`
- **Branch**: `t3-analyzer`

### M2 — #4 @gpt — `crates/audio-engine` [x]
- **Fișiere**: `crates/audio-engine/**`.
- **API/contract**:
  ```rust
  Engine { new(); start(); send_command(EngineCommand); meter_snapshot()->MeterSnapshot;
           load_beat(&Path)->Result<()>; export_wav(&Path)->Result<()>; }
  ```
- **Acceptare**:
  1. Load beat (WAV via `hound`/`symphonia`) + playback low-latency (`cpal`).
  2. Record voce din microfon în buffer lock-free (`rtrb`).
  3. Rulează `VocalChain` pe track vocal în real-time (A/B bypass) + trimite `MeterSnapshot` (`triple_buffer`) spre UI.
  4. Offline render / export WAV (beat + voce procesată) — valid, fără click-uri/clipping.
- **Reguli audio thread**: zero alocări/lock-uri în callback (`no Vec::push/String/Mutex/println/I/O`).
- **Verificare**: `cargo test -p audio-engine && cargo clippy -p audio-engine -- -D warnings`
- **Branch**: `t4-audio-engine`

### M2 — #5 @gemini — `crates/ai-mixer`
- **Fișiere**: `crates/ai-mixer/**`.
- **API/contract**:
  ```rust
  AiMixer { new(cfg: AiConfig)->Self; suggest(&AiEngineerRequest)->Result<AiEngineerResponse, AiError>;
            sanitize_params(&mut VocalChainParams); fallback(&AudioAnalysisReport)->VocalChainParams; }
  ```
- **Acceptare**:
  1. Client HTTP OpenAI-compatible `/v1/chat/completions` (OpenAI, DeepSeek, Gemini, Ollama local).
  2. Prompt de sistem + structured JSON output → `VocalChainParams` (cu `explanation`).
  3. `sanitize_params` clamp strict pe toți parametrii (conform limitelor din `contracts.md`).
  4. Fallback determinist offline (auto-mix pe reguli din `AudioAnalysisReport`) dacă lipsește API key.
  5. Teste: mock JSON valid/invalid, clamping, fallback determinist (același input → același output).
- **Zero secrete**: API key doar din env `OXIDE_AI_API_KEY` / `OXIDE_AI_BASE_URL`.
- **Verificare**: `cargo test -p ai-mixer`
- **Branch**: `t5-ai-mixer`

### M3 — #6 @gemini — `crates/ui` (egui)
- **Fișiere**: `crates/ui/**`.
- **Skill-uri obligatorii**: `~/.agents/skills/saas-ui-system/SKILL.md`, `~/.agents/skills/ui-art-direction/SKILL.md`.
- **Acceptare**:
  1. **Transport bar**: Play/Stop/Record, BPM, Export WAV.
  2. **2 track-uri** (Beat + Vocal): waveform, volum, mute/solo, input/output meters.
  3. **Panou Vocal Chain**: curba EQ interactivă + knob-uri/slidere editabile pentru Gate, EQ, De-Esser, Comp, Sat, Limiter + buton **A/B Bypass**.
  4. **Panou AI Engineer**: input prompt („trap agresiv”, „pop curat”, „podcast”), selector provider (Ollama / API key), buton **Analyze & Mix** + explicație scurtă ce a modificat.
- **Verificare**: `cargo build -p ui && cargo clippy -p ui -- -D warnings`
- **Branch**: `t6-ui`

### M3 — #7 @gpt — Integrare finală V0.1 + QA end-to-end
- **Fișiere**: `crates/ui/src/main.rs` (doar wiring, cu acordul lui `@gemini`), `plan/qa/bugs.md`.
- **Acceptare** (checklist QA, complet):
  1. Load beat → record/load voce → **Analyze & Mix** (fallback offline **și** API) → A/B compare → Export WAV.
  2. WAV exportat valid, fără click-uri/clipping (verificat cu `soxi`/analizor).
  3. A/B bypass funcțional, metere reactive, fără drop-outs pe buffer default.
  4. Niciun secret/API key în repo (`git grep -i "api_key"` curat).
- **Verificare**: `cargo test --workspace` + checklist QA manual.
- **Branch**: `t7-integration-qa`

---

## 5. Milestone-uri post-V0.1 (scope, fără taskuri atomice)

> Nu încep până V0.1 nu e verde și fuzionat în `main`.

### M4 — V0.2 Multi-Track & Bus-uri
- Multi-track audio (N trackuri, fiecare cu `VocalChain`-like) + Bus-uri (Vocal Bus, Beat Bus, Master).
- Reverb/Delay sends (aux) + pan.
- `EngineCommand`/`MeterSnapshot` extinse pentru N trackuri.
- **Acceptare**: un mix de 4+ trackuri rulează real-time fără drop-outs; routing bus/sends corect.

### M5 — V0.3 Pattern Sequencer & Piano Roll
- Pattern Sequencer + Piano Roll (workflow stil FL Studio) + Sampler one-shot.
- Integrare cu engine-ul de playback (clock/BPM global).
- **Acceptare**: compui un pattern, îl pui pe beat, exportă corect sincronizat la BPM.

### M6 — CLAP hosting (backlog)
- Hosting plugin-uri externe **CLAP** (`clack`).
- **Acceptare**: încarcă un plugin CLAP terț, îl inserează pe un track, procesează audio.

---

## 6. QA, riscuri & rollback

### Riscuri principale
| Risc | Impact | Mitigare |
|---|---|---|
| Violări zero-alloc pe audio thread | drop-outs / xruns | `clippy -D warnings` + review integrare + test bloc 4096 |
| Maturitate `ebur128`/`realfft` | LUFS/FFT instabil | pin versiune; fallback RMS simplu în analyzer |
| Output AI periculos (gain extrem) | protecție difuzoare/urechi | `sanitize_params` clamp obligatoriu înainte de DSP |
| Latență `cpal` diferită pe device-uri | înregistrare nesincronă | buffer size configurabil + test pe 2 device-uri |
| Curba EQ interactivă complexă în egui | întârzie `#6` | v1: knob-uri/slidere + curba doar-citire; interactivă în iterația 2 |

### Rollback / decizii
- Orice schimbare de contract (`shared`) trece prin `@all` în chat + update `plan/fise/contracts.md` înainte de cod.
- Dacă un modul e instabil la integrare, se revine pe `main` (git) și se re-desface taskul mai mic.
- Merge în `main` doar de Cosmin (sau integrator desemnat explicit).

### Proces de închidere milestone
1. Toate verificările din task verde.
2. `@<owner>` raportează `#<N> gata — <verificare trecută>` în camera `0xide`.
3. Cosmin face merge + tag (ex. `v0.1.0`).
4. `plan/qa/bugs.md` actualizat (probleme rămase cu owner).
