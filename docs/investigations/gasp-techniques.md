# GASP techniques for First Contact's procedural locomotion

Epic's Game Animation Sample Project (GASP, [video][yt], [docs][gasp]) shows how Epic gets good
third-person locomotion out of motion matching (MM). We cannot use its animations, because the Epic
content licence keeps them inside Unreal. We can copy the techniques, though, and most of them work on a
procedural gait too: predict where the body is going, lock the feet to the world, let the visual root lag
the capsule, and change state with inertial blends.

Investigated 2027-01-01. This note does not repeat [the open-source references](references.md) or
[the Rocketbox measurements](rocketbox-techniques.md). The turn-step timing, pelvis roll and clavicle
numbers from Rocketbox are in those files.

**How sure each number is.** Three kinds of source are used:
- **Epic**: stated in Epic's own docs or API pages.
- **port**: read from one of two MIT Godot ports of GASP, [yunikeil][yk] and [mrqasuka][mq]. Both
  extract the sample's assets, Blueprints and class defaults and say they reproduce them. These values
  are good evidence, but they have not been checked against Epic.
- **unverified**: a secondary source only.

Epic's docs give few numbers. The sample keeps its values in Blueprints, which you only see in the
editor.

## Technique table

| Technique | What it fixes | GASP parameters (kind of source) | How we apply it (Bevy, procedural) | Symptoms it addresses | Source |
|---|---|---|---|---|---|
| **Trajectory prediction and history** | Every choice (start, stop, pivot, turn) is made from where the body *will* be, not from where it is now. | The `PoseSearchGenerateTrajectory` defaults are 10 history samples 0.04 s apart and 8 predicted samples 0.2 s apart, so 0.4 s of history and 1.6 s ahead (Epic API). The sample keeps 30 history samples, one per frame, and predicts 15 samples 0.1 s apart, i.e. 1.5 s (port). It queries the trajectory at −0.05, +0.35 and +0.70 s for position, at +0.35 and +0.70 s for heading, at 0 and +0.7 s for velocity, and at 0 and +1.0 s for direction (port). When idle the trajectory may turn at up to 100°/s; when moving there is no yaw-rate limit (port). | Keep a per-soldier ring of about 0.5 s of pelvis and heading history. Predict 1.0–1.5 s ahead by running a critically damped spring from the current velocity towards the AI's desired velocity. orangeduck uses a velocity and rotation half-life of 0.27 s. Every gait decision below reads the predicted velocity at +0.35 and +0.7 s. | weightless starts, stops and pivots; turn in place | [API][trajapi], [yk schema][ykschema], [yk traj][yktraj], [mq traj][mqtraj], [od][od] |
| **Intent predicates: IsStarting, IsPivoting, ShouldTurnInPlace** | Stops the system reacting to noise, and stops a start from interrupting a pivot. | `IsStarting` is true when the future speed is above the current speed. It is forced false while a pivot database is active, because the second half of a pivot looks like a start. `IsPivoting` compares the future trajectory direction with the current one. The threshold is lower when strafing, because 45° pivots work well there (Epic; the port uses 30° when strafing and 45° otherwise). Turn in place starts when root yaw differs from capsule yaw by more than **50°** while aiming (Epic). Reversals of ≥135° are treated as 180° turns (port). | Start: predicted speed at +0.35 s is above the current speed + 0.2 m/s. Pivot: the predicted heading at +0.7 s differs from the current velocity by more than 45° (30° in a tactical strafe) while the soldier moves faster than about 0.4 m/s. Lock out a restart for the pivot's length. Turn in place: step only above a 50° error, or on a foot-drift rule. Smaller errors are absorbed by the spine twist in the orientation-warping row. Above 135°, use the 180° two- or three-step pattern (Rocketbox `m_turn_*_180`). | unconvincing turn in place; weightless pivots | [GASP][gasp], [yk controller][ykctl] |
| **Orientation warping** | Lets one forward cycle serve every direction. The hips and legs turn towards the direction of travel while the spine counter-rotates, so the chest and rifle keep facing the target. | You list as many spine bones as the rig has. Index 0 turns least (Epic). `DistributedBoneOrientationAlpha` runs from 1 (all twist on spine bone 0) to 0 (all on the top spine bone) (Epic); the port uses 0.5. The over-rotation threshold is 90° by default in the docs (Epic), but the 5.x header gives 135° (port). Interp speed is 8/s, minimum root-motion speed 10 cm/s, and `MaxCorrectionDegrees` 180 (port). | Strafe and diagonal moves: turn the pelvis and the leg plane towards the travel direction, clamped to ±60°, and counter-rotate spine, chest and neck by 35/35/30% so the rifle stays on target. Smooth the target with `1 - exp(-8·dt)`. Past ±135° of travel relative to facing, switch to the backward gait. This is the TC 3-22.9 turret: the hips follow the feet and the upper body holds the weapon. | feet too wide or crossing when strafing; hip wiggle; floppy support arm | [warp][warp], [OW API][owapi], [mq matcher][mqmm] |
| **Stride warping** | Fixes sliding when the speed does not match the clip by scaling stride length, not playback rate. | `StrideScale = LocomotionSpeed / RootMotionSpeed`, with a clamp that the docs illustrate as 0.5–2 (Epic). The sample clamps the scale to [0, 1], so it only shortens strides, with an interp of 10/s (port). A pelvis pull-down solver uses a spring, and a max offset of 10 cm (port). The play rate is clamped to 0.85–1.15 (port). | A procedural stride generated from speed (`gait_cycle` in `src/injury.rs`) has scaling built in. The lesson is: (a) clamp stride growth and raise cadence instead, (b) when the swing leg would reach past 0.98 of leg length, pull the pelvis down with a spring (cap 8–10 cm), rather than straighten the knee or float the foot. | knees too high when running; foot gliding at high speed | [warp][warp], [yk stride][ykstride], [mq matcher][mqmm] |
| **Foot placement and foot locking** | Removes foot sliding left by blends, warps and speed mismatches. It pins a planted foot in world space and releases it only when it strays too far. | On the ground, `CR_Biped_FootPlacement`: lock when the contact curve is above **0.97**; `MaxFootPinRadius` **40 cm**; heel lift starts at 15° and is full at 25°; pelvis smoothing 0.2 s; pin blend-out 0.2 s; hyperextension limit 0.98; floor smoothing 0.05 s (port). Node defaults: plant below 60 cm/s, fully unplanted at 200 cm/s, unplant radius 35 cm, replant ratio 0.35, unplant angle 45°, replant angle ratio 0.5, max extension ratio 0.5, pelvis HeelLiftRatio (unverified, Zhihu). orangeduck: contact when toe speed is below 0.15 m/s, unlock radius 0.2 m, foot height 0.02 m, IK blend half-life 0.1 s. | Add a world-space pin on top of `walking_step`. Contact weight is 1 from heel strike until the heel starts to rise. While it is ≥0.97, freeze the ankle's world position and yaw. Release when the drift is above **0.20 m** (orangeduck), or above 0.35 m during turns and stops, or when yaw drift is above 45°. Re-plant when the foot is inside 0.35 × that radius. Blend pins out with a 0.1–0.2 s half-life. Never let knee extension pass 0.98 of the leg; drop the pelvis with a 0.2 s smoothing instead. | foot sliding and gliding; turn in place (stepping feet stay pinned) | [FP API][fpapi], [zhihu][zhihu] (unverified), [mq feet][mqfeet], [od][od] |
| **Offset root bone (visual root lags the capsule)** | Keeps feet planted when the physics capsule turns or accelerates faster than a body could. The visual root lags behind, then catches up. | Translation is *Interpolate* while moving and *Release* when stopping, airborne or in a montage. Rotation is *Accumulate*, so yaw comes only from root motion plus steering (Epic and blog). The node's default radius is 30 cm (port). The port's half-lives are 0.2 s for translation and 0.1 s for rotation. `TranslationSpeedRatio` example: 0.5 lets a 400 cm/s body release the offset at up to 200 cm/s (Epic). The mrqasuka port reads the sample's Mover graph with translation radius 0, i.e. rotation only. orangeduck: position half-life 0.1 s, rotation 0.2 s, max ratio 0.5, clamp 0.15 m. | Draw the soldier at a spring-damped copy of the simulation transform. Use a 0.1 s position half-life, clamp to **15 cm**, and release the offset no faster than 50% of the current speed, so a standing soldier never slides to catch up. Yaw: accumulate the yaw the gait produces and let it close on the simulation yaw with a 0.1–0.2 s half-life. This reads as weight in starts and stops at no animation cost. | weightless starts, stops and pivots; turn in place | [GASP][gasp], [ORB API][orbapi], [blog][orbblog], [yk graph][ykgraph], [mq matcher][mqmm], [od][od] |
| **Steering** | Bends the body's yaw towards where the trajectory will face shortly, so turns lead instead of lagging. | The sample steers towards the facing 0.5 s ahead, with a procedural time of 0.4 s and a blend of 0.1 s (port, mrqasuka). CMC uses a regular steering target of 0.4 s; Mover uses 0.2 s (port, yunikeil). Steering uses a critically damped spring and runs only above a speed threshold (port). | Pelvis yaw target = predicted heading at +0.4 s. Close on it with a critically damped spring: 0.15 s half-life for relaxed walking, **0.08–0.10 s** for tactical moves (decisive turns). Head and chest lead the pelvis as in the measured Rocketbox turns. | pivots; turn in place | [mq matcher][mqmm], [yk audit][ykaudit], [yk steer][yksteer] |
| **Inertialized transitions and blend times** | A crossfade averages two motions and the feet slide. Inertialization switches at once and decays the pose difference, so momentum is kept. | `Get_MMBlendTime`: 0.5 s on the ground, 0.2 s right after landing, 0.15 s while rising in the air (port). Pose reselect history 0.3 s (port). Notify recency 0.2 s (Epic). The foot branch blends 0.3 s between ground and air (port). orangeduck inertialization half-life is 0.1 s. | On every state change (idle → walk, walk → turn step, stand → crouch, walk → stop), store each joint's offset and velocity and decay them with a critically damped spring. Use a 0.1 s half-life for legs and 0.15 s for the spine. Do not lerp two procedural poses over 0.3–0.5 s. Procedural poses have no clip to re-pick, so 0.5 s MM blends do not transfer; use the short half-lives. | weightless transitions; foot sliding during blends; floppy limbs on state change | [MM][mm], [mq matcher][mqmm], [mq feet][mqfeet], [od][od] |
| **Distance matching (starts and stops)** | A stop lands exactly where the capsule stops, instead of skating the last half metre. | GASP replaced this with MM, but Lyra shows the idea. Stop and start curves are distance to the stop point (negative, monotonic), and the play rate is clamped to 0.75–1.25 by default (tutorial, unverified). Braking: 500 cm/s² with input held, 2000 cm/s² with no input; acceleration 800 cm/s²; friction 5 (port, CMC defaults). | Predict the stop point `d = v²/(2a)` from the braking rate. Choose the number of remaining steps `n = ceil(d / step)` and warp those steps by ≤15% so the last two plants land under the stop point. Lean back in proportion to deceleration, then let it settle. Use `m_walk_stop` and `m_run_stop` (Rocketbox) for the pose timeline. | weightless stops; foot sliding at the end of stops | [DM][dm], [Lyra][lyra], [mq char][mqchar] |
| **Pivots as planted turns** | A 90–180° direction change reads as plant, drop, rotate and push, not a slide round a curve. | There are pivot databases with left- and right-foot 180° turns, e.g. `Run_Turn_R_180_Lfoot`, and the Run Pivots database uses PCA with 4 components and 200 neighbours (port). Epic says Offset Root Bone deviates most during starts and pivots. | When a pivot is predicted, plant the outside foot (pin it), drop the pelvis 3–5 cm over 0.15 s, lean against the old velocity, rotate on the planted ball and push off with the other foot. Take the timing from Rocketbox `m_turn_{left,right}_{60,90,120,180}_to_walk`. | weightless pivots | [yk audit][ykaudit], [GASP][gasp], [RB][rb] |
| **Gait speed tables and the strafe speed map** | Gives speed in each direction a natural ceiling, and gives each gait its own database, so a walk never selects a run. | Walk 200/180/150 cm/s forward/sideways/back, run 500/350/300, sprint 700, crouch 225/200/180. The strafe map keys 0–45° as forward, 80–100° as sideways and 135–180° as back (port). A chooser limits the search to walk databases while walking (Epic). | Cap soldier speed by direction: 0.9× sideways and 0.75× backwards at a walk, 0.7× and 0.6× at a run. Pick gait parameters (cadence, lean, knee bend) per band, never by crossfading bands. | runner leaning too far (run-band lean cap) | [mq char][mqchar], [GASP][gasp] |

## Military and tactical locomotion

### What characterises it

- **Doctrine** (US Army TC 3-22.9, via a mirror of the manual):
  - Walk heel to toe. Do not overstep or cross the feet.
  - Drop the centre of mass by bending the knees, and use the knees as shock absorbers so the upper
    body and the sights stay steady.
  - Roll the foot heel to toe for the smoothest motion.
  - Keep the hips as still as possible and use the upper body as a turret.
  - Keep the muzzle downrange. Carry at the low or high ready.
  - The older FM 3-22.9 puts the low-ready barrel about 45° down.
  - Moving backwards is a reverse glide, toe to heel. [TC][tc]
- **Walking while aiming** (Talarico 2020, 24 tactical athletes, "shoot on the move" compared with
  normal walking at the same speeds):
  - Peak knee flexion is **7.1° larger**.
  - Stride is **68.6% of body height against 79.5%**, about 14% shorter.
  - Double support runs at 45% of the cycle at 1.12 m/s.
  - Over the whole study, peak stance knee flexion was 29–39°. [Talarico][tal]
  - A companion paper found that more time in double support means worse shooting on the move.
    [Talarico 2023][tal23]
- **Load** (Attwells 2006, 20 soldiers, 8–50 kg):
  - The knee's range of motion rises from 21.1° to 25.5°.
  - The trunk flexes further forward and the head moves forward. [Attwells][att]
  - Majumdar 2010 measured trunk forward lean of ≥10° with a 10.7–17.5 kg pack and rifle. [Majumdar][maj]
- **Bent-knee running** ("Groucho running") lowers vertical stiffness and the shock that reaches the
  skull, at up to +50% oxygen cost. It suits short bounds, not long runs. [McMahon][groucho]
- **Measured here: 100STYLE `Swat` against `Neutral`.** This is one actor in a CC BY 4.0 XSens set.
  I measured forward walks with a small forward-kinematics script (not kept), using the dataset's frame cuts and frames with
  constant speed and heading. They are not equal speed: Neutral walks at 0.77 m/s and Swat at 0.96 m/s.

  | feature (walk) | Neutral | Swat |
  |---|---|---|
  | knee flexion p5 / median / p95 (°) | 3–4 / 11–16 / 61–62 | **23 / 39–40 / 69–72** |
  | pelvis height (cm) | 96.9 | **94.0 (−3 cm)** |
  | trunk forward lean (°) | 2.2 | **11.7** |
  | head bob p5–p95 (cm) | 2.8 | **2.3** |
  | pelvis bob (cm) | 2.8 | 2.8 |
  | pelvis roll p5–p95, drift removed (°) | 2.0 | 2.2 |
  | ankle centre lateral spacing (cm) | 14.5 | **18.6** |
  | stride (m) / stride ÷ leg length | 1.05 / 1.20 | 1.23 / 1.41 |
  | support (left) wrist: forward of pelvis, height above pelvis, fore-aft swing (cm) | 6, −9, 20 | **54, 38, 12** |
  | thigh never behind vertical: p5 thigh angle (°) | −11 to −9 | **−2 to 0** |

  The `Swat` clip is a rifle hold: the left hand is forward at the handguard and the right hand is at
  the grip. I did not inspect it visually. In the runs, Swat holds the knee at 46–51° median (43° in
  Neutral), the trunk at 15.5° (11.9°) and the pelvis 3 cm lower. The run bob numbers changed between
  filter settings, so I do not report them.

### Clip sources for this style, and their licences

| Source | Clips that fit | Licence: can we ship it? Can we keep raw files in an open repo? |
|---|---|---|
| **100STYLE** (Mason et al. 2022) [Zenodo][100z], [page][100p] | `Swat_{FW,FR,BW,BR,SW,SR,ID,TR1}` is about 491 s (29,451 frames at 60 fps) of rifle-hold locomotion in every direction, with idle and transitions. Also `BentKnees`, `Crouched`, `March`, `Proud`, `Rushed`, `StartStop`, `Neutral`. | **CC BY 4.0**: yes to both, with the credit "The 100STYLE Dataset – Ian Mason". The `local-phases` code is research-only, so do not use it. |
| **CMU mocap** [index][cmui], [site][cmu] | `20_06/07`, `21_06/07` soldiers march; `17_03/04` stealthy walk; `77_14/15/29/30/32` creeping; `136_09–12` crouched walk forwards and backwards; `79_96`, `80_03` shooting a gun; `16_08/57` run/jog sudden stop; `81_04` brisk walk; `82_09` confident walk; `69_42–67` sidestep and turn. | CMU: "free for all uses" and may go into commercial products, but the data may not be resold, even converted. Keeping it in a repo is fine. |
| **Microsoft Rocketbox** [repo][rb] | No rifle clips among the 471 animations. Usable for structure: `m_walk_{fast,slow,neutral}*`, `m_run_{neutral,fast,slow}*`, `m_{walk,run}_{start,stop}`, `m_walk_to_run`, `m_run_to_walk`, `m_turn_{l,r}_{60,90,120,180}` plus `_to_walk`, `m_crouch_{in,out,idle}`. | **MIT**: yes to both. |
| **Mixamo** (Adobe) [FAQ][mixfaq], [forum][mixforum] | Rifle locomotion packs: walk, run, strafe, turn, aim. | The FAQ allows royalty-free commercial use, including games, with no credit. Adobe forum answers add that raw character or animation files may not be redistributed, free or paid, and that the content may not train ML. Whether files a player can extract from a shipped game count as redistribution is still unanswered (forum thread, Dec 2026). **So: shipping baked into the game is probably fine, but do not commit raw Mixamo FBX files to an open repo.** The redistribution rule is in forum posts, not in a formal terms page I could verify. |
| **Quaternius UAL 1/2** [UAL][ual] | Locomotion in 8 directions and pistol clips. I found no rifle locomotion (unverified). | CC0. |
| MoCap Online "Military Rifle" | A full rifle set. | Commercial, so it is a visual reference only. |

### How the style maps onto our gait (numbers to start from)

Model a `tactical` blend weight `τ` (0 = relaxed, 1 = tactical advance) next to `crouch`:

- **Pelvis height:** −3 cm at τ = 1 (Swat), up to −8 cm for a deliberate glide. A hip-drop
  cap of 8 cm (`MAX_HIP_DROP`) fits the glide.
- **Stance knee:** never below **20–23°** flexion while moving at τ = 1 (Swat p5 is 23°; Neutral is 3°).
  Keep the median around 40°. Swing peak stays at about 70°, the same as a normal walk, so do *not* lift
  the swing knee higher. So for knees that look too high when running, the swing peak should stay
  at the 72–81° p95 of the runs while the *stance* knee deepens.
- **Thigh:** at τ = 1 the rear thigh stops at vertical (p5 thigh angle about 0°, against −10°).
  Shorten push-off by about 30% rather than lengthening the reach.
- **Trunk lean:** +10° at a tactical walk and 15° at a tactical run. That is a **15° ceiling** for
  running with a rifle, above the measured Neutral run (12°). Leaning further reads as a runner
  leaning too far.
- **Vertical bob:** head bob 2.3 cm against 2.8 (−20%). Reduce the pelvis-to-head bob transfer with
  neck and spine compensation rather than flattening the pelvis.
- **Hip motion:** keep the roll at about ±1.1° walking (p5–p95 2.2°). This is below the Rocketbox
  ±2.6–4°; the two measures are not strictly comparable. Keep the hips quiet as doctrine says; a
  larger roll reads as hip wiggle.
- **Base width:** ankle centres **15–19 cm** apart laterally. Wider than 19 cm reads as feet too
  wide; the feet must never cross.
- **Stride:** at low ready, keep `gait_cycle` (it matches Swat: 1.23 m at 0.96 m/s). When aiming
  while moving, multiply the stride by **0.86** (Talarico) and keep double support ≤45%.
- **Foot roll:** keep the heel strike with the toes up (a strike pitch of 0.2–0.4 rad) and a full
  roll to the ball. For backward steps, reverse it: toe first.
- **Support arm:** pin the support hand to the handguard by IK, so it is never free-swinging. Hold it
  about 54 cm forward of and 38 cm above the pelvis. Allow ≤12 cm of fore-aft travel (p5–p95) from
  trunk motion only, so the support arm never looks floppy.
- **Turns and braking:** use a steering half-life of 0.08–0.10 s, turn in place past 50°, pivot past
  30–45°, and inertialize transitions at a 0.1 s half-life. Brake hard at around 6–8 m/s² (unverified
  human estimate; GASP's 20 m/s² no-input braking is gamey), with a 3–5 cm pelvis drop and a short
  backward lean on the final plant.
- **Motion matching:** use 100STYLE `Swat` as the whole locomotion database, with `Neutral` and
  `Rushed` for relaxed and hurried moods, and drive the style with τ through the chooser, not by
  blending.

## Motion matching from Rocketbox, CMU and 100STYLE: is it realistic?

**Data.** orangeduck's demo database is about 4 minutes of LAFAN1 (run 6,996 and walk 7,711 frames plus
an idle). It is supersampled to 60 fps and mirrored, which gives about 60k frames. We cannot use LAFAN1
itself (CC BY-NC-ND). 100STYLE `Swat` alone is 8.2 minutes at 60 fps (29,451 frames, about 59k
mirrored): the same size, covering all directions, idle and transitions. That means "only Rocketbox and
CMU" is not our only option. To it we would add:
- Rocketbox's roughly 25 structured clips: starts, stops, turns of 60–180° and walk/run changes, at
  30 fps.
- CMU `69_*` turns and `16_08/57` sudden stops.

This is a realistic size for MM.

**Features** (start from [orangeduck][od], then add GASP's choices):
- Features: left and right foot position (6), foot velocity (6), hip velocity (3), 2D trajectory
  positions at +0.33, +0.67 and +1.0 s (6), and 2D directions (6). That is 27 floats, with weights
  0.75 / 1 / 1 / 1 / 1.5.
- GASP's trajectory samples are at +0.35 and +0.70 s, with heading channels. Epic's doc example
  weights the trajectory 3× against the pose. [MM][mm]
- Normalise each feature by its standard deviation divided by its weight.

**Runtime.**
- Search every 0.1 s, or at once on a large input change.
- A brute-force search with AABB pruning over 60k×27 floats (6.5 MB) is enough for 16 soldiers at
  10 Hz. Give distant soldiers a sparse roster at a lower rate; the GASP port does this past 9 m, every
  3rd update (port).
- Inertialize at a 0.1 s half-life.
- Keep the simulation-bone adjustment at a 0.1/0.2 s half-life with a 0.15 m clamp.
- Foot IK lock at a 0.2 m unlock radius.
- Contacts = toe speed below 0.15 m/s, median-filtered.

**Work.**
- Offline: a Python pipeline that trims 100STYLE by `Frame_Cuts.csv`, retargets the 28-bone XSens
  skeleton and the Rocketbox Biped onto our rig, mirrors, labels contacts and builds the feature
  database.
- Runtime: a Rust port of `database.h`, the search and inertialization (about 1.5k lines of C++ in
  orangeduck), plus a layer for Bevy. MM drives the pelvis, legs and spine. The rifle arms, head aim,
  injuries, crouch, prone and crawl stay procedural.
- Estimate: 2–4 weeks (my estimate, unverified).

**Risks.**
- XSens inertial capture drifts and slides, so foot locking is mandatory anyway.
- One actor means 16 soldiers move alike. We need procedural variation on top: cadence ±5%, lean ±2°,
  arm hold.
- The rifle in `Swat` is imaginary, so the hands must be re-solved on our weapon.
- Injured gaits would need their own data or stay procedural.

**Verdict.** The five changes below help either way, and all but the last keep the procedural system.
Build a one-week MM spike on `Swat` (forward, back, sidestep, starts, stops) before committing. If
the spike beats the tuned procedural gait in a side-by-side capture, move walk and run to MM and keep
everything else procedural.

## Recommended changes, in order

Recommended on 2027-01-01, before the first character release. The locomotion rebuild is tracked in
[#1113](https://github.com/obeleh/firstcontact/issues/1113).

1. **World-space foot locking with release and replant** (the foot-placement row). Lock at contact ≥0.97,
   release at 0.20 m drift (0.35 m in turns and stops) or 45° of yaw, replant inside 0.35 × the radius,
   blend pins out at a 0.1–0.2 s half-life. Cap the knee at 0.98 of leg length and drop the pelvis on a
   0.2 s spring. Fixes sliding and gliding and steadies turn-in-place steps.
2. **Predicted trajectory plus a lagging visual root plus steering** (the trajectory, offset-root and
   steering rows). Use a 1.0–1.5 s spring prediction (0.27 s half-life). Draw the body on a 0.1 s
   half-life spring clamped at 15 cm, and steer the pelvis towards the heading at +0.4 s (0.08–0.10 s
   half-life when tactical). Adds weight to starts, stops and pivots and makes turns decisive.
3. **Tactical style parameters from 100STYLE `Swat` and TC 3-22.9.** Stance knee ≥20° (median 40°),
   pelvis −3 cm, trunk +10° walking and ≤15° running, head bob −20%, pelvis roll about ±1.1°, ankle
   spacing 15–19 cm, support hand pinned to the handguard with ≤12 cm travel. Covers knees, lean, hip
   wiggle, feet width and the floppy arm.
4. **GASP's intent thresholds with inertialized transitions.** Turn in place past 50°, pivot past 45°
   (30° when strafing), 180° handling past 135°, orientation-warp strafes up to ±60° with spine
   counter-rotation, and a predicted stop point with ≤15% step warping. Every state change inertializes
   at a 0.1 s half-life, never a 0.3–0.5 s crossfade. Makes turns read as deliberate and gives pivots and stops weight.
5. **A one-week motion-matching spike on 100STYLE `Swat` (CC BY 4.0) using orangeduck's MIT code**
   (27-float features, 0.1 s search, 0.1 s inertialization). It decides whether walk and run move to MM
   or stay procedural.

[yt]: https://www.youtube.com/watch?v=4ag7fSlEeKA
[gasp]: https://dev.epicgames.com/documentation/unreal-engine/game-animation-sample-project-in-unreal-engine
[mm]: https://dev.epicgames.com/documentation/unreal-engine/motion-matching-in-unreal-engine
[warp]: https://dev.epicgames.com/documentation/en-us/unreal-engine/pose-warping-in-unreal-engine
[owapi]: https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/AnimNode_OrientationWarping?application_version=5.5
[trajapi]: https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/PoseSearchTrajectoryLibrary?application_version=5.4
[fpapi]: https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Plugins/AnimationWarpingRuntime/FFootPlacementPlantSettings
[orbapi]: https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/AnimationWarpingRuntime/FAnimNode_OffsetRootBone
[orbblog]: https://stevemiddleton.ca/posts/offset-root-bone-node-in-unreal/
[zhihu]: https://zhuanlan.zhihu.com/p/2061559898148807680
[dm]: https://dev.epicgames.com/community/learning/tutorials/KJ1RX/unreal-engine-why-locomotion-blends-slide-in-unreal-sync-markers-curves-and-distance-matching
[lyra]: https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-in-lyra-sample-game-in-unreal-engine
[yk]: https://github.com/yunikeil/Godot-Motion-Matching-GASP
[ykschema]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/pose_schema.gd
[yktraj]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/cmc_trajectory.gd
[ykctl]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/controller.gd
[ykstride]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/stride_warping.gd
[ykgraph]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/anim_graph.gd
[yksteer]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/mechanics/character/full_body/steering.gd
[ykaudit]: https://github.com/yunikeil/Godot-Motion-Matching-GASP/blob/HEAD/docs/ue59-audit.md
[mq]: https://github.com/mrqasuka/godot-motion-matching
[mqmm]: https://github.com/mrqasuka/godot-motion-matching/blob/HEAD/scripts/motion/motion_matcher.gd
[mqtraj]: https://github.com/mrqasuka/godot-motion-matching/blob/HEAD/scripts/motion/transform_trajectory.gd
[mqfeet]: https://github.com/mrqasuka/godot-motion-matching/blob/HEAD/scripts/motion/foot_placement.gd
[mqchar]: https://github.com/mrqasuka/godot-motion-matching/blob/HEAD/scripts/character/gasp_character.gd
[od]: https://github.com/orangeduck/Motion-Matching/blob/main/controller.cpp
[rb]: https://github.com/microsoft/Microsoft-Rocketbox
[tc]: https://idoc.pub/documents/tc-3-229-rifle-and-carbine-3no7w8j80gld
[tal]: https://etd.ohiolink.edu/acprod/odb_etd/ws/send_file/send?accession=osu1584969248680825&disposition=inline
[tal23]: https://pubmed.ncbi.nlm.nih.gov/37490790/
[att]: https://pubmed.ncbi.nlm.nih.gov/17050392/
[maj]: https://pubmed.ncbi.nlm.nih.gov/20496244/
[groucho]: https://doi.org/10.1152/jappl.1987.62.6.2326
[100z]: https://zenodo.org/records/8127870
[100p]: https://www.ianxmason.com/100style/
[cmui]: https://github.com/una-dinosauria/cmu-mocap
[cmu]: http://mocap.cs.cmu.edu/
[mixfaq]: https://helpx.adobe.com/creative-cloud/faq/mixamo-faq.html
[mixforum]: https://community.adobe.com/questions-696/mixamo-licence-animations-in-a-published-app-1660866
[ual]: https://quaternius.com/packs/universalanimationlibrary.html
