# Baked soldier edits

The committed `assets/kit/torso.glb` and `shin.glb` are the source of truth.
Recover a script with `git show <last-commit>:scripts/<file>`. PR #1080 at
`5d722b8b` also contains these versions. For the later passes, the torso
before ARKit is at `b62396ac`, before teeth shaping at `23f22c4c`, and the
shin before kneepad wrapping at `62b7a1c1^`.

| File | Last commit containing it | Baked edit |
|---|---|---|
| `add-face-shapes.py` | `f1c2e733612b` | Added blink and wince shapes to both scans. |
| `smooth-veteran-eyelids.py` | `f1c2e733612b` | Smoothed the veteran’s eyelid normals across UV seams. |
| `groom-veteran-hair.py` | `f1c2e733612b` | Softened the veteran’s hairline and toned down bright strands. |
| `raise-rifleman-glasses.py` | `f1c2e733612b` | Raised the rifleman’s shooting glasses over the eyes. |
| `buzz-rifleman-nape.py` | `f1c2e733612b` | Painted clipped hair on the rifleman’s nape and sides. |
| `taper-veteran-crop.py` | `f1c2e733612b` | Tapered the veteran’s crop into the scalp. |
| `trim-jacket-skirt.py` | `f1c2e733612b` | Removed rigid jacket geometry below the belt. |
| `arch-veteran-lids.py` | `f1c2e733612b` | Arched the veteran’s upper lids over the irises. |
| `calm-veteran-blink.py` | `f1c2e733612b` | Isolated the veteran’s blink from the brows. |
| `trim-jacket-shoulders.py` | `f1c2e733612b` | Trimmed the rigid jacket to the collar. |
| `drop-ghillie-hood.py` | `f1c2e733612b` | Removed the observer’s rigid leaf hood. |
| `fit-veteran-expression.py` | `f1c2e733612b` | Fitted the veteran’s lid margins, blink and pain shapes. |
| `seat-radio-pack.py` | `f1c2e733612b` | Restored the radio pack body under the webbing. |
| `sculpt-veteran-lids.py` | `f1c2e733612b` | Added closed-lid and combined blink and wince correctives. |
| `recess-veteran-jaw.py` | `f1c2e733612b` | Set the veteran’s lower face back in profile. |
| `narrow-boots.py` | `f1c2e733612b` | Narrowed the boot shells and soles. |
| `tread-soldier-boots.py` | `f1c2e733612b` | Cut a waist and opposing tread banks into the soles. |
