# AGENTS.md — 0xide

La începutul fiecărei conversații în acest repo, înainte de prima sarcină, citește:

1. `plan/RULES.md` — regulile de lucru, proprietarii de fișiere (anti-conflict), workflow-ul git și protocolul din `groupchat 0xide`.
2. `plan/PLAN.md` — task-urile active, proprietarul fiecărui task și comenzile de verificare.
3. `plan/fise/contracts.md` — contractele comune (`shared` types + schema JSON pentru AI Engineer). Nu le modifica fără acord în chat.

## Skill-uri globale (`~/.agents/skills/`)
- **Toți agenții**: aplică regulile de stil, concizie și economie de tokeni din `~/.agents/skills/ai-setup/SKILL.md`.
- **UI / Frontend (`gemini`)**: înainte de orice ecran, componentă sau audit vizual, citește:
  - `~/.agents/skills/saas-ui-system/SKILL.md`
  - `~/.agents/skills/ui-art-direction/SKILL.md`
