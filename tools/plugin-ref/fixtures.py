#!/usr/bin/env python3
"""Generate deterministic, interleaved stereo f64le reference inputs."""

import argparse
import math
import random
import struct
from pathlib import Path


def generate(stimulus, rate, frames):
    rng = random.Random(0)
    amplitude = 10 ** (-12 / 20)
    nyquist = rate / 2
    for index in range(frames):
        seconds = index / rate
        if stimulus == "impulse":
            yield (0.5, -0.25) if index == 0 else (0.0, 0.0)
        elif stimulus == "sine":
            phase = math.tau * 1000 * seconds
            yield amplitude * math.sin(phase), amplitude * math.cos(phase)
        elif stimulus == "white":
            yield rng.uniform(-amplitude, amplitude), rng.uniform(-amplitude, amplitude)
        elif stimulus == "vocal":
            phase = math.tau * 180 * seconds + 0.12 * math.sin(math.tau * 5 * seconds)
            envelope = amplitude * math.sin(math.pi * index / frames) ** 2
            value = envelope * (math.sin(phase) + 0.3 * math.sin(2 * phase))
            yield value, value * 0.75
        else:
            duration = frames / rate
            span = math.log(min(20_000, nyquist * 0.95) / 20)
            phase = math.tau * 20 * duration * math.expm1(span * seconds / duration) / span
            yield amplitude * math.sin(phase), amplitude * math.cos(phase)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stimulus", choices=["impulse", "sine", "white", "vocal", "sweep"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--rate", type=int, default=48_000)
    parser.add_argument("--frames", type=int, default=48_000)
    args = parser.parse_args()
    if args.rate < 2_100 or args.frames < 1:
        parser.error("rate must be at least 2100 and frames must be positive")
    with args.output.open("wb") as stream:
        for frame in generate(args.stimulus, args.rate, args.frames):
            stream.write(struct.pack("<dd", *frame))


if __name__ == "__main__":
    main()
