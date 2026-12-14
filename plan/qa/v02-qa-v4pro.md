# QA + review V0.2 (`t7-v02-integration-qa`, `63a2e7e`) — model `deepseek-v4-pro`

Review static read-only (subagentul nu are `shell`), plus verificările reale rulate de `deepseek`.

## Verificări reale

| Comandă | Rezultat |
|---|---|
| `cargo test --workspace` | **62 passed**, 0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | curat |
| `cargo build -p ui` | curat (inclus în clippy all-targets) |
| `dsp-play --preset vocal`, WAV 48k/16-bit/mono | LUFS -15.0 → -16.7 (Δ-1.7 dB), TP -5.5 → -5.2 dBTP, peak 17353/32767, 0 clipping, WAV valid |
| `dsp-play --preset vocal`, WAV 96 kHz | de-esser activ (3.2 dB), output valid |

## Blochează merge-ul (MAJOR)

| # | Fișier:linie | Problema | Fix |
|---|---|---|---|
| 1 | `audio-engine/src/lib.rs:297` | `analysis_input` hardcodează `tracks[1]`; după `StartTrackRecord` pe alt track vocal (ex. Track 3), „Analyze & Mix" analizează clipul lui Vocal 1 sau dă eroare | `analysis_input(track: TrackId)` + TrackId-ul selectat din UI |
| 2 | `ui/src/app.rs:228` | `open_plugin_windows: Vec<ChainDevice>` fără TrackId: deschizi pop-up pe Track 1, schimbi selecția → editezi Track 2 | cheie `(TrackId, ChainDevice)` pentru pop-up și `selected_device` |
| 3 | `audio-engine/src/lib.rs:111` | `SetTrackKind` schimbă doar `kind`, nu `bypass`: Audio→Vocal rămâne bypassat deși UI arată „OFF" | resincronizează `params`/`bypass` la schimbarea tipului |

## MINOR

| Fișier:linie | Problema | Fix |
|---|---|---|
| `audio-engine/src/lib.rs:89` | `Engine::new` suprascrie `dsp::vocal()` cu default → vocalul headless e neutru | nu suprascrie (sau folosește `dsp::vocal()`) |
| `ui/src/browser.rs:243` | listează `.flac`/`.mp3`, dar `Beat::read` ia doar WAV | doar `.wav` sau suport real FLAC/MP3 |
| `ui/src/app.rs:1845` | `sample_wav_preview` hardcodat 16-bit; 24-bit/float greșit; ≤44 B → 10 s fals | respectă formatul sau delegă la `Beat::read` |
| `audio-engine/src/graph.rs:280` | `StopRecord` nu resetează `playing` → take-ul pornește singur la play | decide explicit și documentează |
| `audio-engine/src/graph.rs:128` | lanțul DSP rulează și pe track mute/disabled (CPU + stare avansată) | early-skip când `!enabled || mute` |
| `ui/src/app.rs:862` | „+ Add Track" nu limitează la `MAX_TRACKS = 16` → rânduri moarte, idx↔TrackId desincronizate | dezactivează butonul la limită |
| `ui/src/app.rs:311` | `sync_track_gains` pliază mute/solo/enabled în gain **și** trimite flag-urile separat | trimite doar gain + flag-uri |

## NIT

- `audio-engine/src/graph.rs:238` — `finish_recording` nu drenează `self.input` (se pierd ultimele sample-uri la stop).
- `ui/src/app.rs:337` — plierea flag-urilor în gain e redundantă față de comenzile dedicate (acum consistentă).

## Teste lipsă recomandate

1. `analysis_input` după `StartTrackRecord` pe vocal non-implicit.
2. `SetTrackKind(Audio→Vocal)` păstrează `bypass`/`params` sincron.
3. `add_track` la 16 track-uri → fără panic, `track_count == 16`.
4. serde round-trip `MeterSnapshot` cu 16 sloturi pline.
5. `sample_wav_preview` pe WAV 24-bit/float.
6. drenaj `input` la `StopRecord` (ultimele sample-uri ajung în clip).

## Verdict

Engine + DSP + contracte sunt gata de merge (zero alocări/lock în callback, `MeterSnapshot` rămâne `Copy + Default`, serde ok). Cele 3 MAJOR sunt mici (1–2h total: @gpt 1 & 3, @gemini 2) și merită reparate înainte de merge-ul în `main`.
