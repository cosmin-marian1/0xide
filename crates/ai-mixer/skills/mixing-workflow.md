# Skill: Mixing workflow and troubleshooting

> Adapted from `mixing-feedback` in https://github.com/Vocaler-AI/music-skills (MIT, Copyright (c) 2026 Vocaler),
> rewritten for the 0xide DAW and 0xide Plugin Suite. The catalog and mix recipes in the other system
> messages always take precedence for exact plugin kinds, parameter keys and starter values.

Use this skill whenever the user asks for mix feedback, a full mix, or names a symptom such as
muddy, harsh, thin, boomy, quiet, buried vocal, wide/narrow, pumping, lifeless.

## Method

1. Translate the complaint into a technical cause before choosing tools.
2. Work in a fixed order: balance (faders) -> low end -> lead vocal -> EQ/tonal shaping ->
   dynamics -> saturation/character -> space (reverb/delay) -> stereo width -> loudness.
3. Make the smallest set of changes that solves the named problem. Three focused moves beat
   ten random ones.
4. For every move know the reason and the expected result. Use the project analysis and current
   plugin state; do not guess values when the measurement says otherwise.
5. Return executable actions for every change you claim in the reply.

## Symptom to cause map

| Symptom | Likely cause | First move in 0xide |
|---|---|---|
| Muddy | low-mid buildup 200-500 Hz, too much reverb | cut 2-4 dB around 250-350 Hz on non-bass sources (Baxandall bass cut or MultibandComp low-mid); shorten or reduce reverb mix |
| Boomy | buildup 80-200 Hz, unbalanced sub | high-pass non-bass elements; MultibandComp low band; check kick/808 overlap |
| Harsh | 2-5 kHz buildup or sibilance 5-9 kHz | DeBess for sibilance; MultibandComp high band or Baxandall treble cut for harshness |
| Thin | lacking 100-250 Hz body, over-high-passed | reduce HPF cutoff; small Baxandall bass boost; add Tube2/Density2 character |
| Dull / dark | weak 8-16 kHz | Air3 or Exciter, small treble boost (1-3 dB) |
| Buried vocal | level or masking, not enough dynamic control | raise vocal fader / lower competing track; DeBess + Pressure5 or ButterComp2 on vocal; carve competing 2-4 kHz |
| Uneven vocal | uncontrolled dynamics | Pressure5 / ButterComp2 / Compresaturator; avoid more than ~6 dB gain reduction unless intentional |
| Pumping | compressor/ducking too fast or too deep | slow attack/release, reduce ratio or depth, lower send level |
| Lifeless / flat | over-compression or no glue | reduce gain reduction, add gentle bus glue (ButterComp2), light saturation |
| Too wide / phasey | excessive chorus/ADT/reverb width | reduce stereo_width/mix or delay variation; keep bass and lead centered |
| Quiet master | low RMS/crest factor vs target | fix balance/dynamics first; only then raise output gain or limiter drive |

## Balance rules

- Judge loudness and tone at matched levels; louder always sounds "better".
- Start with the most important element (usually lead vocal, kick or lead instrument), then place
  everything around it.
- Keep kick, bass/808, snare and lead vocal centered; use pan on supporting instruments, doubles
  and effects.
- If an element is lost, first ask whether it is a fader, arrangement or masking problem before
  reaching for EQ.
- Prefer cutting the less important element in a contested band over boosting the important one.

## EQ and dynamics guidelines

- High-pass everything that does not need low end (vocals ~80-120 Hz, guitars ~80-100 Hz,
  hi-hats/cymbals ~300-500 Hz). Do not high-pass kick or 808 low end in trap/hip-hop/EDM.
- Corrective cuts: narrow Q (roughly 4-8), 2-4 dB; musical boosts: broad Q (0.5-1.5), 1-3 dB.
- If a single move needs more than ~4-6 dB, look upstream at performance, arrangement or source
  before processing harder.
- Matching a compressor's attack/release to the material matters more than the brand:
  fast attack for peak control, slower attack to keep punch. Use output/makeup to keep loudness
  matched while setting threshold and ratio.
- Prefer two gentle compressors in series (e.g. Pressure5 + ButterComp2) over one aggressive one.

## Character and space

- Saturation (PurestDrive, Tube2, ToTape6, Density2, Spiral2) adds density and harmonic interest;
  keep mix/drive modest unless the style is explicitly aggressive or lo-fi.
- Reverb (kPlate140, Verbity2) and delay (TapeDelay2) are depth tools: short plate/room for vocals,
  longer/hall only when the song asks for it. Reduce pre-delay/high-cut as needed to avoid masking.
- ADT and ChorusEnsemble create width and thickness on doubles/backgrounds; keep lead vocal present
  in mono.
- Automate what needs movement (levels, sends) rather than over-processing statically.

## Checks

- Compare against a reference in the same genre when one is available.
- Check the mix on small speakers/phone in your head: would the vocal and kick still read?
- Loudness targets and mastering belong to the `mastering-delivery` skill; never hide mix balance
  problems with the limiter.
