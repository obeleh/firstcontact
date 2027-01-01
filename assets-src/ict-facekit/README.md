# ICT-FaceKit (MIT)

The ICT Face Model Light's neutral head and its `jawOpen` shape, from
[ICT-VGL/ICT-FaceKit](https://github.com/ICT-VGL/ICT-FaceKit) at commit
`da5f95a607f5e6b37755b38d3385d7f2853732e5`, under the MIT licence in
`LICENSE` (Copyright (c) 2020 USC Institute for Creative Technologies).
Only the Light model is used; ICT's full model has another licence.

| File | Upstream path | Used for |
|---|---|---|
| `generic_neutral_mesh.obj` | `FaceXModel/generic_neutral_mesh.obj` | mouth socket (vertices 11248-13293), gums and tongue (14062-17038), teeth (17039-21450) |
| `jawOpen.obj` | `FaceXModel/jawOpen.obj` | how far each of those follows the jaw |
| `LICENSE` | `LICENSE` | the MIT notice |

Units are centimetres, facing +Z. `SOURCES.json` holds each file's SHA-256;
`scripts/fetch-face-sources.py` downloads them and `--check` verifies them.
`scripts/add-mouth-interior.py` builds the soldiers' mouths from them.
