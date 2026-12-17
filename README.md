# 0xide

**Open-source DAW written in Rust with a built-in full-project AI Chat — fast, native, liquid glass.**

<p align="center">
  <img src="docs/screenshots/workspace-dark.png" alt="0xide workspace: Playlist, unified Chain FX + Mixer, and audio-reactive ASCII Saturn" width="100%" />
</p>

0xide is a desktop music production app built on **Rust + Tauri v2 + React/TypeScript**.
It combines a non-destructive multitrack timeline, a stock vocal/effects chain with a
real FFT analyzer, an integrated FL Studio-style chain + mixer workspace, and an AI
chat that reads the full project, edits every parameter and keeps a persistent
conversation with clamping and single-undo action batches.

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white" />
  <img alt="Tauri v2" src="https://img.shields.io/badge/Tauri-v2-24c8db?logo=tauri&logoColor=white" />
  <img alt="React 19" src="https://img.shields.io/badge/React-19-61dafb?logo=react&logoColor=white" />
  <img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-5.8-3178c6?logo=typescript&logoColor=white" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" />
</p>

---

## Screenshots

| Dark / Purple (default) | Floating EQ plugin window |
|---|---|
| ![Workspace dark](docs/screenshots/workspace-dark.png) | ![EQ floating window](docs/screenshots/plugin-window-eq.png) |

**Orange theme**

![Orange theme](docs/screenshots/theme-orange.png)

---

## Features

### Timeline & editing
- Up to **16 tracks**, WAV/MP3 import, browser with search, preview and drag-to-playlist.
- Non-destructive **split, trim, move, cut / delete range**, undo/redo and WAV export.
- **Undo coalescing**: a full slider / EQ drag is recorded as a single undo step while
  audio still updates live; keyboard nudges and double-click resets are single steps too.
- **Unlimited-length recording**: a lock-free ring buffer feeds a background writer
  thread that streams the take to disk (no 120 s buffer cap). If the disk cannot keep
  up, the take stops and the UI shows a recording error instead of failing silently.
- **Range selection** on any track (drag with Select mode or `Shift` + drag) with
  **grid snapping** for `1/16`, `1/8`, `Beat` and `Bar`.
- Play the active selection as a **looping region** (`Space` or the ▶ button in the
  selection pill) — ideal for auditioning a hook or a drum fill.
- `.0x` project save/open, autosave and crash recovery written off the audio thread.

### Chain FX + Mixer (FL Studio-style workspace)
- The bottom workspace keeps the **chain** and the **mixer** side by side, so you can
  edit a plugin, tweak a channel and watch the meters without switching tabs.
- Every track has the stock chain: **HPF → Gate → 6-band Parametric EQ → De-Esser →
  Compressor → Saturation → True-Peak Limiter**.
- **Drag & drop** plugins to reorder the chain, `↑/↓` arrows as fallback, power
  toggles per plugin, and a `▾` menu with **Reset / Delete / Replace**.
- **+ Add Plugin** restores or enables any stock plugin.
- **Floating plugin windows** open in-app (non-modal, draggable, always above the
  workspace) so multiple plugins stay on screen while you keep working — the main
  window is never blocked. Each window has Enabled / Reset / Close.
- Presets **Neutral / Vocal / Podcast** and global **A/B Bypass**.
- Per-track **red mic arm button**: arms one track as the microphone recording target;
  global `Rec` / `R` records on the armed track.
- Mixer strips with **M / S**, gain (dB), **Reverb / Delay** sends and live VU meters;
  the selected track is highlighted in the Playlist and Mixer.

### EQ, spectrum & loudness analysis
- **Live master FFT** (64 log-spaced bins, 20 Hz–20 kHz) drawn behind the EQ graph.
- **Real DSP EQ response curve** computed from the same peaking biquads used by the
  audio engine (`dsp::eq_response_db`), 161 log-spaced points, refreshed when the
  device sample rate changes.
- Drag EQ nodes for **frequency / gain**, wheel for **Q**, double-click to reset gain,
  click a node to **select that band** and edit its controls below the chart.
- Offline **EBU R128** analyzer: integrated LUFS, true peak, RMS, crest factor, noise
  floor and six band-energy readings used by the AI engineer.
- 64-band log-spaced FFT spectrum analyzer (`dsp::SpectrumAnalyzer`), allocation-free
  hot paths (`alloc_probe` tests), reverb/delay aux buses and the stock chain presets.

### AI Chat (full-project assistant)
- Works with **Ollama** or any **OpenAI-compatible** endpoint; provider, model,
  base URL and a masked API key persist locally. The chat panel is open by default and
  remembers whether you closed it.
- **Persistent conversation**: each message and its applied/rejected actions are kept
  in `localStorage` across restarts; the thread is also sent back as context.
- The assistant receives the full project state (tempo, tracks, clips, gain, sends,
  chain/EQ values, FX order, device switches) plus cached EBU R128 / band analysis and
  returns structured actions. Actions apply immediately as a **single undo step**
  (`Ctrl+Z` reverts the whole turn), and the reply lists every change.
- **Every editable project value** is exposed: tempo; add/remove/rename/kind/enable/
  mute/solo tracks; gain; Reverb/Delay sends; all chain and EQ parameters (patch or
  per-band); FX order; device switches; load/clear/split/move/trim/delete clips.
- The Rust backend validates and clamps every action; unknown tracks/clips, invalid
  orders, non-finite numbers and malformed ranges are rejected and shown in the chat
  instead of touching the engine.

### Liquid Glass UI
- Translucent glass panels with gradient sheen, `backdrop-filter`, specular rims and
  soft shadows; solid black Playlist canvas so the edit grid stays crisp.
- **Five dark themes** persisted in `localStorage`: **Purple (default), Orange,
  Dark Red, Emerald, Ocean** — accents, glass tints, glows, selection and controls all
  follow the theme.
- Collapsible **Browser** sidebar (`Ctrl+B` or the Browser button), command palette
  (`Ctrl+K`), keyboard shortcuts sheet (`?`), and a full English interface.
- **Audio-reactive ASCII Saturn** visualizer: rotates while music plays and its thick
  rings expand outward with bass energy. It starts hidden and remembers your choice in
  `localStorage`; open it from the orbit button on the right rail or from the command
  palette (`Ctrl+K`) and close it with `×`.

---

## Architecture

```text
0xide/
├── crates/
│   ├── shared/        # contracts: EngineCommand, MeterSnapshot, VocalChainParams, reports
│   ├── dsp/           # vocal chain, biquads, analyzer (EBU R128), FFT spectrum, EQ response
│   ├── audio-engine/  # lock-free playback/record/render graph, clips, undo/redo, .0x project
│   ├── ai-mixer/      # Ollama / OpenAI-compatible client, clamping, offline fallback
│   └── ui-tauri/      # Tauri v2 shell + React/TypeScript web UI (active app)
└── plan/              # roadmap, contracts, QA notes and migration history
```

- **Audio thread rules**: no heap allocations, no locks, no I/O in the render path;
  parameter changes go through clamped control-path setters, and telemetry is published
  through lock-free buffers.
- **Contract-first**: `shared` is the single source of truth for IPC and engine types;
  the TypeScript layer mirrors `serde` shapes.
- **Tauri v2 IPC**: typed commands for the engine bridge (`send_command`, `project_snapshot`,
  `track_clips`, `eq_response`, `analyze_track`, `ai_mix`, …) plus acknowledged telemetry
  channels for meters/FFT at 30 Hz.
- **Web UI**: React 19 + TypeScript + Vite + Tailwind v4; canvas/SVG visualizers; no
  runtime UI framework dependencies.

---

## Getting started

### Prerequisites
- **Rust** (stable, 2021 edition) and `cargo`
- **Node.js 20+** and `npm`
- **Tauri v2 Linux dependencies**: WebKitGTK 4.1, GTK 3, libsoup 3, ALSA and OpenSSL
  development packages. On Fedora:

```bash
sudo dnf install webkit2gtk4.1-devel gtk3-devel libsoup3-devel alsa-lib-devel \
  librsvg2-devel openssl-devel pkgconf-pkg-config gcc clang
```

### Build & run (release)

```bash
# 1. Build the web frontend
cd crates/ui-tauri/web
npm install
npm run build

# 2. Build and launch the native app
cd ../../..
cargo run --release -p ui-tauri --features custom-protocol
```

### Development

```bash
# terminal 1 — Vite dev server
cd crates/ui-tauri/web && npm run dev

# terminal 2 — Tauri dev build
cargo run -p ui-tauri
```

### Tests

```bash
cargo test --workspace

cd crates/ui-tauri/web
npm test          # Vitest: DSP UI engine, ASCII/Saturn, AI chat actions
npm run typecheck
npm run build
```

---

## Using 0xide

1. **Load audio**: pick a folder in the Browser or use **Import Audio…**, then
   double-click or drag a WAV/MP3 onto a track. Press `Space` to play.
2. **Edit**: drag clips to move them, hover for trim/split handles, or switch the
   Playlist to **Select** mode (`Shift` + drag works anytime) to select a range, then
   use the toolbar **Cut / Split / Delete** or `Delete`. Press `Space` to loop-audition
   the selection.
3. **Shape the sound**: in **Chain FX**, click a plugin in the left list to open its
   floating window. Reorder with drag & drop, use `▾` for Reset / Delete / Replace,
   or `+ Add Plugin` to bring one back. Try **Neutral / Vocal / Podcast** presets and
   **A/B Bypass** to compare.
4. **Mix**: the Mixer strips live next to the chain — adjust gain, sends, M/S and watch
   the VU meters. Arm a track with the red dot and press `Rec` or `R` to record a mic take.
5. **Chat with the AI**: the **AI Chat** panel is open by default — use its gear to set
   provider/model and API key, then describe what you want (e.g. “lower the beat 2 dB,
   boost 250 Hz a little and add 15% reverb to the vocal”). Changes are applied in one
   undo step and listed in the message; `Ctrl+Z` reverts the turn.
6. **Save / export**: `File → Save Project (.0x)`, reopen it later, and export a WAV mix.

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Space` | Play / Stop (loops active selection) |
| `R` | Start / Stop recording on the armed track |
| `M` / `S` | Mute / Solo selected track |
| `B` | Bypass FX chain on selected track |
| `Shift + Drag` | Select a time range on a track |
| `Delete` | Delete selection or clip on the selected track |
| `Ctrl + Z` / `Ctrl + Shift + Z` | Undo / Redo |
| `Ctrl + K` | Command palette |
| `Ctrl + B` | Show / hide Browser |
| `?` | Shortcut sheet |
| `Esc` | Stop playback / close dialog |

---

## Roadmap / open items

- Live LUFS / true-peak meters wired into the top Transport.
- Streaming AI responses.
- Warp markers, quantize to transients, time-stretch/pitch UI controls.
- MIDI input, pattern/piano-roll UI, sampler and 808 synth editors.
- CLAP/LV2 plugin hosting with plugin delay compensation.

---

## License

Copyright 2026 **cosmin-marian1**.

Licensed under either of **MIT** or **Apache-2.0**, at your option (`MIT OR Apache-2.0`).
See [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).
