#!/usr/bin/env python3
"""Synthesize the weather sounds (#491) from filtered noise.

    python3 scripts/make-weather-sounds.py

Writes three files to assets/:

- rain-light.ogg: a seamless loop of drizzle, soft hiss with sparse drops;
- rain-heavy.ogg: a seamless loop of a downpour, a dense roar of drops;
- thunder.ogg: distant thunder with a soft onset and a long rolling decay.

They hold no third-party recordings. The output is deterministic apart from
the encoder. Needs ffmpeg with libvorbis.
"""

import math
import pathlib
import random
import struct
import subprocess
import tempfile
import wave

RATE = 44100


def lowpass(signal, cutoff):
    a = 1 - math.exp(-2 * math.pi * cutoff / RATE)
    y, out = 0.0, []
    for x in signal:
        y += a * (x - y)
        out.append(y)
    return out


def highpass(signal, cutoff):
    low = lowpass(signal, cutoff)
    return [x - l for x, l in zip(signal, low)]


def normalize(signal, peak):
    top = max(abs(x) for x in signal) or 1.0
    return [x * peak / top for x in signal]


def seamless(signal, fade):
    """Fold the tail over the head so the loop has no click."""
    n = len(signal) - fade
    out = signal[:n]
    for i in range(fade):
        w = i / fade
        out[i] = signal[n + i] * (1 - w) + signal[i] * w
    return out


def drops(n, count, rng, bright, length):
    out = [0.0] * n
    for _ in range(count):
        at = rng.randrange(n)
        gain = rng.uniform(0.2, 1.0) ** 2
        tone = rng.uniform(*bright)
        for i in range(int(RATE * length)):
            if at + i >= n:
                break
            t = i / RATE
            out[at + i] += gain * math.sin(2 * math.pi * tone * t) * math.exp(-t / (length / 4))
    return out


def rain(seconds, density, hiss, seed):
    rng = random.Random(seed)
    n = int(RATE * (seconds + 0.5))
    noise = [rng.random() * 2 - 1 for _ in range(n)]
    bed = lowpass(highpass(noise, 400), 6500)
    patter = drops(n, int(density * seconds), rng, (1800, 5200), 0.012)
    mixed = [hiss * b + p for b, p in zip(bed, patter)]
    return seamless(mixed, int(RATE * 0.5))


def thunder(seed):
    rng = random.Random(seed)
    n = int(RATE * 5.5)
    noise = [rng.random() * 2 - 1 for _ in range(n)]
    rumble = lowpass(lowpass(noise, 140), 90)
    # A quiet first roll crests and recedes before the main boom.
    lead = lowpass(lowpass(noise, 165), 110)
    swells = [(rng.uniform(0.2, 3.5), rng.uniform(0.3, 1.0)) for _ in range(7)]
    out = []
    for i in range(n):
        t = i / RATE
        roll = sum(g * math.exp(-((t - at) / 0.45) ** 2) for at, g in swells)
        first = (1 - math.exp(-t / 0.055)) ** 2 * math.exp(-((t - 0.21) / 0.16) ** 2)
        onset = max(0.0, t - 0.36)
        body = (1 - math.exp(-onset / 0.19)) ** 2 * math.exp(-t / 1.9)
        out.append(0.23 * lead[i] * first + rumble[i] * body * (0.5 + roll))
    fade = int(RATE * 0.4)
    for i in range(fade):
        out[n - fade + i] *= 1 - i / fade
    return out


def write(name, signal, peak):
    signal = normalize(signal, peak)
    target = pathlib.Path(__file__).resolve().parent.parent / "assets" / name
    with tempfile.TemporaryDirectory() as tmp:
        wav = pathlib.Path(tmp) / "out.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(b"".join(struct.pack("<h", int(x * 32767)) for x in signal))
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav), "-c:a", "libvorbis",
             "-q:a", "4", str(target)],
            check=True,
        )
    print(f"wrote {target}")


def main():
    write("rain-light.ogg", rain(6.0, 140, 0.35, 4911), 0.5)
    write("rain-heavy.ogg", rain(6.0, 2600, 1.0, 4912), 0.7)
    write("thunder.ogg", thunder(4913), 0.69)


if __name__ == "__main__":
    main()
