# Soldier profiles

Copy a JSON file here, give it a unique file name and restart the game.
The file stem is the profile name. To preview one soldier in a range shot,
set `FC_PARADE_PROFILE=operator` and `FC_PARADE_COUNT=1` alongside
`FC_SHOT` and `FC_SHOT_GAIT`. The override applies only to the offline
parade. For four repeats of a mixed group, use
`FC_PARADE_PROFILE=rifleman,ghillie,veteran,operator` and `FC_PARADE_COUNT=16`.
The list cycles by soldier ID. `FC_PARADE_FIRST` offsets both the starting
ID and the idle seed. Hold it constant to compare profiles on the same soldier.

The live rotation is rifleman, ghillie, veteran, repeated by peer ID starting
at 1. Dummies start at index 0. No profile ID is transmitted. The three
live bodies and walk parameters must match the rifleman fit compiled into
simulation and rewind. Extra files can vary both without changing play.
Bad profiles fail during client startup, even when unselected.

## Schema 1

Use metres (`_m`), seconds (`_s`), radians (`_rad`) and cycles per second
(`_hz`). A pair of numbers for a range means **[base, span]**. For example,
`[6, 8]` draws from 6 to 14 seconds. This preserves the seeded float calculations.

- `sources` lists source names in `tests/fixtures/motion/reference.json`.
  Use the source's units, licence, skeleton and frame rate there. The fixture
  and `paths.json` use FC joint names such as `pelvis`, `head` and `left_ankle`,
  Y up, forward −Z, left −X. Convert fixture angles from degrees to radians.
- `body` uses the fixture's standing measurements. `height_m` and
  `leg_length_m` measure ground to crown and hip. `hip_width_m` and
  `shoulder_width_m` measure joint spacing. Scale vertical lengths together
  and widths together to fit the shared bind pose. For a reference distance
  such as ankle lift, multiply by target leg length divided by the clip's
  measured leg length. Angles and times stay in their own units.
- `head.scene` and `kit.vest_scene` are independent zero-based scenes in
  `kit/torso.glb`. `head.face`, `mouth` and `eyes` (left, right) name nodes
  in that head scene. `shapes` selects `arkit52`, the ordered final 52 face
  targets. The mouth follows `jawOpen`. `double_sided` disables face culling
  for a shared scan. `neck_linear` is linear RGB at the cut under the jaw.
- `kit.carrier` names the vest mesh that flexes with the belt.
  `ripstop_srgb` tints the uniform (RGB, 0–1). `knit_collar`, `radio_whip`
  and `strap` attach the collar, antenna and loose webbing.
  `ghillie.hood`, `cape` and `legs` enable the shared strip sets separately.
  Legs include burlap trousers. All three sets together fit the 900-strip budget.
- `gait` controls walk amplitudes. `pelvis_roll_rad` and `shoulder_turn_rad`
  are peaks to either side. `shift_m` is lateral travel plus an additional
  `mid_stance_m` over the planted boot. `forward_vault_m` adds to the
  shared vertical rise when walking forward. Foot contacts and stride phase
  follow the simulation.
- `turn` sets step duration `step_s`, peak `lift_m`, yaw `trigger_rad`,
  lookahead `anticipate_s` and maximum step `reach_rad`. `outside_arc` and
  `inside_arc` are fractions of the step carried ahead at mid-swing.
  `pelvis_lag` is the fraction of planted-foot yaw retained by the hips.
  `shift_m` is sideways travel at full load.
- `idle` draws ranges for `load` (weight on the favoured foot, 0–1),
  `shift_period_s`, `shift_depth_m` and `breath_hz`. `sink_m` and `yaw_rad`
  are symmetric limits on knee sink and trunk yaw. Add `sink_bias_m` to
  the seeded sink, positive down. `scan_rate` multiplies head scan speed.
  `muzzle_rad` draws a low-ready depression at rest, before lean and breathing.
- `movement` affects the displayed soldier. At a tactical walk,
  `tactical_drop_m` lowers the hips and `tactical_dip_rad` sets the base
  rifle depression. Signed `stride_reach_m` shifts only the free boot
  along the travel direction. These adjustments fade as the sights come
  up. A `brake_rate` above 1 settles the lean faster during deceleration.
  `recovery_s` is the exertion decay time constant. After one time constant
  at rest, about 37% of the starting effort remains.
- `face_driver.fixation_scale` multiplies the time between gaze shifts.
  The mouth follows the body's breathing phase and effort. A standalone
  face preview uses `face_driver.breath_hz` when the body clock is absent.
- `face_driver` sets eye `rest_pitch_rad`, full lid travel `lid_pitch_rad`,
  resting blink weight `lid_drift`, interval range `blink_gap_s`, and
  `jaw_open` for the resting breath. The remaining 0–1 weights are idle
  peaks for outer and inner brow lift, brow lowering, squint, cheek lift,
  lower lip roll and lip press.

Run `cargo test -p fc-client --lib -- character_profiles --nocapture`
to check assets and compare the fitted walk with the closest source clip.
