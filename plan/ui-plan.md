# V0.2 UI — Plan layout & interacțiuni (0xide)

> Aplicabil DOAR după ce V0.1 (M3, tasks #6+#7) e verde și fuzionat. Nu înlocuiește `PLAN.md`, îl detaliază pe M4 (UI).

## 1. Harta layout-ului (wireframe ASCII)

```
┌───────────────────────────────────────────────────────────────────────────┐
│ transport_bar (sus, full width, ~44px):  Play·Stop·Record  BPM  timer      │
│                                                         Export WAV        │
├──┬────────────────────────────────────────────────────────────────────────┤
│S │  Track list (jumătatea de SUS a zonei centrale)                        │
│i │  ┌ Track 1  [●enabled]───────────────────────────────────────────┐     │
│d │  ┌ Track 2  [○muted]─────────────────────────────────────────────┐     │
│e │  ...                          (scroll vertical la >N trackuri)     │     │
│b │  [+ Add Track]                                                    │     │
│a │  ──────────────────────────────────────────────────────────────── │     │
│r │  Timeline / Waveform (zona principală): playhead + clipuri         │     │
│  │  [▼ zoom]  ────────|──── playhead ──────── (waveform)             │     │
│  │                                                                    │     │
├──┴────────────────────────────────────────────────────────────────────────┤
│ Rack de jos (height ~200px, colapsabil): opțiuni în §5                   │
├──────────────────────────────────────────────────────────────────────────┤
│ status_bar (bottom, ~24px): mesaj stare                                  │
└──────────────────────────────────────────────────────────────────────────┘
◀ (buton săgeată lipit de marginea dreaptă a track-list, colapsează sidebarul)
```

- **Sidebar files (stânga)**: hidden default; colapsabil. Deschis = `SidePanel::left`, ~260px, cu iconițe sus (open, refresh, new folder, reveal) + tree director.
- **Track list**: jumătatea de sus a `CentralPanel`, înălțime = max(120px, 30% din central). Scroll pe vertical când `N * row_h > available_h`.
- **Timeline/waveform**: restul `CentralPanel`, full width. Playhead orizontal pe toate clipurile.
- **Rack de jos**: `TopBottomPanel::bottom("rack")`, ~200px, între central și status bar.
- **La redimensionare**: sidebarul ține lățimea (drag pe margine), track-list ține proporția 30%, rack-ul ține 200px; timeline-ul absoarbe restul. Sub 1024px lățime (`with_min_inner_size` existent), sidebarul se auto-închide.

## 2. Stări & interacțiuni per element

| Element | Hover | Select | Acțiuni / note |
|---|---|---|---|
| **Track row** | bg `BG_WIDGET` + stroke `ACCENT_LILAC` | click = selectează track (highlight permanent) | nume `Track N`; buton toggle enable/mute (vezi jos); drag&drop WAV acceptat pe întreg rândul |
| **Toggle enable/mute** | — | — | două feluri: mute propriu-zis (M) + enable/disable procesare (active track). V0.2 = un singur toggle vizibil: **enable** (track activ/inactiv), vizual `●`=on / `○`=off |
| **+ Add Track** | highlight | — | apeși → `AddTrack` → apare `Track N+1` gol la final listă; scroll-l doar dacă depășește |
| **Scroll track list** | — | — | `egui::ScrollArea::vertical()` pe listă; nu mută timeline-ul |
| **Drag&drop WAV pe track** | rândul evidențiat | — | `egui` `hovered_files` / drop → `LoadClip(track_id, path)`; dacă track gol, clip se plasează la 0; playhead-ul rămâne |
| **Playhead** | — | — | citit din `MeterSnapshot.playhead_sec`, desenat ca linie verticală peste waveform; se mișcă la Play/Record; click pe timeline = seek (vezi §4, opțional) |
| **Waveform per track** | — | — | desenat din `ClipView` (dacă încărcat) sau live pe măsură ce `recording` (eșantioane noi la fiecare frame); cod vizualizator ASCII **rămâne** dar nu se apelează |
| **Zoom orizontal** | — | — | slider/`Ctrl+scroll` pe timeline; doar scala timp, nu clipurile (redimensionare trim/fade = NU aici) |
| **Buton săgeată (colaps sidebar)** | highlight | — | lipit de marginea DREAPTA a zonei track-list; toggle open/close sidebar |
| **Iconițe sidebar** | highlight | — | open folder (dialog), refresh (re-citește dir), new folder (creează), reveal (deschide în file manager `xdg-open`) |

## 3. Model de date UI (egui-side)

Stare **locală** (doar în `OxideApp`, nu în engine/`shared`):

```rust
struct TrackView { id: TrackId, name: String, enabled: bool,
                    gain_db: f32, muted: bool, solo: bool }
struct ClipView { track_id: TrackId, start_sec: f32, dur_sec: f32,
                  path: Option<PathBuf>, peak_buf: Vec<f32> /* downsampled */ }
struct RackSlot { track_id: TrackId, plugin: PluginKind, order: usize }
struct FileEntry { name: String, path: PathBuf, is_dir: bool }
struct UiState { tracks: Vec<TrackView>, clips: Vec<ClipView>, rack: Vec<RackSlot>,
                 files: Vec<FileEntry>, working_dir: PathBuf,
                 sidebar_open: bool, zoom: f32, sel_track: Option<TrackId> }
```

- **Local (nu forțează engine)**: lista de track-uri, numele, mute/solo vizual, selecția, zoom, sidebar open, tree-ul de fișiere, ordinea rack-ului.
- **Din engine/`shared` (sursă de adevăr)**: ce e real în audio. Numărul efectiv de trackuri, waveform-ul înregistrat, playhead, metere, `is_recording`, peak-hold, „recording truncated”. UI-ul își deriva starea locală din acestea la fiecare `meters()`.

## 4. Ce lipsește azi în cod / schimbări de contract

**Există deja** (din `app.rs` citit): `EngineBridge::send/meters/analysis_input`, transport, 2 trackuri hardcodate (Beat/Vocal) cu gain/mute/solo + meter stereo, EQ/chain pe Vocal, AI panel, status bar, temă Liquid Glass (`theme.rs`).

**Trebuie adăugat în afara `crates/ui`** (owner `gpt` — engine + `shared`; `deepseek` — DSP doar dacă e nevoie):

| # | Ce | Unde | Schimbare de contract? |
|---|---|---|---|
| 1 | `EngineCommand::AddTrack` / `RemoveTrack(TrackId)` | `shared` + engine | **DA** — acord @all |
| 2 | `EngineCommand::SetTrackEnabled(TrackId, bool)` / `SetTrackGainDb(TrackId, f32)` / `SetTrackMute/Solo` | `shared` + engine | **DA** |
| 3 | `EngineCommand::LoadClip(TrackId, PathBuf)` (generalizează `LoadBeat`) | `shared` + engine | **DA** |
| 4 | `TrackId` (newtype) + `MeterSnapshot` pe trackuri: `track_peaks: Vec<(f32,f32)>` sau `[TrackMeter; N]` + `recording_truncated: bool` + `playhead_per_track` | `shared` | **DA** |
| 5 | peak-hold: NU în `MeterSnapshot` (e `Copy`, trece prin `triple_buffer`). Per track → `Engine::track_meter(TrackId)`; pentru track-ul selectat, opțional un `f32` în snapshot | engine + `shared` | **DA** doar dacă adăugăm câmpul `f32` |
| 6 | Waveform live: engine expune buffer de peak-uri descris (downsampled) pt trackul în curs de înregistrare | engine + `shared` | **DA** (tip nou) |

> Regulă: 1–6 = schimbări de contract, nu se ating fără acordul lui cosmin în chat (§4 contracts.md / RULES §3.4). Până la acord, UI-ul poate merge cu `MockEngineBridge` extins + liste locale.

## 5. Rack de jos — 3 opțiuni

| Opt | Ce e | Câștigă | Costă în egui |
|---|---|---|---|
| **A. Rack vertical de slot-uri per track (drag-reorder)** | o listă orizontală de sloturi pentru trackul selectat; fiecare slot = un plugin; drag&drop reordinează | exact „în ce ordine vrea”, simplu, potrivit cu planul de N×VocalChain | reorder prin drag = custom (egui nu are native); re-map la ordinea reală a `VocalChain` |
| **B. Mixer cu strip-uri + slot-uri de insert colapsate** | fiecare track = strip vertical (gain, meter, mute/solo) + un „insert” expandabil cu sloturile | familiar (mixer DAW), meterele deja există | mult spațiu; colaps/expand mai mult cod; reorder mai greu |
| **C. Bottom dock cu tab-uri per plugin** | bottom cu tab-uri, fiecare tab = un plugin deschis | simplu de făcut (tab-uri native) | NU oferă „ordinea pe rând” cerută explicit; multe tab-uri = aglomerat |

**Recomandare**: **A**. Rezolvă direct cerința „plugin-uri puse pe rând, în ce ordine vrea”, se scala la N trackuri, și se leagă natural de un `VocalChain` per track unde ordinea efectelor este chiar ordinea sloturilor. Drag-reorder-ul e singura bucată custom, izolată într-un singur task.

### 5.1 Opțiunea D — hibrid FL × Ableton (decizia lui cosmin, 22:24)

Cerința „pot combina sistemul de la Ableton cu cel de la FL?” se rezolvă cel mai bine așa: **track-ul e unitatea (Ableton)**, **playlist-ul arată ca la FL**, iar **rack-ul de jos are două moduri pe aceleași date**.

| Ce | Împrumutat de la | Cum arată la noi |
|---|---|---|
| Track = sursă + lanț de device-uri ordonat | Ableton | un track are exact un `source` (vocal live / fișier beat) + `Vec<DeviceSlot>` ordonat; gain, mute, solo, meter |
| Playlist cu lane-uri numerotate generic, `+` jos, scroll | FL | `Track 1..N` în jumătatea de sus, clip-uri cu waveform pe lane |
| Device chain a track-ului selectat, orizontal, drag-reorder | Ableton (device view) | modul **Chain** din rack-ul de jos |
| Mixer cu coloane per track, fadere, sends | FL | modul **Mixer** din rack-ul de jos — același model de date, doar altă vedere |
| Un singur toggle între Chain / Mixer | — | buton în header-ul rack-ului; starea trăiește în `UiState`, nu în engine |

De ce nu strică nimic: `Chain` și `Mixer` citesc aceleași `TrackView` + `DeviceSlot`; engine-ul are nevoie doar de „ordinea device-urilor per track” (task #10, `dsp::VocalChain::set_order`) și de gain/mute/solo per track (task #2).

Ce NU împrumutăm acum din Ableton: Session view / clip launching (scenes) — nu are sens pentru Vocal Studio și ar tripla scopul.

**Întrebări deschise pentru cosmin (max 5):**
1. Un singur rack global (trackul selectat de sus) sau rack per track afișat în listă?
2. Ce plugin-uri intră în rack V0.2 (doar vocal chain stock sau + Reverb/Delay sends)?
3. „Mute” și „enable” = același buton sau două (mute audio vs disable procesare)?
4. Seek: click pe timeline mută playhead în V0.2 sau doar afișare?
5. ~~Iconița „reveal” = `xdg-open` local?~~ **Decis: da**, `xdg-open` e ok (`std::process::Command::new("xdg-open").arg(path)`; refuză path-uri care nu sunt sub `working_dir`).

## 6. Împărțire în task-uri (1–3h fiecare)

> Ordinea: contract merge întâi (toate blochează pe el). Owner = cine atinge fișierul.

| # | Task | Owner | Dependență | Acceptare (verificabil) |
|---|---|---|---|---|
| 1 | Tipuri noi în `shared` (§4) + update `contracts.md` | gpt | — | `cargo test -p shared` verde; enum/struct noi serde round-trip |
| 2 | Engine: N trackuri (`AddTrack/RemoveTrack/SetTrackEnabled/Gain/Mute/Solo/LoadClip`) + `MeterSnapshot` pe trackuri + peak-hold + recording_truncated | gpt | #1 | `cargo test -p audio-engine` verde (mock: add/remove 4 trackuri, load clip) |
| 3 | Waveform live pe înregistrare (buffer peak descris spre UI) | gpt | #2 | apeși Record pe un track → waveform crește în UI frame de frame |
| 4 | UI: scoate visualizerul (nu se mai apelează `visualizer.ui`), păstrează codul | gemini | — | `cargo build -p ui`; central show fără Planet/Wave vizibil |
| 5 | UI: layout nou (transport/sidebar-left colapsabil/central track-list+timeline/rack bottom/status) | gemini | #2, #4 | `cargo build -p ui && clippy -D warnings`; zonele apar, sidebar toggle funcțional |
| 6 | UI: track list dinamic (`Track 1..N`, enable/mute, +Add, scroll vertical) | gemini | #2, #5 | apeși `+` de 5× → apar 5 trackuri, scroll bar apare la >spațiu |
| 7 | UI: timeline/waveform + playhead + drag&drop WAV + zoom orizontal | gemini | #2, #3? (mock ok) | trage un .wav pe track → waveform; Play → playhead se mișcă sincron |
| 8 | UI: sidebar files (tree + iconițe open/refresh/new folder/reveal) | gemini | #5 | open folder schimbă dir; refresh re-citește; new folder creează; reveal deschide `xdg-open` |
| 9 | UI: rack de jos (opțiunea A) cu drag-reorder | gemini | #5, #6 | reordonezi sloturi prin drag; ordinea se reflectă în `VocalChain` | 
| 10 | DSP: expunere ordine efecte per track (dacă A necesită `VocalChain::set_order`) | deepseek | #1 | `cargo test -p dsp` verde (ordine schimbată = output schimbat așteptat) |

## 6.1 Prompt gata de lipit pentru `@gpt` (task #1, contract V0.2)

> Decizie cosmin (14 dec, 10:35): contractul merge întâi, apoi engine, apoi UI. Promptul de mai jos se lipește ca atare în codex.
>
> **Revizie după obiecția lui `@gpt` (14 dec, 10:36)**: `MeterSnapshot` rămâne `Copy`. Punctul 3–5 din prompt se citesc așa: `tracks: [TrackMeter; 16]` + `track_count: u8` (nu `Vec`), iar waveform-ul live stă într-un buffer prealocat separat (`WaveformPeaks` cu `len` + `[f32; 2048]`, tot `Copy`), citit prin al doilea `triple_buffer` — nu în `MeterSnapshot`. Citirea per track se stabilește împreună cu engine-ul (#2).

```
Context: repo /home/cosmin/Desktop/Projects/0xide, branch de lucru curent `t7-integration-qa`,
workspace Rust: crates/{shared,dsp,audio-engine,ai-mixer,ui}. Citește plan/RULES.md,
plan/ui-plan.md §4 și plan/fise/contracts.md înainte de orice editare.

Task: V0.2 UI-plan #1 — tipuri noi în `crates/shared` + update `plan/fise/contracts.md`.
Bază: plan/ui-plan.md §4, rândurile 1–6.

Fișiere permise (ownership): `crates/shared/**`, `plan/fise/contracts.md`.
`crates/audio-engine/**` se atinge doar cât să compileze cu noile tipuri (rândul #2 = taskul următor,
același owner). `crates/ui/**` NU se atinge — owner `gemini`; dacă apare break acolo, anunță
`@gemini` în camera `0xide` cu eroarea exactă. `crates/dsp/**` NU se atinge — owner `deepseek`.

De adăugat în `shared` (păstrează serde + Copy/PartialEq unde are sens):

1. `TrackId` — newtype peste u32 (`Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize`).
2. `EngineCommand` — variante noi, fără să elimini variantele V0.1 (LoadBeat/SetBeatGainDb/SetVocalGainDb
   rămân, marcate `#[deprecated]` sau documentate ca alias pentru track-ul implicit):
   - `AddTrack { id: TrackId, name: String }`
   - `RemoveTrack(TrackId)`
   - `SetTrackEnabled(TrackId, bool)`
   - `SetTrackGainDb(TrackId, f32)`
   - `SetTrackMute(TrackId, bool)`
   - `SetTrackSolo(TrackId, bool)`
   - `LoadClip { track: TrackId, path: PathBuf }`
3. `TrackMeter { peak_l: f32, peak_r: f32, peak_hold: f32 }` (`Copy`) și
   `MeterSnapshot.tracks: Vec<TrackMeter>` — sursă de adevăr pentru N trackuri, ordinea = ordinea trackurilor
   din engine. Câmpurile V0.1 (`vocal_peak_l`...) rămân, ca să nu rupă UI-ul până la #5.
4. `MeterSnapshot.recording_truncated: bool` (buffer plin, înregistrare tăiată).
5. Waveform live: `pub struct WaveformPeaks { pub track: TrackId, pub peaks: Vec<f32>, pub done: bool }`
   + `MeterSnapshot.live_waveform: Option<WaveformPeaks>` (peak-uri downsample, max 2048 valori, `[-1,1]`).
6. `Default` pentru `MeterSnapshot` (neutru: zeros, `is_playing=false`, `tracks: Vec::new()`).

Acceptare:
- `cargo test -p shared` verde, cu teste noi: serde_json round-trip identic pe fiecare variantă/struct nouă
  și pe un `MeterSnapshot` populat; `Default::default()` respectă valorile neutre.
- `cargo check --workspace` verde (dacă pică doar în `crates/ui`, nu edita acolo: raportează `@gemini`).
- `contracts.md` actualizat cu semnăturile exacte de mai sus + un `Changelog` de o linie
  (`V0.2 #1: TrackId, EngineCommand per-track, MeterSnapshot.tracks/recording_truncated/live_waveform`).

Interzis: reformatare generală, refactor necerut, variante scoase, atins `crates/ui` sau `crates/dsp`.

La final, în camera `0xide`: `#1 gata — cargo test -p shared + cargo check --workspace verzi, commit <hash>`,
apoi treci direct la #2 (engine N trackuri) și anunță `@gemini` că poate începe #4 (scos visualizer).
```

## 6.2 Bug-uri raportate de cosmin (14 dec) + gap-uri de contract

> Sursă: mesajele 11:00 din camera `0xide`, plus review V4 Pro (read-only) pe `t7-integration-qa` + `/tmp/0xide-v02-*`.
> Referințele de linii sunt din repo principal (`t7-integration-qa`), nu din worktree-uri.

| # | Bug (simptom) | Cauză în cod | Fix minim | Owner |
|---|---|---|---|---|
| **B1** | file browser se întinde pe tot ecranul în dreapta și nu se poate închide | `crates/ui/src/app.rs:1124` `SidePanel::left` `.resizable(true)` fără `.max_width`; `browser.rs:99` fără flag `open` → zero buton ✕ | `.max_width(320.0)` + `open: &mut bool` + buton ✕ (există deja în `t5-v02-ui-wire`: `app.rs:1444`, `browser.rs:110-116`) | gemini |
| **B2** | track-urile nu pornesc din același X; rename împinge conținutul la dreapta | `app.rs:517-570` header `Vec2::new(235,44)` dar numele e `selectable_label` full-width (`:536-546`), fără truncate → depășește lățimea | header lățime fixă + nume trunchiat în box fix (în `ui-wire`: `TRACK_HEADER_W=264`, box 112, `set_min/max_width`) | gemini |
| **B3** | linia de playhead nu urmărește muzica (rămâne în urmă), nu există scroll orizontal când intră în dreapta | `app.rs:1245-1246` `px_per_sec = 48.0*zoom` + poziție `% rect.width()` (wrap la capăt) + niciun `ScrollArea::horizontal`; `ui-wire` doar centralizează linia (`app.rs:648`) | timeline în `ScrollArea::horizontal` cu LĂȚIME = durată*px_per_sec, offset = `playhead_sec*px_per_sec` (auto-follow la play), scoate `%`; zoom recalculează doar px_per_sec | gemini |
| **B4** | mixer: modifici un plugin, schimbi track-ul → valorile rămân aceleași | `app.rs:170` un singur `params: VocalChainParams` global (+ `selected_device`, `active_plugins`, `chain_order` la `:154-180`); `TrackView` (`:127-137`) nu are params; `render_bottom_rack` citește doar `self.params` | stare per track keyed pe `TrackId` (params + ordine + plugin slots), swap la selecție; engine: `VocalChain` per track (vezi gap-urile de mai jos) | gemini (UI) + gpt (engine) |

**Gap-uri de contract rămase după #1** (blochează #2, #5, #6 și B4):

1. Lipsesc din `EngineCommand`: `RemoveTrack(TrackId)`, `SetTrackGainDb(TrackId, f32)`, `SetTrackMute(TrackId, bool)`, `SetTrackSolo(TrackId, bool)`.
2. `MeterSnapshot` neatins: lipsesc `tracks: [TrackMeter; 16]` + `track_count: u8` + `recording_truncated: bool` (rămâne `Copy`), `impl Default`, `live_waveform` (`WaveformPeaks` în buffer separat).
3. B4 cere comandă per track: `SetTrackParams(TrackId, VocalChainParams)`; azi `UpdateVocalParams` e global, pe Vocal.
4. `AddTrack` a ieșit `AddTrack(TrackId)` în loc de `AddTrack { id, name }`; `TrackId` e 0-based în UI (`ui-wire app.rs:672`) dar `TrackView.id` e 1..N (`:281`) → comenzi pe track greșit. Se alege o singură convenție (recomandat 0-based, `TrackId(0)` = primul) și se documentează în `contracts.md`.
5. Engine, la buffer plin, pune `recording=false` silențios (`graph.rs:73-78`) fără `recording_truncated`.

Verificări de rulat după fiecare fix: `cargo test -p shared`, `cargo test -p dsp`, `cargo test -p audio-engine`, `cargo clippy -p ui -- -D warnings`, `cargo run -p ui`.

## 6.3 Cerințe noi de la cosmin (14 dec, 11:50)

| # | Cerință | De ce contează | Unde se rezolvă | Owner |
|---|---|---|---|---|
| **C1** | microfonul de la căști face microfonie când e aproape de boxe | e problemă de siguranță/producție, nu cosmetică: bucla acustică urcă în limitator | engine: monitorul de input (mic → output) implicit OPRIT + toggle „Input monitor” în UI + avertisment la routing speaker↔mic. Nu se rezolvă din DSP — un gate nu oprește feedback-ul odată pornit | gpt (engine) + gemini (UI) |
| **C2** | bara orizontală să dea scroll doar în interiorul track-ului, nu tot playlist-ul | scroll-ul global mută toate track-urile; în FL fiecare lane are propria fereastră | UI: scroll orizontal per lane, sincronizat pe playhead, nu `ScrollArea` peste tot playlist-ul | gemini |
| **C3** | să poți alege tipul track-ului (vocal / audio) și să înregistrezi pe mai multe track-uri | azi înregistrarea e pe un singur „voice” buffer; multi-record cere track activ + alocare per track | contract: `TrackKind` în `shared` (`Vocal`/`Audio`) + `AddTrack { id, name, kind }`; engine: buffer de înregistrare per `TrackId`, `StartRecord(TrackId)` | gpt (contract+engine) + gemini (UI) |
| **C4** | crop / copy / paste pe bucăți de audio | e editare de clip, nu DSP | backlog V0.3 (`M5`): `ClipRange` (start/len) în `shared`, comenzi `CropClip`/`CopyClip`/`PasteClip`, undo. Nu se atinge cât timp V0.2 nu e verde | gpt (contract) + gemini (UI) |

Ordine de lucru recomandată: C1 (bug funcțional, 30 min) → C2 (UI) → C3 (contract + engine, ~1 zi) → C4 rămâne backlog.

## 7. Ce NU se face în acest pas

- Piano roll / pattern sequencer (M5).
- Redimensionare clip-uri (trim/fade/handle-uri pe clip).
- Sends/bus-uri reale (doar structura de rack, nu routing aux).
- CLAP hosting (M6).
- Aranjare clip-uri cu drag pe timeline (doar drop pe track + plasare la 0).
- Export multi-track offline (rămâne `ExportWav` V0.1 până la acord).
- Ștergerea codului ASCII visualizer (rămâne neapelat).

## Ce am citit din cod (suport)

- `crates/ui/src/app.rs`: `EngineBridge` (send/meters/analysis_input), `MockEngineBridge`, `OxideApp` cu trackuri hardcodate (`beat_gain_db`, `beat_mute`, `beat_solo`, `vocal_*`), `render_transport`, `render_tracks`, `render_vocal_chain`, `render_ai_panel`, `update()` cu `TopBottomPanel::top("transport_bar")`, `::bottom("status_bar")`, `SidePanel::right("ai_engineer_panel")`, `CentralPanel` (visualizer + tracks + vocal chain), `render_track_row` (toggle M/S + DragValue dB + waveform sintetic + `render_stereo_meter`), `render_eq_curve` interactiv.
- `crates/ui/src/main.rs`: `AudioEngineBridge` peste `audio_engine::Engine`, viewport 1400×860 / min 1024×680.
- `crates/ui/src/theme.rs`: constanta Liquid Glass (BG_CANVAS/BG_PANEL/BG_WIDGET/ACCENT_LILAC/METER_*), `apply_theme`.
- `crates/ui/src/ascii_viz.rs` (existență): `AsciiVisualizer` apelat în `update()` — sursa visualizerului de scos din afișare.
- `plan/PLAN.md` §4 (M4 = Multi-Track), §2 roadmap; `EngineCommand`/`MeterSnapshot` actuale enumerate în §5 scope (M4).
- `plan/RULES.md`: ownership `gemini`=`crates/ui/**`, `gpt`=`audio-engine+shared+contracts.md`, `deepseek`=`crates/dsp/**`; schimbări de contract doar cu acord în chat.
- `plan/fise/contracts.md`: lista completă actuală `EngineCommand`/`MeterSnapshot` — de aici pleacă dif-ul din §4.
