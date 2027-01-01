---
name: first-contact-art
description: Improve a First Contact map, weapon, prop or human against original generated concept art. Use for visual upgrades, matched in-game reviews and scoring to an 8/10 target.
---

# First Contact visual review

Generate a target **before editing game content**. Preserve the subject’s identity and playable geometry. Aim for at least **8/10 in every agreed view**. Keep the current screenshot, target and final render distinct.

## Art direction

First Contact should look like a place people used before the firefight. In daylight, warm stone catches the sun, shadows stay cool enough to separate silhouettes and windows reveal depth. Use quiet stretches of plaster or grass around detailed landmarks. Let wear follow use, drainage, boot traffic and handling. Avoid uniform dirt, plastic highlights, repeating stamps and crushed blacks.

At arm’s length, distinguish brushed steel, matte polymer, coated glass, woven cloth and skin by how they catch light. Use subdued charcoal, coyote, olive and weathered bronze. Save bright color for legible landmarks, team cues and small accents. A player should read posture and equipment before seeing stitching. Spend geometry on silhouettes, joints, edges and contact points. Use textures for fine grain.

Wood grain must run lengthwise along each board, beam, post or brace. Align the grain with the longest edge of each piece, including diagonal braces. Follow the curve of bent timbers and show end grain on exposed cut ends.

## Reference boards

Open the relevant files relative to this skill. These are previous targets and historical comparisons. Capture a new baseline from the requested revision. In the comparison boards the design is on the left. The other panels show earlier implementations and their shortcomings.

![Woodland range, working docks, civic courtyard and fieldstone arch](references/environments.jpg)

Use the four settings to judge scale, material response and lighting. Keep each location’s own architecture. Look for worn timber at the range, faded paint on the docks, shaded plaster in the courtyard and irregular stone on the hillside. Prefer diffuse daylight, matte surfaces and restrained reflections. Avoid decorative gold trim, glittering highlights and bloom as shortcuts to detail.

Choose references for the current subject. The Embassy paintings and rug are local props. Exclude their texture files from concept prompts and scoring references.

- [Earlier Embassy layout study](references/reference.jpg) for prop placement only. Follow the multi-environment board for finishes and lighting.
- [02 Urban Rifleman](references/02.jpg) · [06 Forest Observer](references/06.jpg) · [08 Airborne Veteran](references/08.jpg). Keep the veteran bareheaded, even where an earlier reference shows headwear.
- [M16A4 charcoal](references/314.jpg) · [M4A1 coyote](references/315.jpg) · [Mk12 midnight steel](references/316.jpg) · [Grenadier carbon](references/317.jpg) · [M24 olive](references/318.jpg) · [M82A1 weathered bronze](references/319.jpg)
- [Support hand and glove](references/hand.jpg)

The numbered boards and hand come from the project's art review at [3bf2fb5](https://github.com/obeleh/firstcontact/tree/3bf2fb5). The environment and layout boards are original generated concept art. Keep reference boards out of the game asset bundle.

## Checklist

- [ ] Read the repository guide. Identify the active map revision or equipped kit. Check whether the visible item comes from map data, a downloaded scene, a mesh or client rendering code.
- [ ] Record the commit, resolution, quality, AA, lighting, pose, distance and field of view. Capture a representative player view, a close-up and a difficult angle. Include motion. For a live map confirm the server revision before attributing a defect to local files.
- [ ] Generate original art from those views. Use the brief below. If a direction is already chosen, stay with it. Record any reference detail that would obstruct gameplay.
- [ ] Compare silhouette first, then surface response, then fine detail. Choose the most visible discrepancy. Change it, render from the same camera, inspect and record the result. Count a cycle only after reviewing the render. Revert regressions. Use a new angle to catch fixes that only work from one side.
- [ ] Score each view. Repeat below 8. Keep a log with cycle, image paths, change, observed difference, score and next action. If blocked, report the actual score and reason.
- [ ] Verify runtime cost, relevant tests, packaging and server/client compatibility. Compare frame times on the same hardware, build profile, camera route, warmup and sample count. Report median, p95, p99 and max. Record asset provenance.
- [ ] Show the target and actual gameplay side by side. Label any mockup. Report local, merged and deployed states separately.

### Target prompt

> Use the attached gameplay camera and selected First Contact board. Generate an original, achievable real-time rendering of [subject] under [lighting]. Preserve [dimensions, openings, pose, lens and gameplay constraints]. Improve [three visible gaps]. Show believable material transitions, scale and grounded contact shadows. Keep the framing fixed. Exclude HUD, captions, cinematic blur and unrelated layout changes.

### What to inspect

| Subject | Views and failure checks |
| --- | --- |
| Map | Approach, doorway, reverse angle and lateral movement. Keep cover, bullet paths, spawn clearance and routes intact. Check material scale, texture direction, seams, missing assets and distant repetition. |
| Gun | Hip, sight picture, reload and third person. Match silhouette, mount, lens depth, steel finish and hand contact. Verify sight alignment, recoil and role switching. |
| Human | Front, back, profile and engagement distance. Check anatomy, face, gloves, fabric tension, gear attachment and team readability while crouching, crawling and reloading. Keep the visible body consistent with hit detection. |
| Prop | Near, far, back and shadow side. Check thickness, support, bevels, contact, collision and repeated instances. Check LOD transitions in motion. |

For a repeatable Embassy capture from the repository root with an optimized Mac build, adapt these camera coordinates to the subject. Check the current capture controls in the source before reuse.

```sh
mkdir -p tmp/art-review
FC_SHOT='0,0,-10,0,-15;-8,0,-28,0,0;0,0,-25,180,0' \
FC_SHOT_SETTLE=24 FC_SHOT_DIR="$PWD/tmp/art-review" \
target/release/first-contact --map embassy
```

## Eight-point acceptance threshold

Give 0, 1 or 2 points for each row in **each view**. Two means a convincing match in play, one means a visible gap and zero means missing or wrong. Write a concrete observation for every deduction.

| Category | Evidence for two points |
| --- | --- |
| Shape | Proportions, outline and major negative spaces match. |
| Materials | Distinct surfaces, believable scale and highlights, correct UVs. |
| Lighting | Clear focal subject, grounded objects and readable shadows. |
| Detail | Recognizable reference features, clean joins and intentional wear. |
| Motion and readability | No obvious shimmer, clipping, silhouette loss or distracting changes in motion. |

The lowest view sets the score. A broken route, misleading collision, unusable sight, missing texture or failed performance requirement blocks acceptance regardless of score. A good-looking still alone cannot establish motion quality.
