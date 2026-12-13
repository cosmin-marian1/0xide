# 0xide — Planning & Documentație Agenți

**0xide** este un DAW open-source scris în Rust, cu plugin-uri stock de mix/master incluse by default și un **Inginer de Sunet AI** integrat prin API (OpenAI-compatible / Ollama local) care analizează audio-ul și reglează parametri DSP editabili în timp real.

## Structura `plan/`
- `RULES.md` — reguli anti-conflict, ownership pe crate-uri, git workflow, protocol `groupchat`.
- `PLAN.md` — roadmap pe valuri (`W0` → `W3`), task-uri numerotate (`#1`, `#2`, ...), proprietari și verificări.
- `fise/contracts.md` — contractele comune între crate-uri (`shared`) și schema JSON a Inginerului AI.
- `qa/bugs.md` — probleme găsite la QA, fiecare cu owner.
- `ARCHIVE/` — planuri vechi închise.

## Pornire rapidă groupchat local
```bash
cd /home/cosmin/Desktop/Projects/0xide
groupchat 0xide
```
Agenți activi default: `deepseek` (opencode), `gpt` (codex), `gemini` (agy).
