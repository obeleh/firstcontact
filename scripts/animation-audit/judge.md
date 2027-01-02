# First Contact · Named review

Candidate commit `@COMMIT@`. Confirm it against manifest.json before scoring.
The packet root is the directory that contains this prompt, @ROOT@. Work
read-only and offline, with no web search. Keep all reference media local.
Act as the independent animation and character art director signing off
third-person soldiers in a flagship tactical shooter. @PREVIOUS_SCORE@ Score
only the current build, on what you can actually see.

The PM runs blind/prompt.md separately first. Leave that assessment sealed:
do not look for its key or its response. Inspect every listed sheet at full
size, region by region. Check each action at normal speed, quarter speed and
on adjacent frames around every transition. Use the full videos whenever a
tile is cropped or unclear. Ignore the observer's own gloves, gun and optics.
Left and right are the soldier's anatomy. Empty end cells are padding. Motion
times are seconds from the start of each take. Frame indices start at zero at
30 Hz. In sequence, action and supplementary traces, subtract 151 from the
frame counter to get the zero-based index. A/B labels already show seconds.

## Changes to verify

These come from the change log. Check each one on the footage and give no
credit on the strength of the log alone.

@CHANGES@

## Accepted limits

The owner accepted these limits and tracks each in a GitHub issue. Do not
score them again and keep them out of defects, unless this build makes one
visibly worse than the previous round. Then report it as a defect with the
issue number and say what got worse.

@LIMITS@

@NEW_EVIDENCE@

## Main recording · 0.9

Open sequence/index.html. Watch each of the nine
sequence/{rifleman,veteran,ghillie}-{gameplay,side,close}/take.mp4 files
beside its events.jpg. One soldier advances at low ready, notices something,
changes gaze, brakes, turns, shoulders the rifle, fires, lowers it, recovers
breath, starts a reload, takes a hit and falls across uneven ground. The
gameplay observer stays put. The side and close cameras follow the soldier.
In the combined three-panel movies the order is rifleman, veteran, ghillie.
Use measurements.json and trace.jsonl beside each take to find transitions.
The event labels are checks to perform, not proof. The gaze, trigger,
interruption and death are staged: do not infer perception, a complete
reload, live ballistics or a first-person death from this sequence.

Score the sequence as its own item. For every take give contact, weight,
responsiveness, military_posture, expression, continuity and overall. Check
the hands, sling, muzzle, stock, elbows, loaded boots and face through every
transition. Record the minimum visible result for each dimension and overall
with the responsible take and time. Preserve ties. The weakest visible view
controls. A broken transition in any view blocks sign-off.

## Movement standard · 0.6 and 0.7

The local UE5 Game Animation Sample Project (GASP) footage is the 10 for
locomotion. Open @REFS@/pivot.png for braking, plant, redirection and head
lead, @REFS@/coat.png for walking and turn follow-through with garment
inertia, and @REFS@/traverse.png for weight transfer over changing support.
Compare the sequence and the five side-by-sides gasp-walk.jpg,
gasp-start.jpg, gasp-stop.jpg, gasp-turn.jpg and gasp-pivot.jpg directly.
pivot.jpg is the whole take behind gasp-pivot.jpg: a run at 3.23 m/s, a
braking 180° turn and the run back.
Each pair reads FC left and GASP right, two pairs per row, 0.10 s apart. The
two clocks belong to separate sources. Compare shared phases only. GASP's
push-off and braking during a redirection are partial analogues for a start
and a stop. A standing start, a full halt, a vault or a climb cannot be
inferred: mark them unseen. Account for speed, turn angle, clothing, camera
and rifle load.

Score military posture independently of movement quality. Keep the movement
physically credible.

## Supporting evidence

- The still sheets: variants.png shows rifleman, ghillie, veteran, then a
  group at 8 m. ready-stance.png and sixteen.png show the ready group and the
  populated range. stances.png, prone-boots.png and hitboxes-crouch-prone.png
  cover crouch, prone, boots from behind and the server volumes. binoculars.png
  shows carry, raised, and raised with volumes. helmet-back.png, wrist.png and
  antenna.png show neck, grip and attachments. face-in-game.png rows show the
  veteran at rest, a head hit and the rifleman. face-shapes.png rows show jaw,
  smile, effort and rifleman jaw. stagger.png shows held chest reactions.
- The motion sheets each have a full-rate movie with the same stem in
  motion/. walk-motion.png and run-motion.png cross at 1.4 and 3.5 m/s;
  walk-front-motion.png and walk-feet.png show sway and sole drift.
  turn-ghost.png pairs a 90° turn with a synchronized motion-capture skeleton
  (white trunk, blue left, orange right). turn-in-place.png and turn-feet.png
  show the second plant. start-turn-stop.png shows stand, turn, walk and
  brake, and aim-sweep.png the horizontal aim. death-front.png,
  death-back.png and death-side.png show the three directional standing
  falls, and death-standing.jpg the front fall frame by frame.
  ghillie-head.png, ghillie-approach.png, ghillie-run.png and
  ghillie-wind.png show head detail, frontal walk, side run and wind. face-motion.png samples the veteran at 0.9 m over
  four seconds.
- Remote weapon actions: open actions/index.html and the twelve
  actions/{reload,magazine,bolt,throw}-rifleman-{close,side,gameplay}/take.mp4
  files beside their events.jpg sheets. These are fixed-clock observer takes
  through the snapshot codec. Compare the partial reload with the empty
  magazine swap: old magazine release, pouch retrieval, insertion and return
  to grip. Follow the M24 hand and handle through lift, pull, push and lock.
  Check the grenade in the hand, wind-up, release, follow-through and rifle
  recovery. reload-standing.jpg is the empty-magazine close view.
  pin-pull.jpg, grenade.jpg and grenade-side.jpg cover the pin pull and the
  release; check the safety lever, loose fingers and the exact release. These
  takes do not show grenade flight, live latency or the other two soldiers.
- Supplementary takes: each sheet stem has its film, inputs and trace in
  supplement/<stem>/. reload-prone-low.jpg shows the magazine well and
  reload-prone.jpg the support side: check whether the replacement actually
  reaches the well in the glove, since ammo counts alone cannot prove
  contact. binocular-cycle.jpg shows raise, lower and stow. m18.jpg and
  sopmod.jpg show aim and fire; launcher.jpg and launcher-side.jpg the whole
  launcher cycle from two angles, with the shot at 1.07 s and the reload
  request at 1.20 s: check the case, helmet, chest, shoulder and glove through
  the return. ghillie-run-full.jpg keeps the boots clear of the observer's
  weapon.
- Deaths and stance changes: death-running.jpg, death-crouched.jpg,
  death-prone.jpg, death-stairs.jpg and death-reload.jpg. Watch the hands and
  sling after support is lost. prone-return.jpg drops prone at 0.20 s and
  stands up at 2.35 s through the game's own stance input: inspect both
  transitions frame by frame.
- Stress takes: stress-movement.jpg shows start cancellation, restart, a
  curve and a reversal; stress-weapon.jpg high and low aim, recoil and an
  interrupted reload; stress-crawl.jpg a wounded crawl with a second hit.
  Judge ghillie-walk.jpg, ghillie-run-full.jpg and ghillie-crawl.jpg on their
  own.
- Speech and the line: audio is off. speech-1m.jpg and speech-5m.jpg show
  the veteran saying "Contact front, move back" at 1 m and 5 m, with extra
  samples around a real blink. The far view is magnified. Inspect the whole
  16-soldier mixed-line.jpg before comparing individual poses.

@AB@

## Scores and plausibility

A 10 holds up to close inspection in a shipped AAA tactical shooter. At 8.5
a player notices no defect at game distance.

@RUBRIC@

Human anatomy and measured motion take priority over the numbers. No
sign-off with a failed or unseen gate. The PM checks the joint and gait
tests, the face comparison and the frame-by-frame review independently.

@NOTES@

## Response

@PREVIOUS@

Record remaining and new defects worst first, one observation per line.
Keep unverified earlier defects in unseen. Avoid quotas and generic advice.

Return one JSON object and nothing else, with these fields:

- scores with continuity, face, locomotion, aim, actions, reactions,
  secondary, fairness, military_posture and sequence; overall as a separate
  number; gaps keyed by category.
- takes keyed by actor-view, all nine, each with the six sequence dimensions,
  overall, evidence, unseen and plausibility. lowest, plausibility,
  violations, unseen and fixed at the top level.
- defects as numbered strings in the format
  `#N | image and tile or seconds | part or item, anatomical side and view | visible fault with estimated size, angle or timing → plausible correction range | prior ID, issue number or new`.
  For example: `#N | walk-front-motion.png, 0.40 s | right boot, front |
  lateral drift of about 8–10 cm during loaded contact → keep drift within
  0–1 cm until heel release | new`.
- improvements: exactly three, chosen for impact per effort. Each has change
  with a numeric direction or timing range, where naming one part or system
  and one scene, defects with the current defect numbers, and check saying
  what the next capture must show.
- next: five ordered priorities towards 10.

@INVENTORY@
<!-- block ab -->
## Comparison with the baseline

Open ab/index.html. The baseline `@BASELINE@` is above the candidate on the
sheets and on the left in the movies. Both builds use the same map data,
scripted controls, camera requests and frame names. ab/faces.png compares the
veteran at 1.1 m and 3 m, then jaw, smile and blink, at 180°, 150° and 125°.
Check the start, turn, stop, sight lift and the directional deaths. The
unsuffixed event sheets show adjacent frames; use the real-time and
quarter-speed movies for context. @AB_TRACES@ The baseline is comparison
only: score the candidate, and report any regression against it as a defect.
<!-- end -->
<!-- block new-evidence -->
## New evidence

These evidence groups are new in this judge set: @GROUPS@. Score them as
separate rows first. Keep them out of scores and overall, and return
new_evidence keyed by group, each with its own scores, overall and gaps.
Their defects still go in defects, marked with the group.
<!-- end -->
<!-- block previous -->
Reconcile every earlier defect against previous-out.json in the packet root,
the previous round's result with @DEFECTS@ defects. List an earlier ID as
fixed only on comparable visible evidence. Carry unresolved ones into defects
with their current size and cite the prior ID.
<!-- end -->
