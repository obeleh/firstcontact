# Animation research scripts

Measurement scripts behind [the Rocketbox measurements](../../docs/investigations/rocketbox-techniques.md).
They read binary FBX files with a small pure-Python reader, so no Blender or FBX SDK is needed. Only
`fcface.py` needs numpy.

## Use

1. Download the clips or avatars you want from
   [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox) (MIT) into a new git-ignored
   folder such as `tmp/rocketbox/fbx/`. The FBX files in the repository are real binaries, not LFS pointers.
2. Run a script with isolated Python and the FBX path as an argument. Downloaded files are untrusted
   data, so keep them outside this folder and always pass `-I`:

   ```bash
   python3 -I scripts/animation-research/turn.py tmp/rocketbox/fbx/m_turn_left_90.max.fbx
   ```

The scripts print their measurements to stdout. Numbers are in cm and degrees, in a Y-up world with the
figure facing +Z. Clips run at 30 fps.

## Scripts

| Script | Input | Measures |
|---|---|---|
| `fbxparse.py` | — | The FBX reader and scene evaluator: skeleton transforms, animation curves, skin weights and blend shapes. |
| `common.py` | — | Shared sampling and maths helpers for the clip scripts. |
| `fbx_inspect.py` | any FBX | Prints the FBX version, axis settings, object counts and time range. |
| `turn.py` | a turn clip | Steps, foot timing and lift, pivot point, and how far the head, chest and pelvis lead. |
| `turnshift.py` | turn clips | The weight shift of the pelvis over the support foot during a turn. |
| `walk.py` | a walk clip | Pelvis roll, yaw and tilt, lateral shift, bob, knee flexion, foot clearance, arm swing. |
| `idle.py` | idle clips | Weight shift, sway, head motion, arm rest and stance. |
| `events.py` | idle clips | Head-look events, how yaw splits between pelvis, chest and head, clavicle motion and breathing. |
| `clav.py` | clips | Clavicle elevation and protraction against upper-arm elevation. |
| `crouch.py` | a crouch clip | Joint angles and heights of a crouch pose. |
| `skin.py` | an avatar FBX | Skin-weight conventions: influence counts and falloff at the hip and seat, knee, shoulder and wrist. |
| `seat.py` | an avatar FBX | Which bones share the seat region behind the hip joints (uses `skin.py`). |
| `face.py` | an avatar FBX | The midline face profile from the head polygons. |
| `shapes.py` | a `_facial.fbx` | Blend-shape displacement around the eyes and mouth. Pass shape names to choose them. |
| `fcface.py` | a glTF binary (default `assets/kit/torso.glb`) | The same midline profile for our own head mesh, to compare with `face.py`. |

## Licence

If FC ships any Rocketbox mesh, texture, clip or blend-shape data, or data derived from them, include
Microsoft's MIT copyright and permission notice. Measured numbers used to tune our own procedural code
need no notice, but crediting Rocketbox is cheap.
