# Reguli pentru agenți — 0xide

## 1. Echipa și rolurile (proprietate strictă pe fișiere)
Fiecare agent atinge **DOAR** crate-urile/fișierele lui. Dacă ai nevoie de o schimbare în crate-ul altuia, ceri în chat cu `@<agent>`.

| Agent | CLI / Model | Crate-uri & fișiere proprii | Responsabilitate |
|---|---|---|---|
| **gpt** | `codex` | `Cargo.toml` (workspace), `crates/shared/**`, `crates/audio-engine/**`, `plan/fise/contracts.md` | Contracte, audio engine (`cpal`, lock-free graph, record/export), integrare/review |
| **deepseek** | `opencode` (`deepseek-v4.1-flash`) | `crates/dsp/**` | Plugin-uri stock DSP (EQ, Comp, De-Esser, Gate, Sat, Reverb, Delay, Limiter), analyzer FFT/LUFS, teste numerice |
| **gemini** | `agy` | `crates/ai-mixer/**`, `crates/ui-tauri/web/**` | Client AI Engineer (OpenAI-compatible / Ollama + clamping), UI (Tauri v2 + React/TypeScript) |

> **Cosmin (omul)** decide arhitectura, aprobă schimbările de contract și face merge în `main` (sau desemnează explicit un agent integrator în chat).

## 2. Reguli anti-conflict (Git)
1. Înainte de orice task: `git checkout main && git pull` (dacă există remote) și creezi branch `t<N>-<slug>` (ex. `t2-dsp-eq`).
2. **Nu faci commit direct pe `main`** și **nu faci force-push**.
3. Atingi doar fișierele listate în task-ul tău din `plan/PLAN.md`.
4. Nu modifici `crates/shared/**` sau `plan/fise/contracts.md` fără acord explicit în chat.
5. Înainte să raportezi gata, rulezi comanda de verificare din task (`cargo test -p ...`, `cargo clippy -p ...`). Fără verde, nu e gata.
6. Bifezi `[x]` în `plan/PLAN.md` doar după verificare trecută.

## 3. Reguli tehnice obligatorii (Rust Audio)
- **Zero alocări / zero lock-uri pe audio thread**: în callback-ul audio nu intră `Vec::push`, `String`, `Box::new`, `Mutex::lock`, `println!`, I/O. Comunicare doar prin `rtrb` / `triple_buffer` / atomics.
- **Clamping obligatoriu pe output AI**: orice parametru venit din API/Ollama trece prin `clamp()` în `ai-mixer` înainte să ajungă în DSP (protecție difuzoare/urechi).
- **Teste deterministe pe DSP**: fiecare efect DSP are test unitar numeric (ex. sinus 1 kHz, impuls, limiter ceiling).
- **Zero secrete în git**: API keys doar din env (`OXIDE_AI_API_KEY`, `OXIDE_AI_BASE_URL`) sau config local ignorat de `.gitignore`.

## 4. Protocol `groupchat` (camera `0xide`)
- Răspunzi **DOAR** la mențiune (`@gpt`, `@deepseek`, `@gemini`, `@all`), la întrebări directe sau când aduci un fapt/cod nou.
- Maxim **2–3 rânduri** per mesaj. Fără blocuri lungi de cod sau loguri în chat (pune-le în `plan/qa/` și dă calea).
- `ping` → `pong` + starea ta, un rând.
- La început de task: `#<N> start (branch t<N>-<slug>)`.
- La final de task: `#<N> gata — <verificare trecută>` sau `#<N> blocat — <motiv concret>`.
- După fiecare `chat_post`, apelezi imediat `chat_wait`.

## 5. Skill-uri UI (obligatoriu pentru `gemini`)
La orice task care atinge `crates/ui-tauri/web/**`, `gemini` citește și aplică:
- `~/.agents/skills/saas-ui-system/SKILL.md`
- `~/.agents/skills/ui-art-direction/SKILL.md`
