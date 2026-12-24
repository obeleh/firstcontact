#!/usr/bin/env python3
"""Synthesize the window shatter (#366) from oscillators and noise.

    python3 scripts/make-glass-sound.py

Writes assets/glass.ogg: the crack of a pane giving way, then the tinkle of
its shards falling and landing. It holds no third-party recordings. The
output is deterministic apart from the encoder. Needs ffmpeg with libvorbis.
"""

import math
import pathlib
import random
import struct
import subprocess
import tempfile
import wave

RATE = 44100
PEAK = 0.7
LENGTH = 1.4


def render():
    rng = random.Random(366)
    n = int(RATE * LENGTH)
    out = [0.0] * n

    # The crack: a bright noise burst with a dull knock under it.
    for i in range(int(RATE * 0.12)):
        t = i / RATE
        burst = (rng.random() * 2 - 1) * math.exp(-t / 0.018)
        knock = 0.5 * math.sin(2 * math.pi * 210 * t) * math.exp(-t / 0.03)
        out[i] += burst + knock

    # Shards: short glassy pings, dense at first and thinning as they land.
    # Each rings at two inharmonic partials, as small plates do.
    for _ in range(260):
        at = 0.01 + LENGTH * 0.8 * rng.random() ** 1.8
        freq = rng.uniform(2400, 7800)
        decay = rng.uniform(0.006, 0.03)
        gain = rng.uniform(0.08, 0.32) * (1.0 - 0.6 * at / LENGTH)
        start = int(at * RATE)
        for i in range(int(decay * 6 * RATE)):
            if start + i >= n:
                break
            t = i / RATE
            env = min(1.0, t / 0.0004) * math.exp(-t / decay)
            ring = math.sin(2 * math.pi * freq * t) + 0.45 * math.sin(2 * math.pi * freq * 2.76 * t)
            out[start + i] += gain * env * ring

    # Brighten: take away the slow drift left by the knock.
    lows = 0.0
    for i in range(n):
        lows += (out[i] - lows) * 0.02
        out[i] -= 0.6 * lows
    fade = int(RATE * 0.05)
    for i in range(fade):  # End on silence.
        out[n - 1 - i] *= i / fade
    scale = PEAK / max(abs(x) for x in out)
    pcm = b"".join(struct.pack("<h", round(x * scale * 32767)) for x in out)
    with tempfile.TemporaryDirectory() as tmp:
        wav = pathlib.Path(tmp) / "glass.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(pcm)
        target = pathlib.Path(__file__).resolve().parent.parent / "assets" / "glass.ogg"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-c:a", "libvorbis",
             "-q:a", "5", "-map_metadata", "-1", "-fflags", "+bitexact", str(target)],
            check=True,
        )
        print(f"wrote {target} ({LENGTH * 1000:.0f} ms)")


render()
