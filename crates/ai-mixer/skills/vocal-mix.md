# Skill: Vocal mixing (0xide Plugin Suite)

Use this skill for vocal tracks: lead vocals, rap/trap vocals, pop vocals, backing vocals and
spoken word/podcast. Apply it together with the catalog and mix recipes (those define exact kinds
and parameter keys). Keep the vocal intelligible and emotionally forward.

## Chain order (starting point)

1. Pitch correction (`Pitch Correct`, kind 100) only when the vocal is actually off-key.
2. Clean-up / de-esser (`DeBess`, kind 104) for sibilance and harsh "ess"/"shh" before compression.
3. Tone EQ (`Baxandall` 114, `Air3` 112, `Exciter` 113) — subtract first, add presence/air gently.
4. Dynamics: primary compressor (`Pressure5` 101 or `ButterComp2` 103), optional second gentle
   stage (`Compresaturator` 105 or `VariMu` 102) for leveling or character.
5. Saturation/character (`PurestDrive` 107, `Tube2` 108, `ToTape6` 109, `Density2` 110,
   `Spiral2` 111) — modest drive unless the genre wants grit.
6. Space: `kPlate140` (115) or `Verbity2` (116), optional rhythmic `TapeDelay2` (117) for throws.
7. Width on doubles/backing only: `ADT` (119) or `ChorusEnsemble` (118).

Keep 3-7 plugins per track. Do not stack duplicates of the same kind on one track; edit the
existing instance with `set_plugin_params` instead. Always check `track.plugins` in project state.

## Vocal type starting points

- **Pop / clean**: smooth, warm, controlled. DeBess light -> ButterComp2 -> VariMu -> Tube2 ->
  kPlate140/Verbity2 (mix ~25%). Brightness from Air3/Exciter only if dull.
- **Rap / trap**: upfront, dense, aggressive. DeBess stronger -> Pressure5 -> Compresaturator ->
  Spiral2 -> ADT (width, moderate mix) -> TapeDelay2 short throw (mix ~22%). Cut low-mid mud and
  control sibilance before adding density.
- **Backing / doubles**: less low end and more air than lead; gentle de-ess, moderate compression,
  width via ADT/ChorusEnsemble, reverb slightly higher mix; keep them lower in level than lead.
- **Podcast / spoken word**: intelligibility first. DeBess -> ButterComp2 -> gentle MultibandComp ->
  Exciter -> Baxandall. Avoid heavy saturation, long reverb or wide modulation. High-pass rumble
  below the voice fundamental, not into the body.

## Problem-specific moves

- Sibilant/harsh: DeBess (intense ~65-80, sharp ~45-60) before multiband/limiting; optionally
  MultibandComp high band around 5-9 kHz with moderate ratio.
- Uneven or quiet words: Pressure5 or ButterComp2 with moderate compression; if peaky, add
  Compresaturator or VariMu as a second light stage rather than crushing with one.
- Boomy / muddy: Baxandall bass cut around 100-200 Hz or MultibandComp low band; check HPF is not
  too low and reduce room reverb low cut issues.
- Thin / dull: reduce HPF cutoff, add small Baxandall bass, Air3/Exciter for 8-16 kHz air; do not
  over-boost presence (2-5 kHz) which quickly becomes harsh.
- Needs space: short plate/room (kPlate140/Verbity2 mix ~20-30%, pre-delay ~10-20 ms) with
  low/high cuts so tail does not mask consonants.
- Needs width: ADT or ChorusEnsemble on doubles/backgrounds with moderate mix; keep lead centered.
- Pitch issues: `Pitch Correct` with retune/humanize set to taste; avoid hard robotic settings on
  expressive vocals unless requested.

## Rules of thumb

- De-ess before compression so the compressor does not react to sibilance.
- High-pass non-vocal tracks before boosting vocal presence; carve space in competing instruments
  at 2-4 kHz instead of only boosting the vocal.
- Gain staging: keep plugin outputs near unity while setting thresholds; watch output/makeup fields.
- A vocal that sounds good solo but disappears in the mix is usually a level/masking issue.
- Never invent parameter values outside the catalog ranges; use named param objects and concrete
  musical values (no dry_wet/mix = 0 unless bypass is intended).
