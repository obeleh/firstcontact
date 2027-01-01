# MakeHuman face sources (CC0)

Source data for the soldiers' ARKit face shapes. Nothing here ships as is:
`scripts/add-arkit-shapes.py` transfers the targets onto the scanned faces in
`assets/kit/torso.glb`.

| File | From | What |
|---|---|---|
| `faceunits01/*.target` | [makehumancommunity/extra-targets](https://github.com/makehumancommunity/extra-targets) `assets/faceunits01/targets/faceunits/` | The 52 ARKit blend shapes on the HM08 base mesh, `index dx dy dz` in decimetres. Author Mika Suominen, made with Faceit on an MPFB mesh and corrected by hand (mpfb2 issue #460). |
| `faceunits01.json` | same repo, `assets/faceunits01/packs/` | The pack's list of the targets, each marked CC0. |
| `base.obj` | [makehumancommunity/makehuman](https://github.com/makehumancommunity/makehuman) `makehuman/data/3dobjs/base.obj` | The HM08 base mesh the targets offset, facing +Z, in decimetres. |
| `face-poseunits.{bvh,json}` | same repo, `makehuman/data/poseunits/` | The 60 face pose units of the MakeHuman default rig. |

Commits and SHA-256 hashes are in `SOURCES.json`. All of it is released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (`LICENSE`, as
in both repositories): use, modification and redistribution are permitted
without attribution.

Refresh or verify with `scripts/fetch-face-sources.py` (`--check` verifies
the hashes and the 52 ARKit names without a download).
