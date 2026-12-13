# QA & Bugs — 0xide

Format: `- [ ] [owner] Descriere scurtă — pași de reproducere — verificare.`

## #7 — Integrare V0.1

- [x] [gpt] WAV sintetic încărcat din UI, captură prin dispozitiv ALSA virtual, analiză din datele capturate, aplicare parametri și export din UI.
- [x] [gpt] Endpoint HTTP local compatibil OpenAI: `POST /v1/chat/completions` cu raportul capturii, răspuns aplicat în UI. Fallback-ul fără cheie a aplicat parametri derivați din același raport.
- [x] [gpt] A/B schimbă rezultatul exportului. `ffprobe` a validat PCM 24-bit stereo, 44.1 kHz, 2 s. Vârful măsurat cu `ffmpeg` a fost de −7.6 dBFS pentru fallback procesat și −12.2 dBFS cu bypass.
- [x] [gpt] `cargo test --workspace --locked` și `cargo clippy --workspace --locked -- -D warnings` au trecut.
- [ ] [gpt] Verificare auditivă pe dispozitive fizice: microfon, metere reactive, latență, click-uri și drop-out-uri în redare și la A/B.
- [ ] [gpt] Test cu un furnizor AI real configurat.
