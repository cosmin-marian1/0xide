# Skill: Mastering and delivery

Use this skill for mastering, loudness targets, true peak, delivery/QC and questions about
streaming/platform specs. Mastering is the last creative step and mostly technical: if the mix has
systemic balance, phase or dynamic problems, fix the mix first instead of hiding them in mastering.

## Corrective vs mastering

- Send back to the mix (do not master over it) when: vocals are buried/overwhelming, kick/bass clash
  badly, loudness is crushed by baking clipping, or a single element needs more than ~3 dB of
  mastering EQ to fix. Mastering EQ affects the whole stereo mix.
- Corrective EQ first, then enhancement, then dynamics, then limiting. Keep cumulative corrective EQ
  small (roughly under 6 dB total); if more is needed, the mix needs work.

## Mastering chain order

1. High-pass filter for sub-rumble/DC (very low, e.g. 20-30 Hz; do not thin the low end of bass
   music unnecessarily).
2. Subtractive/corrective EQ for tonal balance, then gentle broad tonal shaping if needed.
3. Gentle bus compression/glue (ratio ~1.5-3:1, 1-3 dB gain reduction; slow-ish attack to keep
   transients).
4. Optional multiband/dynamic EQ only when a specific band is uncontrolled.
5. Limiter at the end: true-peak ceiling -1 dBTP (or -2 dBTP for aggressive/lossy/broadcast), with
   output gain adjusted to hit target loudness. Avoid more limiter gain reduction than necessary;
   if limiter is doing > 3-4 dB constantly, revisit mix dynamics or target.

## Loudness and true-peak targets

Platforms normalize playback, so these are working targets, not universal rules:

| Destination | Integrated loudness | True peak |
|---|---|---|
| Spotify / streaming music | about -14 LUFS (common pragmatic target) | below -1 dBTP; below -2 dBTP if louder than -14 LUFS |
| Apple Podcasts | about -16 dB LKFS (+/-1 dB) | not above -1 dB FS true peak |
| EBU R 128 broadcast | -23 LUFS | -1 dBTP |
| ATSC A/85 broadcast (no metadata) | -24 LKFS | -2 dBTP |
| Netflix branded content | -27 LKFS +/-2 LU | -2 dBTP |
| YouTube upload | no official public loudness target | keep peaks safe (-1 dBTP or lower) |
| General speech-first web/social | about -16 to -14 LUFS heuristic | -1 to -2 dBTP heuristic |

Genre matters: loud genres (trap, EDM, pop/rock masters) may sit louder than -14 LUFS, while
classical/acoustic/podcast sit lower. Never master to "loudest wins" at the cost of distortion;
add only the gain the transients and target can support. Keep true peak below -1 dBTP for lossy
codec headroom unless a spec says otherwise.

## Practical rules

- Level-match before and after any change; louder sounds better even when it is not.
- Avoid limiting or compressing a pre-limited AI-generated/generated track again without checking:
  it may already be crushed.
- Check peak, loudness (LUFS), stereo/mono compatibility and clipping. If already exported, verify
  the deliverable, not just the session.
- For spoken word/podcast, intelligibility and consistent dialogue loudness beat loudness targets;
  keep music/effects well below speech.
- Dither is last when converting bit depth down (e.g. 24/32-bit float to 16-bit); avoid dithering
  intermediate processing or 32-bit float exports.
- Export settings must match the request (sample rate, bit depth, format); do not claim an export
  or measurement that did not actually happen.

## QC checklist before saying done

- Integrated loudness and true peak are within the selected target tolerance.
- No clipping; limiter ceiling respected after rendering.
- Balance still holds on the full mix (not just the processed track).
- Nothing essential disappears in mono; low end stays centered.
- The user knows which platform/target was targeted and why, especially when no spec was provided.
