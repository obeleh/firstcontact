#!/usr/bin/env python3
"""Cut the sprint breathing loop (#187, #215) from a CC0 recording.

    curl -o breathing-tired.wav "https://opengameart.org/sites/default/files/breathing%20tired.wav"
    python3 scripts/make-breath-sound.py breathing-tired.wav

The source is mikeask's "breathing tired" on OpenGameArt
(https://opengameart.org/content/breathing-tired, CC0): a person catching
their breath after running. This keeps two whole breaths, from 0 to 2.34 s,
cut in the quiet between them so the loop has no seam. It removes hiss and,
with a steep 250 Hz high-pass, the voiced 132 Hz tail of each exhale: that
tone repeated with the loop as a faint hum while sprinting (#812). It sinks
the room tone between breaths and brings the peak to about -9 dBFS, a faint
layer under the footsteps. Writes assets/breath.ogg. Needs ffmpeg with libvorbis.
"""

import pathlib
import subprocess
import sys

START, END = 0.0, 2.34  # Two breaths, about 1.17 s apart.
EDGE = 0.03  # Short fades so the cut points never click.
PEAK_DB = -9.0


def peak_db(path, chain):
    """The peak level of `path` after `chain`, in dBFS."""
    out = subprocess.run(
        ["ffmpeg", "-hide_banner", "-i", str(path), "-af", f"{chain},volumedetect", "-f", "null", "-"],
        capture_output=True, text=True, check=True,
    ).stderr
    line = next(l for l in out.splitlines() if "max_volume" in l)
    return float(line.split("max_volume:")[1].split("dB")[0])


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    source = pathlib.Path(sys.argv[1])
    chain = (
        f"atrim={START}:{END},asetpts=PTS-STARTPTS,pan=mono|c0=0.5*c0+0.5*c1,"
        "highpass=f=250,highpass=f=250,lowpass=f=9000,afftdn=nf=-50:nr=30,"
        "agate=threshold=0.006:ratio=4:range=0.1:attack=15:release=200,"
        f"afade=t=in:d={EDGE},afade=t=out:st={END - START - EDGE}:d={EDGE}"
    )
    gain = PEAK_DB - peak_db(source, chain)
    out = pathlib.Path(__file__).resolve().parent.parent / "assets" / "breath.ogg"
    subprocess.run(
        ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-i", str(source),
         "-af", f"{chain},volume={gain:.2f}dB", "-ar", "44100", "-c:a", "libvorbis",
         "-q:a", "4", "-map_metadata", "-1", "-fflags", "+bitexact", str(out)],
        check=True,
    )
    print(f"wrote {out} ({END - START:.2f} s loop, {gain:+.1f} dB)")


main()
