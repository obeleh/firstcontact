# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Run the blind and the named judge passes on a finished judge set, in
parallel, at high reasoning effort, then extract and unblind the answers.

    uv run -q scripts/animation-audit/judge.py tmp/judgeNN [--model MODEL]

Each pass is a read-only, offline Codex session in its own working
directory: blind/ for the blind pass and the set's root for the named pass.
The blind log and answer stay beside the set, outside the named packet.
judge.json records the model, effort, commit and timings of both passes."""

import argparse
import hashlib
import json
import os
import subprocess as sp
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from blind import check_sealed, key_file
from results import beside, header

EFFORT = "high"


def command(cwd, prompt, last, model=None):
    cmd = [
        "codex",
        "exec",
        "-s",
        "read-only",
        "--web-search",
        "disabled",
        "--skip-git-repo-check",
        # Pin the effort. Without it the user's Codex config decides.
        "-c",
        f"model_reasoning_effort={EFFORT}",
        "-C",
        str(cwd),
        "-o",
        str(last),
    ]
    if model:
        cmd += ["-m", model]
    return [*cmd, prompt]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="A finished judge set")
    parser.add_argument("--model", help="Judge model; default from the Codex config")
    parser.add_argument(
        "--only", choices=["blind", "named"], help="Run one pass, e.g. to repeat it"
    )
    args = parser.parse_args()
    root = args.root.resolve()
    manifest = json.loads((root / "manifest.json").read_text())
    if manifest.get("partial") or not (root / "prompt.md").is_file():
        parser.error(f"{root} is not a complete judge set")
    check_sealed(root)
    if not key_file(root).is_file():
        parser.error(f"Missing blind key {key_file(root)}")
    passes = {
        "blind": (
            root / "blind",
            beside(root, "blind-out.txt"),
            beside(root, "blind-last.txt"),
        ),
        "named": (root, root / "out.txt", root / "out-last.txt"),
    }
    if args.only:
        passes = {args.only: passes[args.only]}
    for _, log, last in passes.values():
        if log.exists() or last.exists():
            parser.error(f"{log} exists. Move old judge output away first.")
    record = root / "judge.json"
    runs = json.loads(record.read_text()) if record.is_file() else {}
    started = {}
    with open(os.devnull) as null:
        procs = {}
        for name, (cwd, log, last) in passes.items():
            prompt = (cwd / "prompt.md").read_text()
            runs[name] = {
                "prompt_sha256": hashlib.sha256(prompt.encode()).hexdigest(),
                "requested_model": args.model,
                "requested_effort": EFFORT,
                "commit": manifest["commit"],
                "started": datetime.now(timezone.utc).isoformat(timespec="seconds"),
            }
            started[name] = time.monotonic()
            with log.open("w") as out:
                procs[name] = sp.Popen(
                    command(cwd, prompt, last, args.model),
                    cwd=cwd,
                    stdin=null,
                    stdout=out,
                    stderr=sp.STDOUT,
                )
            print(f"{name} pass running in {cwd}, log {log}", flush=True)

        def wait(name):
            code = procs[name].wait()
            return code, round(time.monotonic() - started[name], 1)

        with ThreadPoolExecutor() as pool:
            ended = dict(zip(procs, pool.map(wait, procs)))
        failed = []
        for name, (code, seconds) in ended.items():
            log = passes[name][1]
            runs[name].update(header(log), exit=code, seconds=seconds)
            if code:
                failed.append(f"{name} exited {code}, see {log}")
            elif runs[name]["effort"] != EFFORT:
                failed.append(
                    f"{name} ran at effort {runs[name]['effort']!r}, not {EFFORT}"
                )
    # Both passes are over, so the record may now sit in the packet.
    record.write_text(json.dumps(runs, indent=2) + "\n")
    if failed:
        sys.exit("\n".join(failed))
    sp.run([sys.executable, Path(__file__).with_name("results.py"), root], check=True)


if __name__ == "__main__":
    main()
