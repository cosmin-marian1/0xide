# QA — Split / Drag clipuri (FL-style)

Contract: `ClipId(pub u64)`, `SplitClip { track, clip, at_sec }`, `MoveClip { clip, target_track, start_sec }`, `track_clips(TrackId) -> Vec<ClipPreview>`. Poziții în secunde la rata proiectului; suprapunerile se însumează înainte de lanțul DSP al pistei.

## 1. Split fără schimbare de sunet

- [ ] [deepseek/gpt] Referință: încarcă WAV (și MP3) pe o pistă, exportă `ref.wav`; apoi `SplitClip` la 50% din durată și exportă `split.wav`. Diferență maximă eșantion-cu-eșantion = 0 (sau < -120 dBFS dacă sursa MP3 e decodată diferit). Fără click la graniță.
- [ ] [deepseek/gpt] Lanț activ (Comp + EQ + Sat + Reverb/Delay send, bypass off): split-ul nu resetează starea `VocalChain` (envelope/smoothing/tail). Exportul după split trebuie identic cu referința pre-split (diferență 0); verifică și meter-ul `comp_gr_db` continuitate.
- [ ] [deepseek/gpt] `track_clips` întoarce 2 clipuri cu `id` stabil, `start_sec` 0 și `t_split`, `dur_sec` exacte, `peaks` corespunzătoare; suma duratelor = durata originală. Sursa audio rămâne aceeași (non-distructiv).
- [ ] [deepseek/gpt] Cazuri limită: split la 0, la durată, în afara intervalului, pe clip inexistent, cu `at_sec` non-finit ori negativ → eroare clară, fără modificarea clipurilor; split la un cadru exact, clip foarte scurt (1 frame).

## 2. Suprapunere pe aceeași pistă

- [ ] [deepseek/gpt] Două bucăți pe același track suprapuse 0.25 s: semnalul pe zona comună = suma liniară a surselor (verificat pe sinusuri cu faze cunoscute), fără dublare DSP (lanțul pistei se aplică o singură dată pe suma respectivă). Meter/export reflectă suma.
- [ ] [deepseek/gpt] Suprapunere identică (același clip mișcat peste el): nu se dublează `ClipId`, `track_clips` nu conține duplicate; ordinea clipurilor nu afectează suma.
- [ ] [deepseek/gpt] Sumă care depășește ±1.0: mixer-ul limitează la ±1.0 fără panică/NaN; limiter-ul pistei se aplică după sumă.

## 3. Drag între piste

- [ ] [deepseek/gpt] Split pe Vocal (TrackId 1, lanț vocal activ), `MoveClip` a doua bucată pe Audio (TrackId 0) la 0.5 s: `track_clips(1)` nu mai conține bucata, `track_clips(0)` o conține cu start 0.5; `clip_waveform`/preview se actualizează; sursa nu e pitch-shiftată sau alterată.
- [ ] [deepseek/gpt] Bucata mutată pe altă pistă primește DSP-ul, gain-ul, mute/solo și sends-urile pistei țintă (nu cele ale pistei sursă); metere văzute pe pista țintă. Drag înapoi restaurează comportamentul.
- [ ] [deepseek/gpt] Drag pe `TrackId` inexistent, la `start_sec` negativ, pe pistă înregistrată în curs → eroare; clipul rămâne atomic neatins. Drag până la capătul timeline-ului: durata totală se extinde corect.
- [ ] [deepseek/gpt] UI: `Trim`/`Split` taie la linia verde; ambele bucăți se văd pe timeline și se pot trage liber pe altă pistă; `Cut Sel`/`Clear` nu lasă clipuri orfane.

## 4. Export și redare

- [ ] [deepseek/gpt] Export după split + suprapunere + drag = același audio ca redarea real-time (compară buffer-ul render-uit cu WAV exportat, max diff 0/−120 dBFS). `ffprobe` validează WAV-ul.
- [ ] [deepseek/gpt] Lungime export = capătul cel mai târziu al clipului mutat/suprapus + tail-ul reverb/delay existent; niciun clip nu e trunchiat; `playhead`/`clip_duration`/`initial_seek` actualizate după edit.
- [ ] [deepseek/gpt] Surse cu rate diferite (44.1 kHz și 48 kHz) pe același timeline: pozițiile în secunde rămân corecte, resample la rata fixă de proiect, exportul nu driftează.
- [ ] [deepseek/gpt] Seek + Play după edit: redarea pornește corect din mijlocul bucății mutate; Stop/Play repetat nu lasă stare DSP orfană.
- [ ] [deepseek/gpt] Zero-alocare în callback după split/move (test bloc 4096 + `clippy -D warnings`); `cargo test --workspace` verde.

## 5. Regresii

- [ ] [deepseek/gpt] Căutarea Project Files (`tego calderon cosa buena`), afișarea și decodarea MP3 rămân funcționale.
- [ ] [deepseek/gpt] Înregistrare pe pistă cu clipuri existente: comportament definit (clip nou la playhead sau eroare), fără suprascriere silențioasă.
