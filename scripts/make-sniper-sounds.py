#!/usr/bin/env python3
"""Make the sniper rifle reports (#240) from the service rifle's shot.

    python3 scripts/make-sniper-sounds.py

The M24 SWS fires a .308 and the M82A1 a .50 BMG, both far heavier than the
service rifle's 5.56. Each report slows assets/shot.ogg (lowering its pitch
and stretching its crack), lifts the low end and adds a longer echo tail.
The M82A1 goes deepest and loudest. Writes assets/shot-m24.ogg and
assets/shot-m82.ogg. shot.ogg is EvanBoyerman's CC BY 3.0 recording; see
assets/CREDITS.md. Needs ffmpeg with libvorbis.
"""

import pathlib
import subprocess

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
RATE = 48000

# name: (speed, bass shelf Hz, bass gain dB, lowpass Hz, echo, peak dBFS)
REPORTS = {
    "shot-m24.ogg": (0.88, 140, 5, 11000, "0.8:0.6:170|410:0.28|0.16", -3.0),
    "shot-m82.ogg": (0.72, 90, 9, 7000, "0.8:0.7:240|600:0.38|0.24", -2.0),
}


def peak_db(chain):
    """The peak level of shot.ogg after `chain`, in dBFS."""
    out = subprocess.run(
        ["ffmpeg", "-hide_banner", "-i", str(ASSETS / "shot.ogg"),
         "-af", f"{chain},volumedetect", "-f", "null", "-"],
        capture_output=True, text=True, check=True,
    ).stderr
    line = next(l for l in out.splitlines() if "max_volume" in l)
    return float(line.split("max_volume:")[1].split("dB")[0])


def main():
    for name, (speed, shelf, bass, lowpass, echo, peak) in REPORTS.items():
        chain = (
            # Headroom first, so the bass lift never clips mid-chain.
            f"volume=-12dB,asetrate={RATE * speed:.0f},aresample={RATE},"
            f"bass=g={bass}:f={shelf},lowpass=f={lowpass},"
            f"apad=pad_dur=0.6,aecho={echo},"
            "afade=t=out:st=1.2:d=0.6,atrim=0:1.8"
        )
        gain = peak - peak_db(chain)
        out = ASSETS / name
        subprocess.run(
            ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error",
             "-i", str(ASSETS / "shot.ogg"), "-af", f"{chain},volume={gain:.2f}dB",
             "-ar", str(RATE), "-c:a", "libvorbis", "-q:a", "5",
             "-map_metadata", "-1", "-fflags", "+bitexact", str(out)],
            check=True,
        )
        print(f"wrote {out} ({speed:.2f}x, {gain:+.1f} dB)")


main()
