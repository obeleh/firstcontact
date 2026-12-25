#!/usr/bin/env python3
"""Synthesize the Trattoria Luna background music (#498).

    python3 scripts/make-restaurant-music.py

Writes assets/amb-restaurant.ogg: a seamless 16-bar waltz in A minor, an
original tune written for First Contact. A plucked, tremolo-picked mandolin
carries the melody over an accordion's oom-pah-pah. Both instruments are
synthesized here (Karplus-Strong strings and detuned additive reeds), so the
file holds no third-party recordings or compositions. The output is
deterministic apart from the encoder. Needs ffmpeg with libvorbis.
"""

import math
import pathlib
import random
import struct
import subprocess
import tempfile
import wave

RATE = 22050
BEAT = 60 / 132
NAMES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}

# One bar per entry: the chord (root, third, fifth as note names) and the
# melody as (note, beats). Every bar holds three beats.
BARS = [
    ("A2", "A3 C4 E4", [("E5", 1.5), ("D5", 0.5), ("C5", 1)]),
    ("E2", "A3 C4 E4", [("A4", 2), ("C5", 1)]),
    ("D2", "A3 D4 F4", [("F5", 1.5), ("E5", 0.5), ("D5", 1)]),
    ("A2", "A3 C4 E4", [("C5", 2), ("A4", 1)]),
    ("E2", "G#3 B3 E4", [("B4", 1), ("C5", 0.5), ("B4", 0.5), ("G#4", 1)]),
    ("B1", "G#3 B3 E4", [("E4", 2), ("B4", 1)]),
    ("A2", "A3 C4 E4", [("C5", 1), ("D5", 1), ("E5", 1)]),
    ("E2", "A3 C4 E4", [("A5", 3)]),
    ("D2", "A3 D4 F4", [("A5", 1.5), ("G5", 0.5), ("F5", 1)]),
    ("A2", "A3 D4 F4", [("D5", 2), ("F5", 1)]),
    ("A2", "A3 C4 E4", [("E5", 1.5), ("D5", 0.5), ("C5", 1)]),
    ("E2", "A3 C4 E4", [("A4", 2), ("E5", 1)]),
    ("E2", "G#3 B3 D4", [("D5", 1), ("C5", 0.5), ("B4", 0.5), ("D5", 1)]),
    ("B1", "G#3 B3 E4", [("G#4", 2), ("B4", 1)]),
    ("A2", "A3 C4 E4", [("A4", 1), ("B4", 0.5), ("C5", 0.5), ("E5", 1)]),
    ("E2", "A3 C4 E4", [("A4", 3)]),
]


def freq(name):
    semitone = NAMES[name[0]] + (1 if "#" in name else 0)
    octave = int(name[-1])
    return 440 * 2 ** ((semitone - 9) / 12 + octave - 4)


def add(out, at, samples):
    """Mix into a circular buffer, so tails wrap round and the loop is seamless."""
    n = len(out)
    for i, s in enumerate(samples):
        out[(at + i) % n] += s


def pluck(f, seconds, gain, rng):
    """One Karplus-Strong mandolin pluck: a doubled course, a little detuned."""
    out = [0.0] * int(RATE * seconds)
    for detune in (1.0, 1.0035):
        period = RATE / (f * detune)
        size = int(period)
        frac = period - size
        line = [rng.uniform(-1, 1) for _ in range(size + 1)]
        prev = 0.0
        for i in range(len(out)):
            j = i % (size + 1)
            k = (i + 1) % (size + 1)
            x = line[j] * (1 - frac) + line[k] * frac
            y = 0.498 * (x + prev)
            prev = x
            line[j] = y
            out[i] += gain * x
    return out


def reed(f, seconds, gain):
    """An accordion note: two reeds a few cents apart beating like a musette."""
    n = int(RATE * seconds)
    attack, release = int(RATE * 0.03), int(RATE * 0.08)
    harmonics = [h for h in range(1, 9) if f * h < RATE / 2.2]
    out = []
    for i in range(n):
        t = i / RATE
        env = min(1.0, i / attack, (n - i) / release)
        s = 0.0
        for cents in (-6, 6):
            w = 2 * math.pi * f * 2 ** (cents / 1200) * t
            for h in harmonics:
                s += math.sin(w * h) / (h ** 1.15)
        out.append(gain * env * s / 2)
    return out


def lowpass(signal, cutoff):
    a = 1 - math.exp(-2 * math.pi * cutoff / RATE)
    y, out = 0.0, []
    for x in signal:
        y += a * (x - y)
        out.append(y)
    return out


def main():
    rng = random.Random(498)
    total = int(RATE * BEAT * 3 * len(BARS))
    melody = [0.0] * total
    accomp = [0.0] * total
    at = 0.0
    for bass, chord, notes in BARS:
        bar = int(at * RATE)
        add(accomp, bar, reed(freq(bass), BEAT * 0.9, 0.55))
        for beat in (1, 2):
            for name in chord.split():
                add(accomp, bar + int(beat * BEAT * RATE), reed(freq(name), BEAT * 0.55, 0.18))
        start = at
        for name, beats in notes:
            f = freq(name)
            length = beats * BEAT
            if beats >= 1:
                # Long notes are tremolo-picked, as a mandolin sustains them.
                strokes = int(length * 11)
                for s in range(strokes):
                    gain = 0.55 if s == 0 else 0.32 + 0.06 * rng.random()
                    add(melody, int((start + s / 11) * RATE), pluck(f, 0.3, gain, rng))
            else:
                add(melody, int(start * RATE), pluck(f, 0.5, 0.55, rng))
            start += length
        at += BEAT * 3
    accomp = lowpass(accomp, 2400)
    mixed = [m + 0.7 * a for m, a in zip(lowpass(melody, 3800), accomp)]
    # A short slap of room: the music plays inside a small dining room.
    delay = int(RATE * 0.045)
    roomy = [mixed[i] + 0.22 * mixed[i - delay] for i in range(total)]
    top = max(abs(x) for x in roomy)
    data = b"".join(struct.pack("<h", int(32767 * 0.8 * x / top)) for x in roomy)
    out = pathlib.Path(__file__).resolve().parent.parent / "assets" / "amb-restaurant.ogg"
    with tempfile.TemporaryDirectory() as tmp:
        wav = pathlib.Path(tmp) / "music.wav"
        with wave.open(str(wav), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(data)
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-i", str(wav), "-c:a", "libvorbis",
             "-q:a", "1", "-map_metadata", "-1", str(out)],
            check=True,
        )
    print(f"{out}: {total / RATE:.1f} s")


if __name__ == "__main__":
    main()
