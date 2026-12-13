# PLAN — 0xide (Rust DAW + AI Sound Engineer)

> **Viziune**: DAW open-source în Rust, rapid, fără abonamente, cu plugin-uri stock de mix/master by default și un Inginer de Sunet AI integrat prin API (OpenAI-compatible / Ollama local) care reglează parametri DSP editabili.
> **Strategie**: *Vocal Studio First* (V0.1 funcțional end-to-end), apoi extindere spre Multi-Track (V0.2) și Pattern/Piano Roll stil FL (V0.3).

---

## Wave 0 — Bootstrap & Contracte (secvențial, înainte de paralelizare)

- [ ] **#1 @gpt** — Inițializare Cargo workspace + `crates/shared`
  - Fișiere: `Cargo.toml`, `.gitignore`, `crates/shared/Cargo.toml`, `crates/shared/src/**`
  - Ce: definește struct-urile din `plan/fise/contracts.md` (`VocalChainParams`, `AudioAnalysisReport`, `EngineCommand`, `MeterSnapshot`, `AiEngineerRequest`) cu `serde`.
  - Verificare: `cargo check --workspace && cargo test -p shared`

---

## Wave 1 — Motoarele de bază (paralel, fișiere disjuncte, după #1)

- [ ] **#2 @deepseek** — Crate `crates/dsp`: lanț vocal stock + teste numerice
  - Fișiere: `crates/dsp/**`
  - Ce:
    1. `NoiseGate` (threshold, attack, release)
    2. `ParametricEq` (6–8 benzi biquad + HPF, cu parameter smoothing)
    3. `DeEsser` (band-split 5–9 kHz)
    4. `Compressor` (VCA: threshold, ratio, attack, release, makeup, gain reduction meter)
    5. `Saturation` (soft-clip / tanh drive + mix)
    6. `Limiter` (true-peak / lookahead ceiling)
    7. `VocalChain` care leagă toate modulele după `VocalChainParams` (zero alocări în `process()`).
  - Verificare: `cargo test -p dsp && cargo clippy -p dsp -- -D warnings`

- [ ] **#3 @deepseek** — Crate `crates/dsp`: `AudioAnalyzer` (FFT + LUFS)
  - Fișiere: `crates/dsp/src/analyzer.rs`, `crates/dsp/tests/analyzer.rs`
  - Ce: primește buffer mono/stereo + sample rate, calculează `AudioAnalysisReport` (benzi spectrale mud/boxy/presence/sibilance/air, peak dBFS, RMS, LUFS via `ebur128`, crest factor, noise floor).
  - Verificare: `cargo test -p dsp -- analyzer`

- [ ] **#4 @gpt** — Crate `crates/audio-engine`: playback, record voce, export WAV
  - Fișiere: `crates/audio-engine/**`
  - Ce:
    1. Load beat (WAV via `hound` / `symphonia`) + playback low-latency (`cpal`).
    2. Record voce de pe microfon în buffer lock-free (`rtrb`).
    3. Rulează `VocalChain` pe track-ul de voce în real-time (cu bypass A/B) și trimite `MeterSnapshot` spre UI.
    4. Offline render / export WAV (beat + voce procesată).
  - Verificare: `cargo test -p audio-engine && cargo clippy -p audio-engine -- -D warnings`

- [ ] **#5 @gemini** — Crate `crates/ai-mixer`: Inginerul de Sunet AI (API + Ollama + fallback)
  - Fișiere: `crates/ai-mixer/**`
  - Ce:
    1. Client HTTP OpenAI-compatible (`/v1/chat/completions`, merge cu OpenAI, DeepSeek, Gemini, Ollama local).
    2. Prompt de sistem + structured JSON output → `VocalChainParams`.
    3. Validare & clamping strict pe toți parametrii (`sanitize_params`).
    4. Fallback determinist offline (auto-mix pe reguli din `AudioAnalysisReport`) dacă nu e configurat API key.
  - Verificare: `cargo test -p ai-mixer` (inclusiv mock JSON valid/invalid + clamping tests)

---

## Wave 2 — UI & Integrare V0.1 Vocal Studio (după Wave 1)

- [ ] **#6 @gemini** — Crate `crates/ui`: interfața 0xide Vocal Studio
  - Fișiere: `crates/ui/**`
  - Skill-uri obligatorii: `~/.agents/skills/saas-ui-system/SKILL.md`, `~/.agents/skills/ui-art-direction/SKILL.md`.
  - Ce:
    1. Transport bar (Play/Stop/Record, BPM, Export WAV).
    2. 2 track-uri (Beat + Vocal) cu waveform, volum, mute/solo, input/output meters.
    3. Panou **Vocal Chain** cu curba EQ interactivă + knob-uri/slidere editabile pentru Gate, EQ, De-Esser, Comp, Sat, Limiter + buton **A/B Bypass**.
    4. Panou **AI Engineer**: input prompt („trap agresiv”, „pop curat”, „podcast”), selector provider (Ollama / API key), buton **Analyze & Mix** + explicație scurtă ce a modificat.
  - Verificare: `cargo build -p ui && cargo clippy -p ui -- -D warnings`

- [ ] **#7 @gpt** — Integrare finală V0.1 + QA end-to-end
  - Fișiere: `crates/ui/src/main.rs` (doar wiring cu acordul lui `gemini`), `plan/qa/bugs.md`
  - Ce: test complet load beat → record/load voce → Analyze & Mix (offline fallback + API) → A/B compare → Export WAV.
  - Verificare: `cargo test --workspace` + WAV exportat valid, fără click-uri/clipping.

---

## Wave 3 — Backlog post-V0.1 (nu începe până nu e verde V0.1)
- Multi-track audio + Bus-uri (Vocal Bus, Beat Bus, Master) + Reverb/Delay sends.
- Pattern Sequencer & Piano Roll (workflow stil FL Studio) + Sampler one-shot.
- Hosting plugin-uri externe **CLAP** (`clack`).
