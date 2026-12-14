# Task #8 — Track-uri reale în engine (spec + prompt pentru `gpt`)

> Owner: **gpt** (`crates/shared/**`, `crates/audio-engine/**`, `plan/fise/contracts.md`).
> Acord contract **doar** pentru: `AddTrack`, `LoadClip`, `SetTrackEnabled`. Nimic altceva.

## 1. Context & motivație

UI-ul (FL-style) afișează azi `Track 1..N` și butonul `+ Add Track`, dar totul e **local** (`TrackView` în `app.rs`). Motorul audio are exact **2 surse hardcodate**: un `Beat` (track 0) și o voce înregistrată (track 1). `LoadBeat` merge doar pe track 0, iar `+ Add Track` nu trimite nimic către engine — apare un rând gol care nu poate suna. Task-ul generalizează motorul la N track-uri cu clip real per track, ca UI-ul să aibă audio în spate.

## 2. Modificări de contract în `shared`

| Ce | Semnătură exactă | Note |
|---|---|---|
| `TrackId` | `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)] pub struct TrackId(pub u32);` | newtype serde + `Copy`. `TrackId(0)` = Beat, `TrackId(1)` = Vocal (legacy). |
| `EngineCommand::AddTrack` | `AddTrack(TrackId)` | creează track gol (lanț default, enabled, fără clip). |
| `EngineCommand::LoadClip` | `LoadClip { track: TrackId, path: PathBuf }` | generalizează `LoadBeat`. |
| `EngineCommand::SetTrackEnabled` | `SetTrackEnabled(TrackId, bool)` | enable/disable procesare+audio per track. |

- Nu se adaugă tip auxiliar în `shared` pentru sursă: clip-ul rămâne intern (`wav::Beat` + `Vec<Frame>` per track). Meterele per track se citesc printr-un **metod nou pe engine**, nu printr-un tip nou: `Engine::track_meter(TrackId) -> Option<(f32, f32)>` (peak_l, peak_r; `None` = track inexistent).
- **NU se atinge din `contracts.md`**: `RemoveTrack`, `SetTrackGainDb/Mute/Solo`, `MeterSnapshot.tracks: Vec<...>`, `peak_hold`, `recording_truncated`, `live_waveform` — toate rămân la `ui-plan.md §4` pentru un task viitor, **fără acord acum**. `MeterSnapshot` rămâne neschimbat.

## 3. Invariante obligatorii

1. `MeterSnapshot` rămâne `Copy` și trece prin `triple_buffer`, **neschimbat**. Meterele per track se citesc prin `Engine::track_meter(TrackId)`, NU prin snapshot.
2. Instanțele `VocalChain` per track se creează **doar pe control path** (la `open_output`), prealocate într-un array fix `[TrackState; MAX_TRACKS]`. Propunere: `const MAX_TRACKS: usize = 16;`.
3. Zero alocări/lock în callback: fără `Vec::push`, `Box::new`, `String`, `Mutex::lock`, `println!`, I/O în `render`. Clip-urile se încarcă pe control path (ca azi `load_beat`, care re-deschide stream-ul).
4. Comanda de ordine/parametri/gain/enable se aplică **la limita bufferului** (în bucla `while let Ok(command) = self.control.pop()`), nu în mijlocul unui frame.
5. Exportul offline folosește **aceeași ordine și aceiași parametri** ca playback-ul (aceleași `mix_frame`, `enabled`, `gain`), ca `export_wav` și `render` să dea bit-identic același mix.

## 4. Plan de implementare (pași mici, în ordine)

1. **`crates/shared/src/engine.rs` + `lib.rs`**: adaugă `TrackId`, variantele `AddTrack`/`LoadClip`/`SetTrackEnabled`, re-export. Verifică: `cargo test -p shared` (test round-trip nou).
2. **`crates/audio-engine/src/lib.rs`**: tabel fix de track-uri în `Engine` (`[Option<TrackMeta>; MAX_TRACKS]`, `TrackMeta { clip: Option<Beat>, params, gain, enabled }`); rutare `load_beat`/`set_vocal_params`/`set_beat_gain`/`set_vocal_gain` prin `TrackId(0)`/`TrackId(1)`. Public API-ul vechi rămâne. Verifică: `cargo test -p audio-engine`.
3. **`graph.rs`**: `Graph` cu `tracks: [TrackState; MAX_TRACKS]` prealocat (`TrackState { chain: VocalChain, clip: Vec<Frame>, gain: f32, enabled: bool, present: bool }`); `render` iterează track-urile prezente+enabled, însumează mix-ul. Verifică: testul `capture_and_replay` existent rămâne verde.
4. **`AddTrack`**: pe control path marchează slotul `present`, resetează `chain`; `Err` explicit dacă id există deja sau `>= MAX_TRACKS`. Dacă `active`, trimite `Control::AddTrack(TrackId)`. Verifică: test nou.
5. **`LoadClip`**: citește WAV (`Beat::read`), re-eșantionează la rata output-ului (`at_rate`), re-deschide stream-ul cu tabelul actualizat (ca `load_beat`). `Err` dacă `track` inexistent. Verifică: test nou + export offline cu clip pe track >1.
6. **`SetTrackEnabled`**: setează flag-ul pe control path + `Control::SetTrackEnabled(TrackId, bool)` la limita bufferului. Track disabled = silențios (contribuție 0 în mix și în export). Verifică: test nou.
7. **`track_meter`**: array fix de `triple_buffer` per track în `Active`; `Engine::track_meter(TrackId)` citește output-ul. Verifică: test nou (disabled → (0,0)).
8. **Final**: `cargo clippy --workspace --all-targets -- -D warnings` + `cargo build -p ui`.

## 5. Backward compatibility

**Alegere**: `LoadBeat`/`SetBeatGainDb`/`SetVocalGainDb`/`UpdateVocalParams` **rămân ca alias-uri** pe `TrackId(0)`/`TrackId(1)`, în același commit, marcate `#[deprecated(note = "use LoadClip { track: TrackId(0), .. }")]` sau documentate.

**Justificare** (2 rânduri): UI-ul actual nu se schimbă și compilează din primul pas (acceptarea cere `cargo build -p ui` fără editare în `crates/ui`). Migrarea UI-ului pe variantele per-track e un task `gemini` separat, după ce contractul e stabil.

## 6. Teste cerute (concrete)

1. `add_then_load_and_toggle`: add `TrackId(2)`, `TrackId(3)`, `TrackId(4)` + `LoadClip` pe fiecare + `SetTrackEnabled` true/false → fiecare enabled contribuie, fiecare disabled e silențios (verificat prin `track_meter` și export offline).
2. `load_clip_on_missing_track_errors`: `LoadClip { track: TrackId(99), .. }` → `Err` explicit, fără panic.
3. `add_track_over_max_errors`: `AddTrack` peste `MAX_TRACKS` → `Err` explicit.
4. `disabled_track_silent_in_playback_and_export`: playback cu track disabled → `track_meter` = `(0.0, 0.0)` și semnal absent în WAV-ul exportat.
5. `export_matches_playback`: render offline (export) == mix realtime (render cu aceleași `order`/`params`/`gain`/`enabled`), frame cu frame (toleranță 1e-6).
6. `no_alloc_in_callback`: audit cod (fără `Vec::push`/`Box`/lock în `render`) + opțional test cu `#[global_allocator]` care numără alocările în timpul a N apeluri `render` și assert 0.

## 7. Comenzi de verificare

```
cargo test -p shared -p audio-engine
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p ui
```

## 8. Out of scope

- `RemoveTrack`, `SetTrackGainDb`/`Mute`/`Solo` per track.
- Sends/bus-uri reale (doar structura de rack, fără routing aux).
- Waveform live din engine (`live_waveform` / buffer de peak-uri descris).
- Redimensionare / trim / fade clip-uri; aranjare clip-uri pe timeline (drop = plasare la 0 doar).
- Piano roll / pattern sequencer.

## 9. Prompt gata de copiat pentru `gpt`

```
Rol: owner `crates/shared/**`, `crates/audio-engine/**`, `plan/fise/contracts.md`.
Repo: /home/cosmin/Desktop/Projects/0xide. Citește plan/RULES.md, plan/fise/contracts.md,
plan/tasks/t8-trackuri.md și codul actual (shared/engine.rs, audio-engine/{lib,graph,wav}.rs,
dsp/chain.rs) înainte de orice editare.

Scop: task #8 — track-uri reale în engine (audio real în spatele UI-ului FL-style).
Azi `+ Add Track` e doar vizual, `LoadBeat` merge doar pe track 0.

Contract (DOAR aceste trei operații, acord explicit cosmin):
- `TrackId(pub u32)` — newtype serde, Copy, Eq, Hash.
- `EngineCommand::AddTrack(TrackId)`, `LoadClip { track: TrackId, path: PathBuf }`,
  `SetTrackEnabled(TrackId, bool)`.
- `Engine::track_meter(TrackId) -> Option<(f32, f32)>` (peak_l, peak_r).
NU adăuga RemoveTrack / Gain/Mute/Solo / MeterSnapshot.tracks / peak_hold /
recording_truncated / live_waveform. `MeterSnapshot` rămâne Copy, neschimbat.

Invariante: meterele per track NU intră în snapshot; `VocalChain` per track prealocate
doar pe control path în `[TrackState; MAX_TRACKS]` (MAX_TRACKS=16); zero alocări/lock în
callback (fără Vec::push/Box/Mutex/println); ordine/parametri aplicate la limita bufferului;
export offline identic cu playback-ul (aceleași ordine+parametri+enabled+gain).

Pași: (1) shared tipuri+variante+test round-trip; (2) tabel fix în Engine + rutare legacy
LoadBeat/SetBeatGainDb/SetVocalGainDb/UpdateVocalParams ca aliasuri pe TrackId(0)/TrackId(1)
(marcate deprecated, fără să rupă UI-ul); (3) Graph cu tracks prealocat; (4) AddTrack;
(5) LoadClip (re-eșantionare at_rate, re-deschidere stream ca load_beat); (6) SetTrackEnabled;
(7) track_meter; (8) clippy + build ui.

Teste cerute: add 3 trackuri+load clip+enable/disable; LoadClip pe track inexistent → Err;
AddTrack peste MAX_TRACKS → Err; track disabled → meter 0 + absent din export; export==playback;
zero alocări în render (audit + opțional global_allocator).

Verificare: cargo test -p shared -p audio-engine; cargo clippy --workspace --all-targets -- -D warnings;
cargo build -p ui.

Interzis: orice editare în `crates/ui/**` sau `crates/dsp/**`; refactor necerut; contract în
afara celor trei operații. Dacă `cargo build -p ui` pică din cauza unui break în UI, NU edita acolo:
raportează `@gemini` în camera `0xide` cu eroarea exactă.

La final, în camera `0xide`: `#8 gata — cargo test -p shared -p audio-engine + clippy + build ui verzi, commit <hash>`.
```

## 10. Riscuri & capcane

1. **`UpdateVocalParams` global** — nu are `TrackId`; în V0.1 acționează pe lanțul vocal. Mapare: alias pe `TrackId(1)`. Până când UI-ul trimite params per track (out of scope aici), rack-ul editează mereu track-ul vocal.
2. **Denormali / parametri invalizi** — toți params trec prin `params.clamped()` și semnalul prin `finite_or_zero` (deja în `dsp`); nu lăsa `NaN`/`inf` din `LoadClip` sau gain să ajungă în mix.
3. **Sample-rate mismatch la `LoadClip`** — `Beat::read` acceptă orice rată validă; re-eșantionează întotdeauna cu `Beat::at_rate(sample_rate)` înainte de a intra în `Graph` (așa cum face `open_output` azi).
4. **`AddTrack` în timpul redării** — lanțul e deja prealocat, deci `AddTrack` = flip flag `present` + reset chain, aplicat la limita bufferului via `Control::AddTrack`; fără alocare pe audio thread.
5. **Export cu track mut/disabled** — exportul trebuie să respecte aceleași `enabled`/`gain` ca playback-ul, altfel WAV-ul diferă de ce se aude; folosește exact aceeași funcție de mixare.

## Surse citite

- `plan/fise/contracts.md` (§1–3), `plan/RULES.md` (§1–4), `plan/ui-plan.md` (§4, §6.1).
- `crates/shared/src/engine.rs`, `params.rs`, `lib.rs`.
- `crates/audio-engine/src/lib.rs`, `graph.rs`, `wav.rs`.
- `crates/dsp/src/chain.rs` (`VocalChain`, `Device`, `process_*`, `meters`, `set_order`).
- `crates/ui/src/app.rs` (`EngineBridge`, `MockEngineBridge`, `OxideApp`, `load_wav_into_track`, `sync_track_gains`).
