#!/usr/bin/env python3
"""Report peak and RMS null-test residual against an Airwindows render."""

import argparse
import math
import struct
from pathlib import Path


def samples(path):
    raw = path.read_bytes()
    if not raw or len(raw) % 16:
        raise ValueError(f"{path}: expected nonempty interleaved stereo f64le")
    values = tuple(value for (value,) in struct.iter_unpack("<d", raw))
    if not all(map(math.isfinite, values)):
        raise ValueError(f"{path}: nonfinite sample")
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--max-rms-dbfs", type=float, default=-100)
    args = parser.parse_args()
    try:
        reference, candidate = samples(args.reference), samples(args.candidate)
        if len(reference) != len(candidate):
            raise ValueError("render lengths differ")
        residual = [abs(a - b) for a, b in zip(reference, candidate)]
        rms = math.sqrt(math.fsum(value * value for value in residual) / len(residual))
        dbfs = 20 * math.log10(rms) if rms else -math.inf
        print(f"frames={len(reference)//2} peak={max(residual):.9g} rms={rms:.9g} rms_dbfs={dbfs:.3f}")
        return int(dbfs > args.max_rms_dbfs)
    except ValueError as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
