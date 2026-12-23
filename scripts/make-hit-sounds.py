#!/usr/bin/env python3
"""Synthesize the hitmarker cues (#194) from oscillators and noise.

    python3 scripts/make-hit-sounds.py

Writes assets/hit.ogg (a short, bright tick for a landed round) and
assets/hit-kill.ogg (a rising two-tone confirmation for a kill). They hold no
third-party recordings. The output is deterministic apart from the encoder.
Needs ffmpeg with libvorbis.
"""

import math
import pathlib
import random
import struct
import subprocess
import tempfile
import wave

RATE = 44100
PEAK = 0.5  # -6 dBFS, so stacked cues never clip.


def tick(at, freq, decay, gain, noise=0.25, rng=random.Random(194)):
    """A struck, quickly damped tone with a little noise on its attack."""
    def sample(t):
        t -= at
        if t < 0:
            return 0.0
        attack = min(1.0, t / 0.0008)  # Soft 0.8 ms onset: no click.
        env = attack * math.exp(-t / decay)
        tone = math.sin(2 * math.pi * freq * t) + 0.35 * math.sin(2 * math.pi * freq * 1.51 * t)
        grit = noise * (rng.random() * 2 - 1) * math.exp(-t / 0.002)
        return gain * env * (tone + grit)
    return sample


def render(name, length, parts):
    n = int(RATE * length)
    raw = [sum((p(i / RATE) for p in parts), 0.0) for i in range(n)]
    fade = int(RATE * 0.01)
    for i in range(fade):  # End on silence.
        raw[n - 1 - i] *= i / fade
    scale = PEAK / max(abs(x) for x in raw)
    pcm = b"".join(struct.pack("<h", round(x * scale * 32767)) for x in raw)
    with tempfile.TemporaryDirectory() as tmp:
        wav = pathlib.Path(tmp) / f"{name}.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(pcm)
        out = pathlib.Path(__file__).resolve().parent.parent / "assets" / f"{name}.ogg"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-c:a", "libvorbis",
             "-q:a", "5", "-map_metadata", "-1", "-fflags", "+bitexact", str(out)],
            check=True,
        )
        print(f"wrote {out} ({length * 1000:.0f} ms)")


# A landed round: one bright tick.
render("hit", 0.08, [tick(0.0, 2600, 0.012, 1.0)])
# A kill: two rising ticks over a short low thump.
render("hit-kill", 0.24, [
    tick(0.0, 1900, 0.016, 0.9),
    tick(0.075, 2850, 0.022, 1.0),
    tick(0.0, 880, 0.06, 0.55, noise=0.0),
])
