#!/usr/bin/env python3
"""One beep of a shop's anti-theft gate: assets/gate-alarm.ogg.

    python3 scripts/make-gate-alarm-sound.py   (numpy, and the bpy package, for its audio library; from the repository root)

A hard, slightly buzzing two-tone chirp from a small piezo horn. The game
plays it eight times in four seconds.
"""

import tempfile
from pathlib import Path

import bpy  # noqa: F401  (makes aud importable)
import aud
import numpy as np

RATE, LENGTH = 44100, 0.30
t = np.arange(int(RATE * LENGTH)) / RATE
tone = np.zeros_like(t)
for start, stop, pitch in ((0.0, 0.125, 2480.0), (0.125, 0.255, 2960.0)):
    s = t - start
    env = np.clip(s / 0.003, 0, 1) * np.clip((stop - t) / 0.006, 0, 1)
    # Odd harmonics, as from a square drive through a small horn.
    wave = sum(np.sin(2 * np.pi * pitch * k * s) * g for k, g in ((1, 1.0), (3, 0.24), (5, 0.07)))
    tone += env * wave * (1 + 0.10 * np.sin(2 * np.pi * 95 * s))
# The doorway answers briefly.
room = np.zeros_like(tone)
for delay, gain in ((0.011, 0.20), (0.019, 0.13), (0.031, 0.08)):
    n = int(delay * RATE)
    room[n:] += tone[:-n] * gain
out = tone + room
out *= np.clip((LENGTH - t) / 0.02, 0, 1)
out = (out / np.abs(out).max() * 0.70).astype(np.float32)
target = Path(__file__).resolve().parents[1] / "assets" / "gate-alarm.ogg"
aud.Sound.buffer(out.reshape(-1, 1), RATE).write(str(target), RATE, aud.CHANNELS_MONO, aud.FORMAT_S16, aud.CONTAINER_OGG, aud.CODEC_VORBIS, 128000)
print(target.name, target.stat().st_size, "bytes")
