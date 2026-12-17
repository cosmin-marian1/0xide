# Paritate egui → Tauri (raport T1)

Raport întocmit înainte de ștergerea `crates/ui` (UI-ul legacy egui). Lista conține
capabilități/ comportamente care existau în egui și lipsesc sau diferă în UI-ul activ
Tauri (`crates/ui-tauri/web` + bridge-ul Rust). **Nu au fost implementate** — doar
raportate, conform task-ului T1.

## Transport
- **Play/Stop**: egui trimitea `Play` / `Stop` separat; Tauri pornește cu `Seek` la
  începutul selecției și face loop pe selecție când există una.
- **Input monitoring**: egui afișa un avertisment lângă toggle; Tauri are toggle-ul,
  fără text de avertizare.
- **Record**: egui cerea pistă `Vocal` selectată; Tauri folosește arm per pistă
  (buton roșu) + `●T{id}` și înregistrează pe orice pistă.
- **Export WAV**: egui avea câmp editabil de path; Tauri folosește dialog nativ Save.

## Playlist
- **Follow playhead** (toggle + auto-scroll în timpul redării) — lipsește în Tauri.
- **Redenumire pistă inline** (dublu-click + Enter/Esc) — lipsește.
- **Toggle tip pistă AUD/VOC** — lipsește din UI (comanda `SetTrackKind` există în
  bridge; Tauri creează piste noi ca `Vocal`).
- **Gain dB + M/S + metru stereo inline în header-ul pistei** — în egui erau direct în
  Playlist; în Tauri gain/M/S/sends sunt doar în Mixer, iar metrul e combinat mono.
- **Trim la selecție** — egui `Trim Sel` (`SetClipTrim(tid,a,b)` pe intervalul selectat);
  Tauri are trim fix ±0.25 s pe clip + `Select`/`Cut`/`Split`/`Delete`.
- **Alt+drag pentru a ocoli snap-ul** — lipsește; Tauri aplice snap la drop când Snap e activ.
- **Drag & drop fișiere din OS pe pistă** — lipsește; Tauri acceptă drag doar din Browser-ul intern.
- **Limită `MAX_TRACKS` + tooltip disabled** —egui oprea adăugarea la 16; Tauri nu are cap în UI.
- **Pistă nouă**: egui adăuga `Audio`; Tauri adaugă `Vocal`.
- Tauri are în plus: selecție pe interval cu snap, loop pe selecție, toolbar
  Cut/Split/Delete, ștergere pistă.

## Rack / FX
- **Dock resizable / ascunde Rack + tab Chain/Mixer** — egui avea panou redimensionabil
  și ascunde; Tauri are înălțime fixă (`min(42vh, 392px)`) și afișează chain + mixer
  simultan (fără tab separat).
- **Istoric rolling spectrogram heatmap în EQ** — egui randa istoricul spectrului în
  spatele curbei EQ; Tauri afișează spectrul FFT live + curba de răspuns, fără istoric.
- Egui avea popup-uri plugin multiple pe `(track, device)`; Tauri are ferestre plutitoare
  in-app echivalente (+ drag, Add/Delete/Replace, apply reset per plugin); mai există
  cod nefolosit de fereastră nativă Tauri (`PluginWindow.tsx`, `open_plugin_window`).

## Mixer
- **Metru stereo L/R explicit per canal** — egui avea bare L/R; Tauri Mixer are o singură
  bară combinată `max(peak_l, peak_r)` (Transport-ul are metru stereo pe max piste).
- Egui: fader vertical + numere R/D direct pe canal; Tauri: sliders orizontale cu
  valori dB/% și VU.

## Browser / Files
- **New folder (+Dir)** — lipsește în Tauri.
- **Reveal în file manager (xdg-open)** — lipsește.
- **Input direct de path / buton Open** — lipsește; Tauri folosește doar folder picker.
- **Navigare `..` și subdirectoare** — lipsește; Tauri listează doar fișiere din folderul ales.
- **Buton Reload folder** — lipsește.
- **Căutare normalizată diacritice + multi-token** — egui normaliza; Tauri face doar substring lowercase.
- **Click simplu = load vs dublu-click + heuristică „beat”** — differit; Tauri: dublu-click,
  numele cu „beat” merge în `LoadBeat`, restul `LoadClip`.
- **Import**: egui trimitea `LoadBeat` pe `TrackId(0)`; Tauri trimite mereu `LoadClip` din dialog.
- Tauri are în plus: buton Preview audio, drag din browser în Playlist, Import dialog.

## AI Engineer
- **Câmp Base URL** — egui permitea editarea; Tauri trimite `base_url: null`.
- **Preset prompt chips** (trap/pop/podcast) — lipsesc.
- **Auto-apply imediat** — egui aplica răspunsul direct; Tauri afișează diff cu Accept/Reject.
- **Fallback offline pe eroare** — egui folosea `AiMixer::fallback`; Tauri propagă eroarea
  din `ai_mix` (fallback-ul există doar când backend-ul e apelat fără provider/config).
- Tauri are în plus: raport analiză + diff de parametri + clamping înainte de Accept.

## Shortcuts / UI / Theme
- **Ctrl+S / Ctrl+O** — lipsesc în Tauri (doar File menu).
- **Ctrl+Y** ca redo — lipsește (Tauri: doar Ctrl+Shift+Z).
- **Backspace** ca delete — lipsește (Tauri: doar Delete).
- **Esc** — egui închidea AI drawer + browser; Tauri închide dialoguri/curăță selecția/oprește.
- **Meniu complet File/Edit/Track/View/Help** — în Tauri Edit/Track/View sunt butoane
  simple (unele comenzi mutare în paletă/butoane); lipsește **About 0xide**.
- Egui avea temă fixă lilac; Tauri are 5 teme persistente + command palette + Saturn ASCII.

## Persistență / Engine
- **Banner recuperare la pornire (Restore/Dismiss)** — lipsește în UI: comenzile Rust/IPC
  (`recovery_available`, `restore_recovery`, `dismiss_recovery`) există, dar `App.tsx`
  nu le mai folosește (bannerul a fost scos la cerere); autosave-ul la 60 s există în Tauri.
- Egui salva autosave în cwd (`0xide-autosave.0x`) vs Tauri în app local data (`recovery/session.0x`).
- Egui meniul Edit avea Undo/Redo explicit; Tauri Edit e shortcut Undo (Redo în paletă).
- Egui `ascii_viz.rs` (Planet/Spectrum/Off) exista dar nu era randat nicăieri; Tauri are
  `SaturnVisualizer` activ (și un `AsciiCanvas` nefolosit).
- Bridge-ul Tauri acoperă toate comenzile folosite de egui; singura funcționalitate
  lipsă majoră legată de bridge este bannerul de recuperare de mai sus.
