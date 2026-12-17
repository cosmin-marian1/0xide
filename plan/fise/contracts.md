# Contracte comune — 0xide (`crates/shared`)

> Aceste tipuri sunt sursa unică de adevăr între `audio-engine`, `dsp`, `ai-mixer` și `ui-tauri`.
> **Nu schimba semnăturile fără acord în chat (`@all`).**

## 1. `VocalChainParams` (trimis de `ai-mixer` și `ui-tauri` către `dsp`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqBand {
    pub freq_hz: f32,   // clamp: 20.0 ..= 20_000.0
    pub gain_db: f32,   // clamp: -18.0 ..= 18.0
    pub q: f32,         // clamp: 0.3 ..= 12.0
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VocalChainParams {
    pub bypass: bool,
    pub hpf_hz: f32,              // clamp: 20.0 ..= 250.0
    pub gate_thresh_db: f32,      // clamp: -80.0 ..= -10.0
    pub eq_bands: [EqBand; 6],
    pub deess_freq_hz: f32,       // clamp: 4_000.0 ..= 10_000.0
    pub deess_thresh_db: f32,     // clamp: -40.0 ..= 0.0
    pub comp_thresh_db: f32,      // clamp: -48.0 ..= 0.0
    pub comp_ratio: f32,          // clamp: 1.0 ..= 12.0
    pub comp_attack_ms: f32,      // clamp: 1.0 ..= 100.0
    pub comp_release_ms: f32,     // clamp: 20.0 ..= 500.0
    pub comp_makeup_db: f32,      // clamp: -6.0 ..= 18.0
    pub sat_drive: f32,           // clamp: 0.0 ..= 1.0
    pub sat_mix: f32,             // clamp: 0.0 ..= 1.0
    pub limiter_ceiling_db: f32,  // clamp: -6.0 ..= -0.1
}
```

## 2. `AudioAnalysisReport` (produs de `dsp::analyzer`, consumat de `ai-mixer`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub duration_sec: f32,
    pub integrated_lufs: f32,
    pub true_peak_db: f32,
    pub rms_db: f32,
    pub crest_factor_db: f32,
    pub noise_floor_db: f32,
    // Energie medie relativă pe benzi (dB):
    pub band_sub_db: f32,       // 20–80 Hz
    pub band_mud_db: f32,       // 180–400 Hz
    pub band_boxy_db: f32,      // 400–900 Hz
    pub band_presence_db: f32,  // 2–5 kHz
    pub band_sibilance_db: f32, // 5–9 kHz
    pub band_air_db: f32,       // 10–16 kHz
}
```

## 3. `EngineCommand` & `MeterSnapshot` (UI ↔ Audio Engine, lock-free)
- `EngineCommand`: `Play`, `Stop`, `StartRecord`, `StopRecord`, `LoadBeat(PathBuf)`, `UpdateVocalParams(VocalChainParams)`, `SetBeatGainDb(f32)`, `SetVocalGainDb(f32)`, `ExportWav(PathBuf)`.
- V0.2: `TrackId(pub u32)` este un ID stabil, serializat ca număr JSON. ID-urile 0 și 1 identifică Beat și Vocal. ID-ul unui track rămâne același când alt track este șters.
- `AddTrack { id: TrackId, name: String, kind: TrackKind }`, `RemoveTrack(TrackId)`, `LoadClip(TrackId, PathBuf)`, `SetTrackEnabled(TrackId, bool)`, `SetTrackName(TrackId, String)` (nume 1..=64 caractere, trim), `SetTrackGainDb(TrackId, f32)`, `SetTrackMute(TrackId, bool)`, `SetTrackSolo(TrackId, bool)` și `SetTrackParams(TrackId, VocalChainParams)`. Comenzile V0.1 pentru Beat și Vocal rămân disponibile.
- `MeterSnapshot` este `Copy` și are `Default` neutru. `tracks: [TrackMeter; MAX_TRACKS]` conține `track_count` intrări valide, identificate prin `TrackMeter.id`. Fiecare intrare are `peak_l`, `peak_r` și `peak_hold`. `MAX_TRACKS` este 16. `recording_truncated` rămâne pentru compatibilitate (nu mai există limită de durată), iar `recording_error` semnalează că stream-ul de captură spre disc a fost oprit (buffer plin / eroare scriere) — UI-ul afișează eroarea. Câmpurile V0.1 rămân disponibile.
- `Engine::live_waveform()` citește `Option<WaveformPeaks>` dintr-un triple buffer separat. `peaks[..len]` conține maxime absolute pentru captură, până la 2048 de valori. `frames_per_peak`, `frame_count` și `sample_rate` poziționează forma de undă pe axa timpului. `done` marchează finalul capturii, inclusiv trunchierea.

- `TrackKind` are variantele `Audio` și `Vocal`. `SetTrackKind(TrackId, TrackKind)` schimbă tipul pistei și păstrează setările de mix. `StartTrackRecord(TrackId)` înregistrează pe pista specificată (Audio sau Vocal). Capturile sunt succesive, iar fiecare pistă păstrează propria captură. `StartRecord` folosește pista Vocal implicită, ID 1.
- `SetInputMonitoring(bool)` controlează dacă microfonul intră în ieșirea audio în timpul capturii. Implicit este oprit. Captura rămâne disponibilă pentru redare și export.

- `Seek(f32)` mută cursorul la secunda de proiect indicată, în limitele duratei audio. În timpul capturii comanda este respinsă.
- Captura audio curge prin ring buffer lock-free către un fir scriitor care salvează WAV temporar pe disc; nu mai există `MAX_RECORD_SECONDS`/prealocare de 120 s. Dacă discul nu ține pasul, `recording_error` devine true, captura se oprește și UI-ul afișează eroarea.
- `ClearClip(TrackId)` golește clipul și păstrează pista. `SetClipTrim(TrackId, f32, f32)` restrânge porțiunea vizibilă păstrând eșantioanele sursă. `DeleteClipRange(TrackId, f32, f32)` elimină selecția și lipește capetele. Intervalele folosesc secunde relative la clipul vizibil.
- `Engine::clip_waveform(TrackId)` întoarce durata și maximele absolute ale clipului vizibil. `Engine::live_spectrum()` întoarce 64 de benzi logaritmice normalizate pentru ieșirea master. FFT rulează pe firul apelant.

- `ClipId(pub u64)` identifică un clip în sesiune, inclusiv după mutare. `SplitClip { track, clip, at_sec }` împarte clipul la o poziție absolută pe timeline. Bucata din stânga păstrează ID-ul, iar cea din dreapta primește un ID nou.
- `MoveClip { clip, target_track, start_sec }` mută clipul la o poziție absolută pe pista țintă. Fragmentele suprapuse se însumează înainte de efectele pistei.
- `Engine::track_clips(TrackId) -> Vec<ClipPreview>` expune `id`, `start_sec`, `dur_sec`, `peaks` și `name`. `ClearClip` golește pista, iar editările de interval existente se aplică unei piste cu un singur clip.

- F0.3: `Engine::project_snapshot()` expune tempo-ul și pistele cu setările de mix și ID-urile clipurilor. Pozițiile și duratele clipurilor sunt în secunde. Formele de undă se citesc prin `track_clips`.
- `SetTempo(f32)` validează un BPM finit între 40 și 240 inclusiv. Tempo-ul implicit este 128 BPM. Comanda actualizează grila fără să mute clipurile audio.

## Changelog

- T1: `crates/ui` (egui) eliminat; UI activ doar `crates/ui-tauri`.
- T3: `MeterSnapshot.recording_error` + captură streaming pe disc fără limită de 120 s; `StartTrackRecord` acceptă orice tip de pistă.

- `SetTrackSend(TrackId, AuxBus, f32)` setează nivelul liniar al unui send post-fader către `AuxBus::Reverb` sau `AuxBus::Delay`. Nivelul pornește de la 0, se limitează la `0..=1` și trebuie să fie finit. Returul stereo conține doar semnalul procesat și intră în master la playback și export.

- V0.2 C1/C3: monitorizare de intrare implicit oprită și captură pe pista Vocal aleasă.
- V0.2 #1 și #1b: ID-uri stabile, comenzi de editare per track și metere fixe.
- V0.2 #2 și #3: mix și export multitrack, plus waveform live dintr-un buffer separat.
- V0.2 QA: `SetTrackOrder(TrackId, [u8; 5])` acceptă o permutare a ID-urilor HPF=0, Gate=1, EQ=2, De-esser=3, Comp=4. `SetTrackDeviceEnabled(TrackId, [bool; 7])` folosește aceleași ID-uri, plus Saturation=5 și Limiter=6. Ordinea și activarea se aplică pentru redare și export.

## 4. Contract AI Engineer (`ai-mixer` ↔ UI)

```rust
pub struct AiEngineerRequest {
    pub provider: Provider,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model: String,
    pub user_prompt: String,
    pub current_params: VocalChainParams,
    pub analysis: AudioAnalysisReport,
}

pub struct AiEngineerResponse {
    pub suggested_params: VocalChainParams,
    pub explanation: String,
}

pub enum Provider {
    Ollama,
    OpenAiCompatible,
}
```

- F0.4: `Undo` și `Redo` restaurează editări ale proiectului. Comenzile de transport și monitorizare rămân independente.


## 5. Contract AI Chat (`shared::ai` ↔ `ai-mixer` ↔ UI)

- `AiChatRequest { provider, base_url, api_key, model, messages: Vec<AiChatMessage>, project: ProjectContext }`, unde `AiChatMessage { role: ChatRole (user/assistant), content }` și `ProjectContext { bpm, tracks: Vec<ProjectTrackContext> }`.
- `ProjectTrackContext` conține toate valorile editabile ale pistei (`id`, `name`, `kind`, `enabled`, `mute`, `solo`, `gain_db`, `reverb_send`, `delay_send`, `params`, `order`, `device_enabled`), clipurile (`id`, `name`, `start_sec`, `dur_sec`) și opțional `analysis: AudioAnalysisReport` (cache în UI după conținutul clipurilor). Cheia API nu este trimisă niciodată modelului.
- `AiChatResponse { reply, actions: Vec<ChatAction>, rejected: Vec<String> }`. Modelul întoarce JSON `{ "reply", "actions" }`; `ChatAction` este enum-ul `#[serde(tag = "op", rename_all = "snake_case")]` cu: `set_bpm`, `add_track`, `remove_track`, `set_track_name`, `set_track_kind`, `set_track_enabled`, `set_track_mute`, `set_track_solo`, `set_track_gain_db`, `set_track_send`, `set_chain_params` (patch `ChainParamsPatch`), `set_eq_band`, `set_order`, `set_device_enabled`, `load_clip`, `clear_clip`, `split_clip`, `move_clip`, `trim_clip`, `delete_clip_range`.
- `ai-mixer::AiMixer::validate_chat_actions` validează/clamp-ează fiecare acțiune înainte de a ajunge în engine (track/clip existent, BPM 40..240, gain -60..12 dB, sends 0..1, parametrii chain/EQ în limitele din `VocalChainParams::clamped`, ordine permutare 0..4, 7 flag-uri device, intervale clip finite). Acțiunile invalide sunt raportate în `rejected`, nu aplicate.
- UI-ul (`crates/ui-tauri/web/src/lib/aiChat.ts`) transformă acțiunile în `EngineCommand`-uri și le trimite în `BeginUndoGroup`/`EndUndoGroup` (un singur pas de undo); `AddTrack` primește următorul ID liber. Istoricul chatului și starea panoului se păstrează în `localStorage` (`0xide-ai-chat-v1`, `0xide-ai-open`).
- `suggest_mix` apelează acum efectiv modelul (fallback determinist doar fără cheie API pentru `OpenAiCompatible`); erorile HTTP/JSON sunt întoarse către UI, nu ascunse.
## 5. Plugin Rack dinamic (P0.1)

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
