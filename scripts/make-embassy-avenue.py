#!/usr/bin/env python3
"""Make the streets west of the Embassy: assets/embassy-avenue.glb.

    python3 scripts/make-embassy-avenue.py --solids out.json   (bpy and numpy; from the repository root)

scripts/embassy_avenue.py describes them. The brick walls are solids of the
map, written with --solids; the rest is one model at the map's origin.
"""

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
spec = importlib.util.spec_from_file_location("railway", HERE / "make-embassy-railway.py")
railway = importlib.util.module_from_spec(spec)
spec.loader.exec_module(railway)
import embassy_avenue  # noqa: E402

railway.kit.reset()
walls = embassy_avenue.make(vars(railway), railway.paints())
railway.kit.export(Path("assets/embassy-avenue.glb"), "embassy-avenue")
print(len(walls), "walls")
if "--solids" in sys.argv:
    Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps({"solids": walls, "trees": embassy_avenue.TREES}))
