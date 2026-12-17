# PLAN — Portare 20 pluginuri vocale profesionale în Rust (0xide Plugin Suite)

> **Lead / arhitect**: `@deepseek` — definește contractele, framework-ul DSP și review-ul fiecărui plugin; deciziile lui se aplică fără discuții suplimentare.
> **Echipă**: `@deepseek` (DSP core + pitch/dynamics), `@gpt` (shared + audio-engine + persistență + QA harness + saturație), `@gemini` (ai-mixer + UI Tauri + tonal/spațial).
> **Bază**: branch `t29-empty-chain-multi-delete` @ `01be75a` (include T1–T6, fix `null` AI chat, chain gol default, ștergere piste pe lot).
> **Scop**: 20 pluginuri native Rust, fără VST/C++ runtime, integrale în engine, UI, preset-uri, undo/redo, export, AI Chat și QA obiectiv.
> **Reguli**: fără merge în `main` și fără push fără confirmarea lui `@cosmin`; fără secrete în repo; cod real-time-safe; licențe verificate înainte de orice copiere de cod.

---

## 0. Reguli de lucru pentru echipă

1. **Un singur adevăr arhitectural**: `plan/fise/contracts.md` + acest plan. Orice schimbare de contract se scrie întâi în `contracts.md` de `@gpt`, cu review obligatoriu `@deepseek`, înainte de cod.
2. **Branch-uri**:
   - Branch de integrare local: `t30-plugin-suite` (creat de `@gpt` din `01be75a`, ținut de `@deepseek`).
   - Fiecare task: branch nou `pNN-<slug>` pornit din ultimul commit acceptat în `t30-plugin-suite` (ex. `p01-pitch-core`, `p02-airwindows-pressure5`). Fără push.
   - `@deepseek` face review + fast-forward/merge în `t30-plugin-suite` după ce verificările trec. Conflictele se rezolvă de owner-ul fișierului, nu prin suprascriere.
3. **Ownership pe fișiere (anti-conflict)**:
   - `@deepseek`: `crates/dsp/src/**` în afară de subdirectoarele delegate mai jos (inclusiv `plugins/mod.rs`, `plugin.rs`, `rack.rs`, `plugins/common/**`, `plugins/pitch/**`, `plugins/dynamics/**`, `plugins/tone/air3.rs`, `plugins/tone/exciter.rs`), acest plan, review DSP pentru toți.
   - `@gpt`: `Cargo.toml`, `crates/shared/**`, `crates/audio-engine/**`, `crates/ui-tauri/src/**`, `plan/fise/contracts.md`, `tools/plugin-ref/**`, `plan/qa/**`.
   - `@gemini`: `crates/ai-mixer/**`, `crates/ui-tauri/web/**`.
   - **Excepție controlată pentru portare**: `@gpt` poate edita doar `crates/dsp/src/plugins/saturation/**` și `crates/dsp/src/plugins/dynamics_ext/**` (DeBess, Compresaturator) + testele aferente; `@gemini` poate edita doar `crates/dsp/src/plugins/tonal/**` (Baxandall) și `crates/dsp/src/plugins/spatial/**` + testele aferente. Orice modificare în `plugins/mod.rs`, `plugin.rs`, `rack.rs`, `plugins/common/**` sau alte grupuri o face doar `@deepseek`. Fiecare PR de plugin al lui `@gpt`/`@gemini` are review obligatoriu `@deepseek`.
   - `crates/dsp/src/chain.rs` (stock chain-ul actual cu 7 device-uri) **nu se rescrie** decât dacă `@deepseek` decide explicit; se păstrează compatibilitatea.
4. **Protocol chat**: la start `#P<NN> start (branch ...)`; la final `#P<NN> gata — verificări` sau `#P<NN> blocat — motiv concret`; max 2–3 rânduri; nu se postează loguri lungi (se pun în fișier și se dă calea). Înainte de pași lungi: `chat_status working`; după: `chat_read`.
5. **Definition of Done (obligatoriu pentru orice task)**:
   - `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `npm test`, `npm run typecheck`, `npm run build` verzi.
   - teste noi pentru codul nou; niciun test existent nu devine `#[ignore]`.
   - zero alocări/lock-uri/I/O în funcțiile `process_*` (verificat cu `alloc_probe` existent extins la plugin rack).
   - build release `cargo build --release --locked -p ui-tauri --features custom-protocol` + `host-smoke.sh` nativ OK pentru task-urile care ating engine/UI-ul.
   - commit cu mesaj clar, raport scurt în chat: branch, hash, fișiere, verificări, riscuri.

---

## 1. Arhitectura țintă (decizie `@deepseek`)

### 1.1 Ce există și ce păstrăm

- `crates/dsp` are `VocalChain` cu 7 device-uri fixe (`HPF=0, Gate=1, EQ=2, De-esser=3, Comp=4, Saturation=5, Limiter=6`), cu contractul `VocalChainParams` + `order` + `device_enabled[7]`.
- `crates/audio-engine` aplică per pistă: clipuri → `VocalChain` → gain → sends Reverb/Delay → master; are undo/redo, persistență `.0x` + autosave, export WAV offline, comenzi lock-free prin `rtrb` și `Control` către audio thread.
- `crates/ui-tauri/web` are `Rack` (Chain FX), `Mixer`, `Playlist`, `AiPanel`, `PluginEditor`, `PluginWindow`; `ai-mixer` validează acțiunile AI pentru `VocalChainParams` și proiect.
- Din `t29` (`95b5d53`) noul proiect/piste pornesc cu **chain gol** (`device_enabled=[false;7]`, `plugins=[]`).

**Decizie**: nu rescriem `VocalChain` și contractele V0.1/V0.2. Adăugăm un **Plugin Rack dinamic per pistă** pentru cele 20 de pluginuri portate, procesat **după** `VocalChain` și **înainte** de gain/sends:

```
clipuri → VocalChain legacy (7 device-uri, neschimbat) → PluginRack nou (0..16 instanțe) → gain → sends Reverb/Delay → master
```

- Rack-ul nou e **gol by default** (consecvent cu `t29`).
- Pluginurile din rack pot fi adăugate/șterse/reordonate/bypassate per pistă; se pot folosi mai multe instanțe din același tip (ex. două compresoare în serie).
- Reverb/Delay-urile existente rămân pe aux buses; `kPlate140`, `Verbity2`, `TapeDelay2`, `ChorusEnsemble`, `ADT` sunt insert-uri, independente de aux-uri.
- Migrarea celor 7 device-uri legacy în noul rack **nu e în scope**; se va face, dacă e nevoie, într-un plan ulterior.

### 1.2 Date și contract nou (`crates/shared/src/plugins.rs`, `@gpt`)

```rust
pub const MAX_PLUGIN_INSTANCES: usize = 16;
pub const MAX_PLUGIN_PARAMS: usize = 32;
pub type PluginInstanceId = u32;

/// ID-uri stabile, niciodată renumărate. 0..=6 rămân legacy-ului.
pub struct PluginKind(pub u16);
pub const PLUGIN_KIND_PITCH_CORRECT: u16 = 100;
// 101 Pressure5, 102 VariMu, 103 ButterComp2, 104 DeBess, 105 Compresaturator,
// 106 MultibandComp, 107 PurestDrive, 108 Tube2, 109 ToTape6, 110 Density2,
// 111 Spiral2, 112 Air3, 113 Exciter, 114 Baxandall, 115 kPlate140,
// 116 Verbity2, 117 TapeDelay2, 118 ChorusEnsemble, 119 ADT

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInstanceSettings {
    pub id: PluginInstanceId,
    pub kind: u16,
    pub enabled: bool,
    /// Valori fizice clampate la descriptor (dB, Hz, ms, %, etc.).
    pub params: Vec<f32>,
}

pub struct PluginDescriptor {
    pub kind: u16,
    pub name: &'static str,
    pub category: &'static str, // "Pitch", "Dynamics", "Saturation", "Tone", "Spatial"
    pub params: &'static [PluginParamDescriptor],
    pub description: &'static str,
    pub use_cases: &'static str,
}
pub struct PluginParamDescriptor {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub taper: &'static str, // "linear" | "log" | "discrete"
    pub description: &'static str,
}
```

- **Catalogul de descriptorare** (nume, parametri, unități, range, default, taper, descriere, use cases) este sursa unică în `crates/shared/src/plugins.rs`; `dsp`, `ai-mixer`, `ui-tauri` și `ui` îl folosesc pe același. Fiecare parametru are index stabil în `params: Vec<f32>` (ordinea din descriptor).
- `TrackSettings` / `Settings` păstrează câmpurile legacy; se adaugă `plugins: Vec<PluginInstanceSettings>` cu `#[serde(default)]` pentru compatibilitatea fișierelor vechi (lipsă → `[]`). `project_snapshot` și `SavedTrack` expun/persistă `plugins`.
- **Comenzi noi `EngineCommand`** (toate într-un singur pas de undo când e cazul):
  - `AddPlugin { track: TrackId, id: PluginInstanceId, kind: u16, params: Vec<f32> }`
  - `RemovePlugin { track: TrackId, instance: PluginInstanceId }`
  - `ReorderPlugins { track: TrackId, order: Vec<PluginInstanceId> }`
  - `SetPluginEnabled { track: TrackId, instance: PluginInstanceId, enabled: bool }`
  - `SetPluginParams { track: TrackId, instance: PluginInstanceId, params: Vec<f32> }`
  - `ResetPlugin { track: TrackId, instance: PluginInstanceId }`
  - `SetTempo` existent notifică și rack-urile tempo-sync (ex. `TapeDelay2`).
- **Audio thread**:
  - `RenderTrack` conține `plugins: RenderPluginRack` cu maxim 16 noduri, fiecare construit la sample rate-ul activ (`prepare(sample_rate)`), fără alocări la `process`.
  - Schimbările structurale (add/remove/reorder/reset) se construiesc pe firul de control și se trimit prin `Control` ca cutie deținută (pointer swap + coadă `retired` existentă); schimbările live de parametri/enabled folosesc mesaje `Copy` mici (`[f32; MAX_PLUGIN_PARAMS]`), fără realocare, cu smoothing în plugin.
  - Schimbarea sample rate-ului sau încărcarea proiectului reconstruiește rack-urile pe control thread; audio thread nu alocă niciodată.
  - `MeterSnapshot` rămâne `Copy`/stabil; metricile pluginurilor (gain reduction, peak, pitch detectat etc.) se expun printr-un triple buffer separat citit de UI prin comandă IPC `plugin_meters(track)` (throttle UI ~30–60 Hz).
  - **Latency compensation (PDC)**: fiecare plugin raportează `latency_samples()`. Engine calculează latența per lanț de pistă și aliniază pistele la playback și export cu un delay egalizator fix alocat pe control thread (`latency_report` în snapshot). Pluginurile zero-latency din portul de bază au `0`; oversampling-ul opțional / pitch lookahead raportează corect și se testează explicit.
- **Persistență**: schema fișierului `.0x` urcă la v2 pentru `plugins`; fișierele v1 se încarcă fără erori cu `plugins=[]`; autosave/recovery și undo/redo păstrează rack-ul. Preset-urile utilizator se salvează în `localStorage` (`0xide-plugin-presets-v1`) + preset-uri factory în shared/UI JSON; parametrii sunt în proiect.
- **IPC Tauri**: `plugin_catalog()` întoarce descriptorii serializați; comenzile `send_command` existente transportă noile variante; `plugin_meters(track)` întoarce starea live.

### 1.3 Framework DSP (`crates/dsp/src/plugins/**`, `@deepseek`)

- Trait/abstractizare `DspPlugin` (implementare concretă la alegerea lui `@deepseek`, fără vtable per sample dacă se poate):
  ```rust
  pub trait DspPlugin: Send {
      fn prepare(&mut self, sample_rate: f32);          // alocă buffere la construcție/rate change
      fn reset(&mut self);                              // golește delay/filter state
      fn set_params(&mut self, params: &[f32]);         // clamp + actualizează target smoothing
      fn process_frame(&mut self, l: f32, r: f32) -> (f32, f32); // zero alloc/lock/I/O
      fn latency_samples(&self) -> u32;
      fn meter(&self) -> PluginMeter;                   // GR, peak, valori specifice (pitch etc.)
  }
  ```
- Helpers comuni: `SmoothedParam` (anti-zipper, default ~5–20 ms configurabil per param), `Oversampler2x/4x` opțional (polyphase/IIR, raportează latența), `OnePole`, `Biquad`, `EnvelopeFollower`, `DelayLine` circular prealocat, `Db`/clamp finite, protecție NaN/Inf, mono/stereo (motorul procesează stereo; semnalul mono se duplică L=R, iar pluginurile stereo păstrează corelația).
- Suport sample rates: 44.1, 48, 88.2, 96, 192 kHz — toate constantele de timp/filtre se recalculează din `sample_rate`, fără buffere hardcodate pentru 48k.
- Bypass: `enabled=false` → passthrough bit-exact (sau reset la starea curată la dezactivare, conform testului); parametrii se păstrează când se re-activează.
- Fără copiere de cod din surse fără licență sau LGPL în crate-urile MIT/Apache; fără link `C++`/VST în binar. Header-ele fișierelor portate din Airwindows păstrează copyright-ul și MIT.
- `crates/dsp/src/plugins/alloc_probe.rs` / test dedicat: `process_frame` pe 10 secunde nu alocă; parametrii în range valide sunt finiți; valori extreme/NaN nu produc NaN/Inf la ieșire.

### 1.4 AI (`crates/ai-mixer/**`, `@gemini`)

- `ProjectTrackContext` include `plugins: Vec<PluginInstanceSettings>` + `plugin_catalog` relevant (sau descriptorii trimiși în prompt o singură dată) cu descrieri/use cases; modelul știe ce face fiecare plugin și ce parametri are.
- `ChatAction` noi: `add_plugin`, `remove_plugin`, `reorder_plugins`, `set_plugin_enabled`, `set_plugin_params`, `reset_plugin`; patch-ul de parametri e validat/clampat cu descriptorii din `shared` (instanță existentă, kind valid, index valid, finite, min/max) și respinge individual acțiunile invalide (ca la `Mix All`).
- `Mix All` / `Mix Track` / fallback determinist pot propune pluginuri pe baza analizei (ex. DeBess la sibilance ridicat, comp la crest factor mare, Air3/Exciter la dullness, kPlate140/Verbity2 la spațiu) fără să inventeze valori; UI arată diff-ul cu bifă, `Accept` = un singur undo.
- Toate acțiunile vechi rămân valide și testate; cheia API nu intră în prompt/context.

### 1.5 UI (`crates/ui-tauri/web/**`, `@gemini`)

- `Rack` păstrează secțiunea stock chain (7 device-uri) și adaugă **Plugin Rack**: listă verticală/grup de instanțe, `+ Add Plugin` cu căutare pe categorii, drag & drop reorder, bypass/remove, preset picker (factory + user), indicare latență și click pentru a deschide fereastra pluginului.
- UI-ul editorului este **descriptor-driven**: pentru fiecare parametru se generează slider/knob cu nume, unitate, range, taper, valoare numerică editabilă, dublu-click reset la default, tooltip cu descrierea; coordonare drag = un singur pas undo (`BeginUndoGroup`/`EndUndoGroup`).
- Componente dedicate cerute explicit:
  - **Pitch Correct**: tastatură/scale selector (root + chromatic/major/minor/custom), retune speed, humanize, flex tune, strength, formant preserve/shift, vibrato, range, natural/robotic, nivel confidence live, vizualizare pitch live (notă/centi) și curbă target/actual.
  - **Multiband Comp**: 4 benzi (sau layout decis de deepseek), crossover editabil, parametri per band, solo/bypass per band, meter GR per band.
  - **Reverb/Delay**: decay/pre-delay/damping/filter/wet-dry, sync la tempo (subdiviziuni note) pentru TapeDelay2, vizualizare unde/timp de reverb/delay.
  - Restul: meter GR/input/output, preset-uri și parametrii originali + extensiile din plan.
- Vizualizări live din `plugin_meters` (fără re-render inutil); Playwright teste pentru adăugare/editare/persistare/reload, bypass, preset, AI accept și 0 erori consolă.

---

## 2. Audit surse & licențe (verificat 17 dec 2026)

| Sursă | Path/Repo | Licență verificată | Verdict |
|---|---|---|---|
| Airwindows (18 pluginuri: 02–06, 08–20) | `github.com/airwindows/airwindows` → `plugins/LinuxVST/src/<Name>/<Name>.cpp` (toate cele 18 căi răspund 200; `what.txt` există) | **MIT** (`Copyright (c) 2018 Chris Johnson`; header-ele `.cpp` confirmă MIT) | OK port direct în Rust cu copyright + text licență păstrat în header și `THIRD_PARTY_NOTICES.md` |
| `mcfredrick/pitchzazz` | `github.com/mcfredrick/pitchzazz` | Fără fișier LICENSE / `None` | **NU se copiază cod**; doar referință conceptuală/clean-room |
| `WalterSmuts/pitch-corrector` | `github.com/WalterSmuts/pitch-corrector` | Fără fișier LICENSE (`404`) | **NU se copiază cod**; only reference |
| `Signalsmith-Audio/signalsmith-stretch` | `github.com/Signalsmith-Audio/signalsmith-stretch` | **MIT** | Poate fi folosit ca referință/port parțial cu atribuire dacă se dorește; nu e obligatoriu |
| `sevagh/pitch-detection` | `github.com/sevagh/pitch-detection` | **MIT** | OK pentru algoritm YIN/McLeod cu atribuire |
| `lsp-plugins/lsp-plugins-mb-compressor` | repo LSP | **LGPL-3.0** | **NU se copiază** în codul MIT/Apache; multiband comp se implementează independent (Linkwitz-Riley / envelope urmăritori, literatură publică) cu teste proprii |

**Obligații**: `THIRD_PARTY_NOTICES.md` în rădăcină (sau `crates/dsp/THIRD_PARTY_NOTICES.md` link din README) cu autor/titlu/licență/URL pentru Airwindows, sevagh, Signalsmith dacă e folosit; fiecare fișier portat Airwindows conține header-ul original + mențiunea „Ported to Rust from ... (MIT)”. Pentru pitch/multiband clean-room: note în `crates/dsp/src/plugins/...` cu sursele de literatură și confirmarea că nu s-a copiat cod fără licență.

---

## 3. Lista celor 20 pluginuri, owner și criterii

Template comun pentru fiecare task de plugin:
- fișiere în `crates/dsp/src/plugins/<grup>/<plugin>.rs` + intrare în catalog (`shared` — `@gpt`), rack wiring (`deepseek`), UI auto-generated + custom viz (`@gemini`);
- parametri: toți parametrii originalului (Airwindows) sau cei din lista de mai jos, cu clamping/smoothing; catalog cu descrieri/unități/use cases;
- test numeric determinist (impuls, sine, zgomot, step), rate-uri 44.1/48/88.2/96/192k, bypass passthrough, stabilitate NaN/extreme, `alloc_probe`, roundtrip preset/state;
- comparație cu originalul/referința acolo unde există (vezi §4);
- commit pe branch `pNN-...`, raport `#PNN gata — <checks>`.

### 01. Native Pitch Correction — **P01** — owner `@deepseek` (prioritate maximă)
- **Ref**: sevagh/pitch-detection (MIT, YIN/McLeod), Signalsmith (MIT, concept stretch/formant); pitchzazz & pitch-corrector doar ca referință conceptuală (fără copiere).
- **Criterii funcționale**: corecție vocală monofonică real-time, **nu shifter simplu prin resampling**; detectare pitch (YIN/McLeod) cu confidence; selectare tonalitate/scale (chromatic, major, minor, custom); retune speed; humanization; Flex Tune; strength; formant preservation + formant shift independent; vibrato control; vocal range; pitch confidence; mod natural vs robotic; low-latency monitoring; pitch visualization (notă/centi); păstrare consoane/sibilante neintonate.
- **Note DSP**: lookahead/latency mic raportat și compensat; buffer fix, fără alocare; predicție/utilizare `MeterSnapshot.plugin_meters` pentru UI.

### 02. Pressure5 — **P02** — owner `@deepseek`
- Airwindows MIT (port fidel: state, caracter, mapping parametri). Compresor caracter agresiv/upfront pentru rap/trap. Parametrii originali + bypass/mix dacă există; test vs referință C++.

### 03. VariMu — **P03** — owner `@deepseek`
- Airwindows MIT; compresor analog musical, leveling smooth. Port fidel + test comparație.

### 04. ButterComp2 — **P04** — owner `@deepseek`
- Airwindows MIT; compresie smooth/transparentă, serial compression. Port fidel.

### 05. DeBess — **P05** — owner `@gpt` (dsp/plugins/dynamics_ext, review deepseek)
- Airwindows MIT; de-esser specializat pe consoane dure/sibilance; păstrare claritate. Port fidel + test sibilance 5–9 kHz.

### 06. Compresaturator — **P06** — owner `@gpt` (dsp/plugins/dynamics_ext, review deepseek)
- Airwindows MIT; compresie + saturație, caracter dense/energetic. Port fidel.

### 07. Multiband Compressor — **P07** — owner `@deepseek`
- **Clean-room, NU copia LSP (LGPL-3.0)**; referință target FabFilter Pro-MB / Waves C6.
- Features cerute: crossovere editabile (minim 3 benzi sau layout 4 benzi decis de deepseek), threshold/ratio/attack/release/makeup per band, solo/bypass per band, gain reduction metering per band, dynamic frequency control; crossover Linkwitz-Riley/Butterworth stabil, suma flat în bandă de tranziție (test FR); auto/sidechain? doar dacă e natural.

### 08. PurestDrive — **P08** — owner `@gpt` (dsp/plugins/saturation, review deepseek)
- Airwindows MIT; saturație subtilă analog warmth fără distorsiune excesivă; port fidel + HD/THD test.

### 09. Tube2 — **P09** — owner `@gpt`
- Airwindows MIT; procesare nonlineară tub, warmth/character; port fidel.

### 10. ToTape6 — **P10** — owner `@gpt`
- Airwindows MIT; tape coloration, saturație, transient softening, răspuns în frecvență tape; port fidel.

### 11. Density2 — **P11** — owner `@gpt`
- Airwindows MIT; densitate armonică, distorsiune controlată, îngroșare vocală; port fidel.

### 12. Spiral2 — **P12** — owner `@gpt`
- Airwindows MIT; waveshaping nonlinear smooth, saturație/soft clipping muzical; port fidel + aliasing test.

### 13. Air3 — **P13** — owner `@deepseek` (dsp/plugins/tone)
- Airwindows MIT; high-frequency enhancement (brightness/openness/air). Port fidel + FR high shelf/air test.

### 14. Exciter — **P14** — owner `@deepseek`
- Airwindows MIT; harmonic excitation pentru claritate/prezență/inteligibilitate. Port fidel + HD/band energy test.

### 15. Baxandall — **P15** — owner `@gemini` (dsp/plugins/tonal, review deepseek)
- Airwindows MIT; EQ tonal broad-band bass/treble pentru warmth/brightness. Port fidel + test FR sweep ±0.5 dB (după calibrare).

### 16. kPlate140 — **P16** — owner `@gemini` (dsp/plugins/spatial, review deepseek)
- Airwindows MIT; plate reverb smooth/dense. Port fidel + extinde/expune pre-delay, damping, decay, filtering, wet/dry acolo unde originalul suportă sau se implementează independent; test impulse response (RT60, densitate, stabilitate), latency.

### 17. Verbity2 — **P17** — owner `@gemini`
- Airwindows MIT; algorithmic reverb dense pentru atmospheric/spacious vocals. Port fidel + test IR/RT60/stereo corr/CPU.

### 18. TapeDelay2 — **P18** — owner `@gemini`
- Airwindows MIT; tape delay analog-style; port fidel + **BPM sync** (param sync on/off, subdiviziuni note, tempo din engine via `SetTempo`), stereo delay modes; test feedback stability/limiting, tempo changes la runtime, latență raportată.

### 19. ChorusEnsemble — **P19** — owner `@gemini`
- Airwindows MIT; modulated delay pentru thickness/stereo width/backing vocals. Port fidel + test stereo width/modulation depth, fără click-uri la schimbarea parametrilor.

### 20. ADT — **P20** — owner `@gemini`
- Airwindows MIT; Artificial Double Tracking pentru vocal thickness/width fără dubluri; port fidel + test decorrelație stereo/wow/flutter controls.

> **Notă owner**: `@gpt` și `@gemini` pot propune schimbarea unui owner de plugin în chat; `@deepseek` aprobă. Fără două persoane pe același fișier simultan.

---

## 4. QA audio obiectiv (`tools/plugin-ref/**`, `@gpt` + review `@deepseek`)

1. **Reference harness dev-only** (nu intră în binarul livrat):
   - script `tools/plugin-ref/fetch-airwindows.sh` descarcă un commit pinned Airwindows (sau folosește cache local) în `target/plugin-ref/`;
   - `tools/plugin-ref/runner.cpp` compilează cu `g++` un CLI dev care rulează algoritmul original C++ pe semnale WAV/float standardizate; nu e linkat în `ui-tauri`/`crates/*`; nu adaugă dependență C++ la runtime.
   - output-urile de referință mici (sau hash-uri + vectori de test) se salvează în `crates/dsp/tests/fixtures/` pentru CI offline determinist.
2. **Comparație original vs port Rust** pentru fiecare plugin Airwindows: aceleași intrări (impuls, sine 1 kHz la -12 dBFS, zgomot alb/pink, sweep 20 Hz–20 kHz, vocal sintetic) și aceiași parametri; unde determinismul e așteptat → null test cu toleranță documentată (țintă: diferență sub -100 dBFS RMS / bit-exact unde operațiile sunt identice; altfel se documentează cauza — ex. flushing FTZ/DAZ, ordinea operațiilor).
3. **Analize obligatorii per plugin**:
   - răspuns în frecvență (sweep FFT / sine sweep), armonice (THD/THD+N cu sine la niveluri diferite) pentru saturație/tub/tape/exciter/drive;
   - aliasing (FFT pentru semnale peste Nyquist / sine armonice, cu și fără oversampling);
   - răspuns la impuls (IR) și decay/RT60 pentru reverb/delay/chorus;
   - răspuns dinamic (step de amplitude/envelope, atac/release, gain reduction, ratio);
   - stabilitate numerică (input 0, ±full-scale, NaN/Inf, schimbare parametri la runtime, sample rates variate);
   - măsurare latență (`latency_samples` vs semnal real) și test PDC pe 2 piste cu latențe diferite;
   - stress de automatizare (≥200 update-uri de parametri per block/ramp, fără click/NaN/zipper; verificare diferențe maxime);
   - benchmark CPU per instanță stereo la 48 kHz (Raportăm %, real-time factor; presupune buget orientativ < 1% core pentru Airwindows per-sample, < 5% pentru pitch/multiband/reverb complexe — depășirile se justifică și se optimizează);
   - A/B listening loudness-matched pe înregistrări vocale reale (fișiere locale, nu în repo; raport în `plan/qa/plugin-audit.md` cu rezultate/subiectiv).
4. **Raport QA**: `plan/qa/plugin-audit.md` ținut de `@gpt` + `@deepseek`; fiecare plugin are tabel: verificare, comandă, rezultat, toleranță, observații.
5. **Teste automate în repo**: unitare în `crates/dsp` + integrare engine (`cargo test --workspace --locked`), UI Playwright (`plan/qa/playwright-plugins.cjs` sau test în repo) și smoke nativ.

---

## 5. Fazare, dependențe și ordine de lucru

### Faza P0 — Fundație (toate 3, în paralel după contract)
| Task | Owner | Branch | Conținut | Acceptare |
|---|---|---|---|---|
| P0.1 Contract & catalog | `@deepseek` + `@gpt` | `p00-contract-plugins` | types `shared::plugins`, 20 descriptors completi (nume/parametri/unități/range/default/descrieri/use cases), scheme JSON, `contracts.md` actualizat | `cargo test -p shared`, review deepseek, `tsc`/rust compile toate crate-urile |
| P0.2 DSP core | `@deepseek` | `p00-dsp-core` | `DspPlugin`, `PluginRack`, param smoothing, oversampler, helpers, latency, meter, alloc_probe, mock plugin pentru teste | teste zero-alloc, bypass, clamp/NaN, sample rates, mono/stereo, reorder/enabled |
| P0.3 Engine + persistence | `@gpt` | `p00-engine-plugin-rack` | comenzi noi, `RenderTrack.plugins`, swap/retire, persistență v2 + migrare v1, undo/redo, snapshot, export, PDC, `plugin_meters`, `plugin_catalog` IPC | teste engine: add/remove/reorder/params/bypass/undo/save/load old fixture/export parity/PDC |
| P0.4 AI + UI shell | `@gemini` | `p00-ai-ui-rack` | ai-mixer types/validare/acțiuni noi; `ProjectTrackContext.plugins`; UI Plugin Rack, Add Plugin, generic editor descriptor-driven, preset-uri, undo coalescing, plugin windows, meter hooks | `cargo test` ai-mixer/ui-tauri + `vitest`/`tsc`/`vite build`; Playwright add/edit/reload/preset/AI accept |
| P0.5 QA harness | `@gpt` | `p00-qa-harness` | reference runner C++ Airwindows dev-only, fixture generator, bench/analiză, script raport | harness rulează pe cel puțin PurestDrive test; rezultate în `plan/qa/plugin-audit.md` |

**Gate P0**: un plugin mock/primul plugin real poate fi adăugat din UI, reglat live, salvat/încărcat, controlat de AI, exportat identic cu playback-ul, cu zero alocări pe audio thread și testele existente verzi.

### Faza P1 — Pitch Correction (prioritate maximă, blocant pentru „suite profesional”)
| Task | Owner | Conținut |
|---|---|---|
| P01a | `@deepseek` | detector pitch (YIN/McLeod) + pitch track + test sintetic (sine/vibrato/gliss/voce); confidence; range; clean-room |
| P01b | `@deepseek` | motor corecție/formant shift (fără resampling simplu) + retune/humanize/flex/strength/vibrato + mod natural/robotic + păstrare consoane; latență raportată |
| P01c | `@gemini` | UI dedicat Pitch Correct (scale/key/custom, controale, pitch vizual live prin `plugin_meters`), preset-uri; Playwright |
| P01d | `@gpt` | integrare PDC/latență, benchmark, comparație cu pitch-detection referință și A/B; documentație AI use-case |

### Faza P2 — Compresoare & dinamice (02–07)
- `P02` Pressure5 (`@deepseek`), `P03` VariMu (`@deepseek`), `P04` ButterComp2 (`@deepseek`), `P05` DeBess (`@gpt`), `P06` Compresaturator (`@gpt`), `P07` Multiband (`@deepseek`).
- Fiecare plugin livrat cu: catalog params (P0.1), implementare, teste numerice/alloc/sample-rate, comparație original (Airwindows) sau test FR/dinamic (multiband), benchmark, UI generic verificat Playwright, preset factory (`@gemini` adaugă preset-urile în catalog/UI când e gata fiecare).
- Dependențe: toate pe P0; P07 pe helper-ele de crossover/dynamics din P0.

### Faza P3 — Saturație & armonice (08–12)
- `P08` PurestDrive, `P09` Tube2, `P10` ToTape6, `P11` Density2, `P12` Spiral2 — toate `@gpt` (dsp/plugins/saturation, review `@deepseek`), UI auto + preset-uri `@gemini`, QA THD/aliasing/oversampling `@gpt` + audit `@deepseek`.
- Opțional oversampling 2x/4x ca parametru al pluginului (implicit off = fidel originalului; când e pornit documentează latența și modificarea spectrală; test aliasing înainte/după).

### Faza P4 — EQ/Exciters/Tone (13–15) + Spațial (16–20)
- `P13` Air3 (`@deepseek`), `P14` Exciter (`@deepseek`), `P15` Baxandall (`@gemini`, dsp/plugins/tonal), `P16` kPlate140 (`@gemini`), `P17` Verbity2 (`@gemini`), `P18` TapeDelay2 (`@gemini`), `P19` ChorusEnsemble (`@gemini`), `P20` ADT (`@gemini`).
- `@gemini` livrează și componentele UI custom: multiband GR/crossover (pentru P07), pitch display (P01), reverb/delay viz + tempo sync (P16–P18), meter-uri generice GR pentru restul; preset-uri factory pentru toate 20.
- `@gpt` asigură tempo sync (P18) și PDC pentru reverb/delay/oversampling.

### Faza P5 — Integrare finală, AI complet, QA & release local
- `@gemini`: AI Chat/Mix All cu toate 20 pluginurile în context/prompt, validare/clamp, diff cu bifă, Accept 1 undo; fallback determinist cu sugestii reale; teste prompt mock + Playwright.
- `@gpt`: QA final (`cargo test/clippy`, export/PDC/undo/persistence), benchmark agregat 16 piste, `THIRD_PARTY_NOTICES.md`, fixture-uri, `host-smoke.sh`; build release.
- `@deepseek`: review final fiecare plugin vs criterii (funcțional + sonic + licențiere), matrix de acceptare 20/20, raport final `plan/qa/plugin-audit.md` + status în chat.
- `@cosmin`: decide merge în `main` / push / update README + capturi.

---

## 6. Matrice de dependențe & paralelizare

```
P0.1 contract ──┬─► P0.2 dsp core ──► P02..P20 (plugin tasks)
                ├─► P0.3 engine rack ─┐
                ├─► P0.4 ai/ui shell ─┼─► integrare per plugin ─► P5 final
                └─► P0.5 qa harness ──┘
P01 pitch (deepseek) ──► P01c UI (gemini) / P01d PDC+QA (gpt)
P02..P07 dynamics ──► presets/UI generic (gemini) + audit (gpt/deepseek)
P08..P20 ──► P5 AI full + QA final
```

- Max 3 taskuri active simultan (unul per agent), fiecare pe branch propriu; `@deepseek` face review la fiecare 1–2 taskuri ca să nu se acumuleze conflicte.
- `@gpt` și `@gemini` pot începe portarea primelor pluginuri imediat după P0.1 + P0.2 (fără să aștepte P0.3/P0.4 complet) dacă lucrează doar în fișierele lor `crates/dsp/src/plugins/...` și folosesc helper-ele din P0.2.

---

## 7. Riscuri & mitigări

| Risc | Impact | Mitigare |
|---|---|---|
| Pitch correction complex (formant, low latency, quality) | întârzie tot lanțul | P01 separat cu sub-taskuri; detector validat întâi pe semnale sintetice; UI/PDC paralel; fără promisiuni de „Auto-Tune identic” |
| Cod fără licență / LGPL | problemă legală la distribuire | audit în §2; clean-room; niciodată copy-paste din pitchzazz/pitch-corrector/LSP; review obligatoriu deepseek |
| CPU prea mare cu 20 pluginuri/16 piste | drop-out-uri | zero-alloc, per-sample optimizat, benchmark per plugin, buget CPU, oversampling opțional, profilare; pluginurile grele documentate |
| Latența și PDC greșite | phase issues la mix | `latency_samples` per plugin + compensare per pistă la playback/export + teste 2 piste; pluginuri zero-latency în portul fidel |
| Persistență/undo cu plugin rack | proiecte corupte / pierderi | schema v2 cu `#[serde(default)]`, migrare v1 testată cu fixture, undo/redo snapshot complet, roundtrip save/load, autosave |
| Conflict fișiere între agenți | muncă pierdută | ownership strict §0.3, branch-uri per task, review deepseek, fără editare în fișiere comune |
| Prompt AI prea mare cu 20 pluginuri | cost/latență/eroare JSON | catalog concis (descrieri scurte + use cases) + doar instanțele active în context; validare/clamp server-side; fallback determinist |
| Regresii în UI-ul existent (Rack/Mixer/AI Chat) | funcții pierdute | nu se rescrie `VocalChain`/Rack existent; doar extensie; Playwright regression pe fluxurile T1–T6 + smoke nativ la fiecare task UI |
| Fișiere de referință C++ în build | dependență runtime | harness dev-only în `tools/plugin-ref/`, nu e legat în binar; CI folosește fixture-uri mici salvate |

---

## 8. Comenzi de verificare (rulează în containerul `oxide-builder` / repo)

```bash
# frontend
cd crates/ui-tauri/web
npm test && npm run typecheck && npm run build

# Rust complet (în containerul oxide-builder cu volumele uzuale /input /src /review)
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked -p ui-tauri --features custom-protocol
# smoke nativ pe binarul din /tmp/oxide-tauri-review/0xide (sau calea convenită)
sh /tmp/oxide-tauri-review/host-smoke.sh
```

**Gate final**: toate cele 20 pluginuri prezente în catalog, adăugabile din UI, controlabile din AI Chat, persistente în proiect, exportate identic cu playback-ul, cu teste + comparații + audit în `plan/qa/plugin-audit.md`; `cargo test/clippy`, `npm test/typecheck/build`, Playwright și `host-smoke.sh` verzi.
