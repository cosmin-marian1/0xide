# Skill: Hip-hop / trap mixing

Use this skill when the user asks for trap, hip-hop, drill, rap beat or a full rap/trap song.
Pair it with the catalog and mix recipes. Typical project has a Beat/instrumental track and one or
more Vocal tracks; apply actions to every relevant track, not just the selected one.

## Low end (kick and 808/sub)

- The sub-bass is the foundation: do NOT high-pass the kick or 808 low end.
- Kick and 808 should take turns or complement each other: tune the 808 to the key, keep sub mono,
  and avoid stacking long 808 tails under every kick if they fight.
- If kick and 808 clash, fix arrangement/tuning and level balance first; then use gentle
  MultibandComp or sidechain-like dynamic control. Do not simply boost both.
- Check translation on small speakers: the mid-bass harmonics/saturation (PurestDrive/Tube2/
  ToTape6 on 808 or bass bus) help the low end read where sub is missing.

## Drums and Beat

- Keep transients punchy: avoid over-compressing the beat; use MultibandComp gently on low/mid/high
  bands and a light glue stage (ButterComp2) rather than heavy limiting.
- Add character with ToTape6/PurestDrive/Spiral2 at modest mix; tame harsh hats/cymbals with
  DeBess or multiband high-band control if needed.
- Keep low end centered; width belongs to hats, pads, doubles and effects.

## Vocals in trap/hip-hop

- Lead vocal must sit upfront and stay intelligible: DeBess -> Pressure5 -> Compresaturator ->
  Spiral2 -> optional ADT width -> short TapeDelay2 throw.
- Control low-mid mud on the vocal, but do not thin the fundamental; tame 2-5 kHz harshness and
  5-9 kHz sibilance before adding air.
- Use ADT/ChorusEnsemble sparingly for ad-libs/doubles; keep lead centered and solid.
- If the vocal fights the beat, carve the beat at 2-4 kHz or dip the competing instrument instead of
  only raising the vocal fader. Ducking the beat slightly under the vocal is acceptable for clarity.

## Space and depth

- Short plate/room on lead (subtle), longer reverb and tempo-synced TapeDelay2 throws on ad-libs or
  selected words; avoid washing the whole vocal in reverb.
- Delay time should follow project BPM/subdivision; keep feedback limited to avoid clutter.

## Loudness expectation

- Trap/hip-hop masters are often loud (-10 to -8 LUFS integrated territory) but streaming
  normalizes playback. Keep true peak below -1 dBTP and avoid squashing transients with the limiter.
- Fix balance and dynamics before raising limiter drive; a crushed master loses punch and clarity
  for little playback gain.

## Common mistakes to avoid

- High-passing kick/808 or making the mix thin.
- Adding all plugins at once with neutral values; prefer 3-7 purposeful plugins per track.
- Putting heavy reverb on the lead while the user wants an upfront rap vocal.
- Only tweaking legacy VocalChainParams and forgetting the Plugin Suite chain.
