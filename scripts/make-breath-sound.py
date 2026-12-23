#!/usr/bin/env python3
"""Synthesize the sprint breathing loop (#187) from filtered noise.

    python3 scripts/make-breath-sound.py

Writes assets/breath.ogg: two hard breaths (a breathy exhale, then a softer,
brighter inhale) that loop without a seam. It holds no third-party
recordings. Needs ffmpeg with libvorbis.
"""

import math
import pathlib
import random
import struct
import subprocess
import tempfile
import wave

RATE = 44100
BREATH = 0.95  # Seconds per breath at a sprint.
LOOP = 2 * BREATH
FADE = 0.12  # Crossfade from the tail into the head.
PEAK = 0.35  # About -9 dBFS: a faint layer under footsteps.


def bandpass(signal, low, high):
    """Two one-pole stages: high-pass at `low`, then low-pass at `high`."""
    a_hp = math.exp(-2 * math.pi * low / RATE)
    a_lp = math.exp(-2 * math.pi * high / RATE)
    out, hp, prev, lp = [], 0.0, 0.0, 0.0
    for x in signal:
        hp = a_hp * (hp + x - prev)
        prev = x
        lp = (1 - a_lp) * hp + a_lp * lp
        out.append(lp)
    return out


def envelope(t):
    """Exhale for the first 40% of each breath, inhale for the next 35%."""
    phase = (t % BREATH) / BREATH
    if phase < 0.4:
        return math.sin(math.pi * phase / 0.4) ** 1.5, 0.0
    if 0.48 < phase < 0.83:
        return 0.0, 0.55 * math.sin(math.pi * (phase - 0.48) / 0.35) ** 2
    return 0.0, 0.0


def main():
    rng = random.Random(187)
    n = int(RATE * (LOOP + FADE))
    noise = [rng.random() * 2 - 1 for _ in range(n)]
    exhale = bandpass(noise, 350, 1500)
    inhale = bandpass(noise, 1100, 4200)
    raw = []
    for i in range(n):
        out, inn = envelope(i / RATE)
        raw.append(out * exhale[i] + inn * inhale[i])
    # Fold the extra tail over the head so the loop point is seamless.
    body, tail = raw[: int(RATE * LOOP)], raw[int(RATE * LOOP):]
    for i, x in enumerate(tail):
        w = i / len(tail)
        body[i] = body[i] * w + x * (1 - w)
    scale = PEAK / max(abs(x) for x in body)
    pcm = b"".join(struct.pack("<h", round(x * scale * 32767)) for x in body)
    with tempfile.TemporaryDirectory() as tmp:
        wav = pathlib.Path(tmp) / "breath.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(pcm)
        out = pathlib.Path(__file__).resolve().parent.parent / "assets" / "breath.ogg"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-c:a", "libvorbis",
             "-q:a", "4", "-map_metadata", "-1", "-fflags", "+bitexact", str(out)],
            check=True,
        )
        print(f"wrote {out} ({LOOP:.2f} s loop)")


main()
