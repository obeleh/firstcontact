# TalkingHead (MIT)

`src/face_speech.rs` ports code and data from
[met4citizen/TalkingHead](https://github.com/met4citizen/TalkingHead) at
commit `d23161edd2b9a8e00ac22ddc35e6a1cfc4a88ec5`, under the MIT licence in
`LICENSE` (Copyright (c) 2023-2024 Mika Suominen):

| Upstream | Ported |
|---|---|
| `modules/lipsync-en.mjs` | the English letter rules, `wordsToVisemes`, `visemeDurations` |
| `modules/talkinghead.mjs` `speakText` | each viseme's ramp and strength |
| `blender/build-visemes-from-arkit.py` | the viseme to ARKit weight table (the table only) |

No TalkingHead file is shipped as is; this folder holds only the notice.
