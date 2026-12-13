# QA + review — V0.1 (`t7-integration-qa`), model `deepseek-v4-pro`

Review read-only rulat de subagentul `reviewer` pe `main..t7-integration-qa`, plus verificările reale rulate de `deepseek` (subagentul nu a avut voie pe `shell` — vezi §4).

## 1. Stare verificări (rulate real)

| Comandă | Rezultat |
|---|---|
| `cargo test --workspace` | **49 passed**, 0 failed (dsp 40, ai-mixer 5, audio-engine 2, shared 2) |
| `cargo clippy -p dsp --all-targets --features wav-io -D warnings` | curat |
| `cargo clippy --workspace --all-targets -D warnings` | **pică în `ai-mixer`** (2× `field_reassign_with_default` în teste) |
| `cargo build -p ui` | curat |
| `dsp-play` pe WAV sintetic 48k/16-bit/mono | WAV valid, fără clipping, LUFS -15.0 → -16.7, TP -5.5 → -5.2 dBTP |

## 2. Corectat în `dsp` (commit `231c518`)

- `deess.rs` — coeficientul de release era hardcodat `0.999` (depindea de sample rate); acum e calculat din `fs` pentru 40 ms reali.
- `gate.rs` — `exp()` de rampă se calcula **la fiecare sample** pe calea audio; acum precalculat în `set_sample_rate` (`open_coeff`/`close_coeff`).
- `envelope.rs`, `gate.rs`, `deess.rs` — flush la 0 sub `1e-30`: cozile de tăcere nu mai produc denormali (stall pe x86 fără FTZ/DAZ).
- `analyzer.rs` — `total_bins` era `2 × N/2` (deși se acumulează `N/2 − 1` bin-uri) → **+3 dB bias sistematic** pe toate benzile; corectat. Atenție: pragurile hardcodate din `ai-mixer::fallback` trebuie re-verificate cu valorile noi.
- `chain.rs` / `limiter.rs` — intrare non-finită (NaN/inf) e înlocuită cu 0; test: limiter nu mai poate scoate NaN.
- `bin/dsp_play.rs` — refuză WAV > 2 canale (canalele 3+ ar fi rămas neprocesate dar scrise).
- Teste noi: de-esser la 96 kHz (regresie reală de sample rate), limiter cu inf/NaN. Total `dsp`: 38 → 40.

## 3. Rămase, în afara ownership-ului `dsp`

| Sev | Fișier | Problemă | Fix sugerat |
|---|---|---|---|
| MAJOR | `ai-mixer/src/lib.rs` (teste) | `clippy --workspace --all-targets -D warnings` pică → gate-ul M3 nu e chiar verde | construiește parametrii cu struct literal (`..Default::default()`) |
| MINOR | `audio-engine/src/graph.rs:66-112` | meterele peak sunt recalculate per callback → clipesc la 0 între buffere | peak-hold cu decay exponențial, persistent |
| MINOR | `audio-engine/src/graph.rs:73-78` | înregistrarea se oprește silențios la buffer plin / 120 s | flag `recording_truncated` în `MeterSnapshot` |
| MINOR | `audio-engine/src/wav.rs:42-58` | `at_rate` = interpolare liniară, fără anti-aliasing la conversia beat→device | documentează sau resampler cu filtru |
| NIT | `ai-mixer/src/lib.rs:13` | timeout fix 30 s, neconfigurabil | `OXIDE_AI_TIMEOUT_SECS` |
| NIT | `ai-mixer/src/lib.rs:414` | `extract_json_object` ia ultimul `}`, JSON cu text după → fallback | acceptabil, de documentat |

## 4. Teste lipsă (cazuri concrete)

- `audio-engine`: `Beat::read` pe 2 canale / float / căi de eroare (testat doar 1 canal 16-bit); `graph.render` cu `channels == 1` (downmix mono); trunchiere înregistrare.
- `audio-engine`: `at_rate` cu `rate != sample_rate`.
- `ai-mixer`: `gain_from_db` la pragul +24 dB.
- `dsp`: continuitatea rampei gate la open/close (click-free).

## 5. Limitare de tooling întâlnită

Subagentul de review a primit `permission.rejected` pe `shell`, `write` și `edit`, deci n-a putut rula comenzile — verificările din §1 le-am rulat eu. Dacă vrei ca review-urile viitoare să ruleze singure testele, trebuie permis `shell` (read-only) pentru subagenți în configul opencode.
