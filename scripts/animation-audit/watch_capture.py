"""Bound the lifetime of one background game while the shared slot is held."""

import os
import subprocess as sp
import sys
import time
from pathlib import Path


def finished(directory, shots, frames):
    # On macOS winit sometimes blocks in RenderAppChannels::drop after
    # closing the window. Require both the teardown log and complete output.
    log = directory / "game.log"
    if not log.is_file() or time.time() - log.stat().st_mtime < 10:
        return False
    text = log.read_text(errors="replace")
    if "Skipped event Destroyed for unknown winit Window" not in text:
        return False
    return (
        text.count("Screenshot saved to") == shots * frames
        and len(list(directory.glob("shot-*.png"))) == shots * frames
        and all((directory / f"shot-{i}.png").is_file() for i in range(shots))
    )


def run(command, directory, shots, frames, timeout=600):
    deadline = time.monotonic() + timeout
    with sp.Popen(command) as game:
        try:
            while time.monotonic() < deadline:
                try:
                    return game.wait(timeout=2)
                except sp.TimeoutExpired:
                    if finished(directory, shots, frames):
                        print(
                            "Capture complete. Stopping stalled window teardown.",
                            flush=True,
                        )
                        # The caller still verifies the images, movie and trace.
                        return 0
            print("Capture timed out with no verified teardown.", flush=True)
            return 124
        finally:
            if game.poll() is None:
                game.kill()


if __name__ == "__main__":
    sys.exit(
        run(
            sys.argv[1:],
            Path(os.environ["FC_SHOT_DIR"]),
            len(os.environ["FC_SHOT"].rstrip(";").split(";")),
            int(os.environ["FC_SHOT_FRAMES"]),
        )
    )
