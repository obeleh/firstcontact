# Rocketbox reference motion

The `rocketbox` source in `reference.json` and `paths.json` holds measurements and joint paths taken from
Microsoft Rocketbox animation clips (`m_turn_*`, `m_walk_*`, `m_idle_neutral_*`), downloaded from
https://github.com/microsoft/Microsoft-Rocketbox (`Assets/Animations/all_animations_max_motextr_static` for
the idles, `_xy` for the walks and `_xyz` for the turns). They contain numbers and motion only: no meshes, textures or
blend shapes. First Contact uses them as test references and for the `FC_PARADE_REFERENCE` ghost.

`scripts/export-rocketbox-reference.py` regenerates its clips in both files from the `.max.fbx` clips with our own
FBX reader (`scripts/rocketbox_fbx.py`), without Blender:

    python3 -I scripts/export-rocketbox-reference.py <dirs holding the .max.fbx clips>

The Rocketbox data is used under the following licence.

MIT License

Copyright (c) 2020 Microsoft

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
