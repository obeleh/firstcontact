#!/usr/bin/env python3
"""Original procedural boot sounds for shallow water and wooden floors."""

import math
from pathlib import Path
import random
import runpy

audio = runpy.run_path(str(Path(__file__).with_name("make-weather-sounds.py")))
RATE = audio["RATE"]


def step(rng, wet):
    samples = [0.0] * int(RATE * 0.46)
    noise = [rng.uniform(-1, 1) for _ in samples]
    low = audio["lowpass"](noise, 650 if wet else 320)
    high = audio["highpass"](noise, 2600)
    pitch = rng.uniform(0.9, 1.1)
    for i, rumble in enumerate(low):
        t = i / RATE
        heel = min(t * 500, 1) * math.exp(-30 * t)
        samples[i] = heel * (1.35 * rumble + 0.09 * math.sin(math.tau * 94 * pitch * t))
        if wet:
            samples[i] += 0.21 * high[i] * min(38 * t, 1) * math.exp(-15 * t)
        else:
            samples[i] += 0.12 * high[i] * heel
            for f in (143, 257, 398):
                samples[i] += 0.032 * heel * math.sin(math.tau * f * pitch * t)
            # Uneven wood friction as the board takes weight and springs back.
            phase = math.tau * (696 * pitch * t - 222 * t * t + 0.12 * math.sin(104 * t))
            pressure = math.exp(-((t - 0.105) / 0.066) ** 2)
            samples[i] += pressure * (0.012 + 0.037 * rumble) * (
                math.sin(phase) + 0.4 * math.sin(2.07 * phase)
            ) * (1 + math.sin(215 * t))
    if wet:
        # Closely spaced air bubbles with a sparser tail of falling droplets.
        for _ in range(150):
            start = int(RATE * (0.008 + 0.29 * rng.random() ** 3))
            f = rng.uniform(440, 4200)
            gain = rng.uniform(0.008, 0.046) * math.exp(-6 * start / RATE)
            for i in range(int(RATE * 0.04)):
                t = i / RATE
                samples[start + i] += gain * math.exp(-165 * t) * math.sin(
                    math.tau * f * t * (1 + 4 * t)
                )
    return samples


if __name__ == "__main__":
    rng = random.Random(701)
    for bank in ("splash", "boards"):
        for i in range(4):
            audio["write"](f"{bank}{i}.ogg", step(rng, bank == "splash"), 0.69)
