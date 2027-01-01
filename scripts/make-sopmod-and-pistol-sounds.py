#!/usr/bin/env python3
"""Make the suppressed M4A1's and the M18's reports from the rifle's shot.

    pip install numpy scipy soundfile
    python3 scripts/make-sopmod-and-pistol-sounds.py

The suppressor takes the blast away: what is left is a dull, short thump, a
little of the bullet's crack and the rifle's own action, taken from
reload-bolt.ogg. The pistol's 9 mm is a hard, short bang: a little higher
than the rifle's 5.56, with its low end lifted, driven into soft clipping and
given back a brief echo. Writes assets/shot-sopmod.ogg and assets/shot-m18.ogg.
shot.ogg and reload-bolt.ogg are credited in assets/CREDITS.md.
"""

import pathlib

import numpy as np
import soundfile as sf
from scipy import signal

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
RATE = 48000


def read(name):
    sound, rate = sf.read(ASSETS / name, always_2d=True)
    sound = sound.mean(axis=1)
    return signal.resample_poly(sound, RATE, rate) if rate != RATE else sound


def onset(sound):
    """Where the sound first reaches a tenth of its peak."""
    return int(np.argmax(np.abs(sound) > 0.1 * np.abs(sound).max()))


def band(sound, low=None, high=None, order=2):
    kind, edges = ("bandpass", (low, high)) if low and high else ("highpass", low) if low else ("lowpass", high)
    return signal.sosfilt(signal.butter(order, edges, kind, fs=RATE, output="sos"), sound)


def faster(sound, speed):
    steps = np.arange(0, len(sound) - 1, speed)
    return np.interp(steps, np.arange(len(sound)), sound)


def fade(sound, hold, fall, length):
    """Holds, then falls by 60 dB in `fall` seconds, cut at `length`."""
    t = np.arange(len(sound)) / RATE
    out = sound * 10 ** (-3 * np.maximum(t - hold, 0) / fall)
    out = out[: int(length * RATE)]
    tail = int(0.03 * RATE)
    out[-tail:] *= np.linspace(1, 0, tail)
    return out


def write(name, sound, peak):
    sound = sound * 10 ** (peak / 20) / np.abs(sound).max()
    sf.write(ASSETS / name, sound.astype(np.float32), RATE, format="OGG", subtype="VORBIS")
    print(name, f"{len(sound) / RATE:.2f} s, peak {peak} dBFS")


def main():
    shot = read("shot.ogg")
    shot = np.concatenate([shot[max(0, onset(shot) - 96):], np.zeros(RATE)])
    thump = band(shot, 70, 900, 2)
    crack = band(shot, 1800, 6500, 2)
    quiet = fade(thump / np.abs(thump).max(), 0.012, 0.22, 0.42)
    quiet += 0.30 * fade(crack / np.abs(crack).max(), 0.004, 0.09, 0.42)
    bolt = read("reload-bolt.ogg")
    bolt = band(bolt[max(0, onset(bolt) - 48):], 900, 9000)[: int(0.12 * RATE)]
    bolt = fade(bolt / np.abs(bolt).max(), 0.03, 0.12, 0.11)
    at = int(0.030 * RATE)
    quiet[at: at + len(bolt)] += 0.22 * bolt[: len(quiet) - at]
    write("shot-sopmod.ogg", quiet, -10.0)
    bang = faster(shot, 1.14)
    bang = bang / np.abs(bang).max()
    # The snap of the slide's short barrel over a lifted low end.
    bang += 0.9 * band(bang, 60, 190) + 0.55 * band(bang, 1400, 5200)
    bang = np.tanh(2.6 * bang / np.abs(bang).max())
    bang = fade(bang, 0.085, 0.60, 0.95)
    for delay, gain in ((0.031, 0.10), (0.053, 0.08), (0.083, 0.06), (0.121, 0.045), (0.167, 0.03)):
        at = int(delay * RATE)
        bang[at:] += gain * bang[:-at].copy()
    write("shot-m18.ogg", bang, -4.5)


main()
