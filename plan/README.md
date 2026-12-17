# 0xide — Planning & Documentație Agenți

**0xide** este un DAW open-source scris în Rust, cu plugin-uri stock de mix/master incluse by default și un **Inginer de Sunet AI** integrat prin API (OpenAI-compatible / Ollama local) care analizează audio-ul și reglează parametri DSP editabili în timp real.

## Structura `plan/`
- `RULES.md` — reguli anti-conflict, ownership pe crate-uri, git workflow, protocol `groupchat`.
- `PLAN.md` — roadmap pe faze (`F0` → `F7`), priorități `P0/P1/P2`, releases `0.2` → `1.0`, proprietari și verificări.
- `PLAN_PORTARE_PLUGINS.md` — planul de portare a celor 20 de pluginuri vocale (arhitectură, roluri, faze, QA, licențe).
- `fise/contracts.md` — contractele comune între crate-uri (`shared`) și schema JSON a Inginerului AI.
- `qa/bugs.md` — probleme găsite la QA, fiecare cu owner.

## Pornire rapidă groupchat local
```bash
cd /home/cosmin/Desktop/Projects/0xide
groupchat 0xide
```
Agenți activi default: `deepseek` (opencode), `gpt` (codex), `gemini` (agy).
