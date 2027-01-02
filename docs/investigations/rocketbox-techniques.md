# Rocketbox measurements for procedural soldiers

Investigated 2027-01-01. Source: Microsoft Rocketbox (MIT, archived) and the rocketbox-threejs conversion wiki and pipeline.
The numbers were measured from the upstream FBX files with the pure-Python binary FBX reader in
[`scripts/animation-research/`](../../scripts/animation-research/README.md); no Blender is needed. The FBX files
are real binaries, not LFS pointers (about 65 MB for the clips used here). The numbers are in cm and degrees, in a world with Y up and the figure facing +Z. Clips run at 30 fps, and the male
skeleton's pelvis is 89.5 cm above the ball of the foot.

## Rig facts (what Rocketbox is, and isn't)

- **Skeleton:** a 3ds Max Biped, 80 bones on 112 of 115 avatars: 6 spine/head, 28 face bones (jaw,
  tongue, eyes, `L/REyeBlinkTop`, brows, cheeks, lips, nose, masseters), per arm `Clavicle, UpperArm,
  Forearm, Hand` + 15 finger bones (5 digits of 3), per leg `Thigh, Calf, Foot, Toe0`.
  **No twist, helper or corrective bones anywhere** (hips, knees, shoulders, wrists): all deformation
  quality is in the weights. The thighs hang from `Bip01 Spine`, not the pelvis; `Bip01` carries root
  motion. Bind pose is the Biped A-pose (upper arms 41–44° below horizontal).
- **Skinning:** at most 4 influences. Military_Male_01 (7,905 verts): 54% one bone, 36% two, 9% three,
  1% four. Only "hipoly" is exported (mid/low/ultralow live in the Max sources); rocketbox-threejs makes
  LODs by texture size plus simplification (2.2k–10.9k tris at `low`).
- **Blend shapes:** 175 on a separate `_facial.fbx` (same mesh): ARKit 52 (`AK_`), OVR visemes 15
  (`AA_VI_`), FACS 48 with L/R splits (`AU_`), SRanipal 42 (`SR_`), Headbox extras 17 (`HB_`). Head and
  lashes only.
- **Retargeting:** local bone rotations matched by name; only root/pelvis translate, with the pelvis
  track scaled by hip height. No cross-skeleton retargeting. Walks are `xy` root-motion clips whose
  extraction stripped the pelvis's lateral sway (0–2.5 cm left), so walk COM sway is not measurable;
  turns are `xyz`.
- **Hands:** fingers never close round props; rocketbox-threejs places props by eye on a palm frame
  (x along the fingers, y out of the palm, z toward the thumb).

## Ranked techniques and parameters

### 1. Turn-in-place step timing

Measured on `m_turn_{left,right}_{60,90}`. Every turn takes exactly two steps, inside foot first, and
each foot turns the full angle (60° or 90°) in one step.

| | L90 | R90 | L60 | R60 |
|---|---|---|---|---|
| clip length (s) | 2.33 | 2.17 | 1.67 | 1.33 |
| inside-foot swing (s) | 0.43–1.03 (0.60) | 0.10–0.77 (0.67) | 0.30–0.87 (0.57) | 0.17–0.67 (0.50) |
| outside-foot swing (s) | 1.03–1.60 (0.57) | 0.80–1.33 (0.53) | 0.77–1.23 (0.47) | 0.67–1.13 (0.47) |
| ankle / ball lift, inside (cm) | 2.5 / 3.0 | 1.9 / 3.2 | 1.5 / 0.5 | 2.9 / 1.4 |
| ankle / ball lift, outside (cm) | 1.5 / 1.6 | 3.0 / 1.6 | 2.2 / 0.9 | 2.6 / 0.0 |
| t50 of head / pelvis / inside foot (s) | .70/.90/.70 | .33/.60/.43 | .50/.67/.53 | .37/.47/.47 |
| peak head lead over pelvis | 20° | 29° | 15° | 12° |
| pelvis dip in 2nd step (cm) | 2.9 | 0.9 | 1.0 | 1.1 |

**What to copy:**
- **Unload the heel before the foot turns.** The inside heel starts to rise when the pelvis has turned
  only 4–8°, 0.1–0.2 s before the foot starts to rotate. The foot starts to rotate when the pelvis has
  turned 8–21°, so a step trigger around 0.4 rad (23°) fits, provided the heel rise leads it. Start the
  heel rise on the predicted yaw (yaw rate × ~0.3 s) and let the step land on the predicted heading, up to 90°.
- **Lengthen the step.** The yaw sweep of the foot itself takes only 0.35–0.45 s. Counting the heel rise and the settle, the whole swing takes 0.47–0.67 s
  (median ~0.55 s). The outside foot lifts within 0–0.03 s of the inside foot landing (L60 overlaps by
  0.1 s), so there is no settle pause between the steps.
- **Lower the lift.** The foot skims: ankle lift 1.5–3.0 cm, ball lift 0–3.2 cm.
- **Move the feet ahead of the pelvis.** The inside foot's t50 leads the pelvis's t50 by 0.0–0.2 s, and
  the pelvis runs 11–16° ahead of the mean of the feet at most. The chest leads the pelvis by only
  3–7°.
- **Shift weight during the swing.**
  - Base stance: 60/40 on the left foot, ankles 24.8 cm apart, narrowing to 18–22 cm mid-turn.
  - The pelvis moves 3.5–12 cm toward the support ankle, peaking mid-swing.
  - The largest shift (12 cm, over or past the ankle) comes in L90's second step.
  - The body dips 1–3 cm during the second step.
- **Rotate each foot about the body's centre.** Each swing rotates about a point ~10 cm medial to the
  ankle: the inside foot at ankle depth, the outside foot ~9 cm behind the ankle. That is the stance
  midpoint under the pelvis, not the heel or the ball.
- **Let the head and pelvis settle.** They overshoot by about 1.5° and settle over ~0.5 s.

### 2. Head decoupled from the trunk

- **Idle looks, all 9 idles (97 look events):** neck and head carry ~65% of the yaw (per-clip mean; range 41–95%),
  the pelvis (twisting over planted feet) ~30%, and the chest only ~6%.
  `idle_look_around` (±118°) splits the yaw pelvis 29% / chest 21% / neck and head 50%.
- **Turns:** the head leads the pelvis by 0.1–0.27 s (at t50) and by up to 12–29°, so a head-lead cap
  should allow ~0.5 rad on fast turns.
- **Walk:** head yaw stays within 1.2–1.3° while the chest swings 8–12° and the pelvis 3–14°. The neck
  counter-rotates so the gaze stays stable, and the head moves sideways only 2–3 cm. When the soldier is
  not aiming (low ready or walking), cancel ~90% of the chest's stride yaw at the neck.
  Keep the rigid head-to-rifle cheek weld only while aiming.

### 3. Seat, hip and knee skin weights

Measured on Military_Male_01, confirmed on Military_Male_02. The mesh is low-poly, so treat these as
conventions rather than exact data.
- **Asymmetric front and back falloff at the hip.** The seat (behind the joint) stays pelvis-heavy well
  down the thigh, while the groin crease goes to the thigh at the joint:

  | | at joint level | 8 cm below | 16 cm below |
  |---|---|---|---|
  | seat (pelvis / thigh) | 0.65–0.68 / 0.32–0.35 | 0.47 / 0.53 | 0.08 / 0.92 |
  | front crease (thigh) | 0.60–0.70 | 0.85 | — |

  The 10–90% blend widths are 15.6 cm at the back and 19.5 cm at the front. The 50% points lie 6.5 cm
  below the joint at the back and 3.8 cm below at the front. In flexion the stretching seat spreads
  over ~16 cm instead of pinching at the fold.
- **The crotch midline is pelvis-dominant and symmetric:** pelvis 0.58, L thigh 0.20, R thigh 0.17.
  The waist 8 cm above the hip is weighted 0.85 to `Spine`, the thighs' parent, so the hip sockets and
  the waist move together.
- **Knee:** about a 12 cm blend. On the front, thigh weight falls 1.0 / 0.79 / 0.52 / 0.18 at
  +6 / +2 / −2 / −6 cm from the joint. The back of the knee reaches 50% calf 2.2 cm *above* the joint,
  so the popliteal fold follows the shin and does not fold into the thigh.
- **Shoulder and arm:** the shoulder blends over 8–14 cm and the elbow over 5–10 cm. The wrist is only
  3 cm wide, and `Hand` weight covers just the last 20% of the forearm (0.10 at 80%, 0.80 at 90%).
  With no twist bones, **Rocketbox has the candy-wrapper wrist problem too. There is nothing to copy
  for the wrist and forearm line.**
- **Crouch reference (`m_crouch_idle`, an asymmetric kneel-ready crouch) for testing the weights:**
  - pelvis 42 cm above the ground, trunk leaning forward 32–33°;
  - front leg: hip flexion 123°, knee flexion 116°, shin 17° forward, foot flat;
  - rear leg: hip flexion 109°, knee flexion 141°, shin 69° from vertical, heel up 17 cm, knee 32 cm
    off the ground.

### 4. Idle variety across a squad

- **Rocketbox's 9 idles share an identical base stance:**
  - ankles 24.8 cm apart, toe-out +10° on the loaded left foot and −21° on the free right foot;
  - pelvis 2–3 cm over the left foot, pelvis roll +2.5°;
  - loaded knee flexed 0–11°, free knee 10–21°;
  - hands 27 cm to each side of the pelvis, elbows flexed 22–24°.

  The variety comes from the overlay, in four classes:

| class (clips) | head looks | head yaw range | pelvis yaw | weight shift | hands | feet |
|---|---|---|---|---|---|---|
| calm (01, 02, 09) | 14–15/min | 16–29° | 2–18° | 1–3 cm | still (<7 cm) | planted |
| scanning (03, 04, 05) | 13–24/min | 37–75° | 16–32° | 2–5 cm | one-hand gesture in 05 | planted |
| fidget (07) | 20/min | 77° | 18° | 6 cm | hands travel 37–42 cm, elbow ±35° | planted |
| restless (06, 08) | 28–32/min | 99–107° | 34–53° | 22–24 cm | 16–70 cm | 3–5 re-steps per 30–50 s |

- **Look events are discrete, not sinusoids.** A look holds for 0.7–4.0 s (the class mean), then shifts.
  The shift's amplitude has a median of 20° (p90: 61°), it lasts ~1.0–1.3 s, and its peak speed is
  33–60°/s (up to 190°/s for a deliberate ±118° look-around). Head pitch range is 8–27° in calm and
  scanning idles and 52° in restless ones. Head roll range is 7–34°.
- **What to copy:** drive idle looks with a hold-then-shift event process rather than a smooth sine drift.
  Draw its rate, amplitude and hold time per soldier from the class. In a squad of 16, give 1–2 soldiers the
  restless class, with a re-step every ~10 s. Fidget maps to rifle re-grips and sling tugs.
- **Clavicle in idles:** shoulder elevation range 0.5–2 cm when calm and 5–9.5 cm when active;
  protraction up to 7 cm.

### 5. Walking pelvis and trunk

Measured on `m_walk_neutral`, `_01` and `_02` at 1.0–1.4 m/s, with a 1.07–1.2 s cycle:
- **Pelvis roll:** ±2.6–4.0° (a range of 5.2–7.9°). The swing-side hip drops, peaking ~0.2 s after
  that foot's toe-off (about 40% into the swing).
- **Pelvis yaw range:** 3–14°. The chest counter-rotates over an 8–12° range, and the shoulder roll
  range is 2–5°.
- **Vertical bob:** 3.4–4.6 cm, lowest at double support and highest at mid-stance. The head bobs by
  the same amount.
- **Legs:** knee flexion peaks at 65–77° in swing and is 0–19° in stance. The ankle lifts 24–28 cm, the
  ball 10.5–12.5 cm, and the toe tip clears up to 13–17 cm.
- **Arms:** the hand swings 35–53 cm fore and aft, the upper arm from −31° to +24°, the elbow flexes
  5–48°.
- **If the pelvis roll looks flat** while the requested roll already matches these ranges (CMU walks give
  about 0.094 rad, ±5.4°), it is a transfer problem, not an amplitude one:
  - The roll must move the *hip sockets*. In Rocketbox the thighs hang from the spine, and an 8.8 cm
    half-width at 3.5° gives about 1.1 cm of height difference.
  - The seat skin must follow the pelvis (see item 3).
  - Check that nothing else scales the roll down, such as a crouch factor.

### 6. Clavicle rhythm

- **Elevation follows the arm.** The clavicle rises 0.16–0.26° per degree of upper-arm elevation
  (r = 0.79–0.93). With the arm raised from 6° to 115°, the clavicle goes from −18° to +3°. With the
  arms at 62° (as in a rifle hold), the clavicle sits 6–8° above rest.
- **Walking:** clavicle elevation barely changes (about 1°), but protraction swings ±12–14° in phase
  with the arm swing.

### 7. Eyelids

- **Blink:** the upper lid travels 0.76 cm (`AK_09`) to 1.03 cm (`AU_45`). The lower lid moves under
  0.12 cm, so about 90% of the closure is upper lid.
- **Lids follow vertical gaze:** on a full look down or up (`AK_11`, `AK_17`), both lids move 0.24–0.30
  cm with the eye. Drive this from the saccade's pitch.
- **Tired, heavy-lidded look:** `AU_41` droops the upper lid 0.24 cm. `AK_19` squint raises the lower lid 0.24 cm,
  and `AU_07` lid tightener raises it 0.40 cm. A constant 0.3–0.5 weight of droop plus tightener gives a
  heavy-lidded look.

### 8. Face profile

Midline profiles of the three military heads, in cm relative to the eye centre (z forward).
The interpupillary distance is 6.4 cm.

| landmark (y, z) | Rocketbox Military_Male_01/02/03 |
|---|---|
| nose tip | −3.5…−4.0, +5.2…+5.4 |
| subnasale | −5.0…−6.0, +3.4…+4.3 |
| most forward lip | −6.5, +3.5…+4.4 |
| chin (pogonion) | −10.0…−10.5, +3.3…+3.5 |
| chin behind nose tip / lips | 1.7–2.1 / 0.2–0.9 |
| convexity angle (glabella, subnasale, pogonion) | 165–176° |

**A lower face that reads as jutting is not always a chin problem.** When we compared our first veteran
head against these profiles, its chin was no further forward than Rocketbox's. The nose was ~1 cm shorter
and higher and 0.6 cm less projecting (nasion to tip: 2.2 vs 2.8 cm), and the lips were flat, which left a
5 cm vertical plane from subnasale to chin. The fix direction was to lengthen the nose tip down ~1 cm and
forward 0.6–1 cm, add a 0.5–1 cm mentolabial sulcus, and put the chin ~2 cm behind the nose tip.
Rocketbox has no data on the moustache or hairline: the military heads wear helmets, and the hair is
alpha-card geometry in a separate opacity material.

### 9. Finger contact on props

Nothing to adopt. Rocketbox clips never close the fingers on props, and the rig has no prop or IK
bones. Only one idea carries over: rocketbox-threejs measures a per-hand palm frame once and scales it
by hand length.

## Licence notes

- Rocketbox is MIT, Copyright (c) 2020 Microsoft (`LICENSE` in the upstream repo). If FC ships any
  Rocketbox mesh, texture, clip or blend-shape data, or data derived from them, include the copyright
  and permission notice. The parameters above are measured numbers fed into FC's own procedural code;
  crediting Rocketbox in the tuning comments or credits is still cheap.
- rocketbox-threejs (converted GLBs, pipeline) is separately MIT (ch-bas); credit it only if we use its
  files. This work used the upstream FBX directly. Research users are asked to cite Gonzalez-Franco et
  al. (2020), *Frontiers in Virtual Reality* 1:561558; not required for a game.
- The upstream repo is archived. Treat downloaded FBX files as untrusted data: keep them in their own git-ignored folder and parse them with `python3 -I` only.
