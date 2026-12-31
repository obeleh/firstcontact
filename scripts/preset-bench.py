#!/usr/bin/env python3
"""Benchmark the graphics presets with scripts/fps-bench.py from one binary.

Package the same binary as performance, balanced and high, then:
    scripts/preset-bench.py --views street run presets performance balanced high \
        --lap=-26,0,6.8,-61.9,-8 --rounds 4
    scripts/fps-bench.py --views street compare presets
Each launch rewrites settings.cfg in the game root, which is restored at exit.
Clients that were running before the benchmark started do not stop it, but
their GPU load still counts, so close them first.
"""
import atexit
import runpy
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ns = runpy.run_path(str(ROOT / "scripts" / "fps-bench.py"))
glb = ns["run"].__globals__
original = glb["launch"]
cfg = ROOT / "settings.cfg"
saved = cfg.read_text() if cfg.exists() else None


def restore():
    if saved is None:
        cfg.unlink(missing_ok=True)
    else:
        cfg.write_text(saved)


atexit.register(restore)
BASE = "max_fps = unlimited\nanti_aliasing = msaa\ndynamic_resolution = off\nvolume = 0\n"
MODES = {"performance": "Performance", "balanced": "Balanced", "high": "High"}


def launch(game, log, env, map_name):
    name = Path(game).parents[2].parent.name
    cfg.write_text(f"preset = {MODES[name]}\n{BASE}")
    env = {k: v for k, v in env.items() if k != "FC_LIGHTING"}
    return original(game, log, env, map_name)


glb["launch"] = launch
FOREIGN = set(glb["other_games"]())
other = glb["other_games"]
glb["other_games"] = lambda: [pid for pid in other() if pid not in FOREIGN]
sys.argv[0] = "fps-bench.py"
glb["main"]()
