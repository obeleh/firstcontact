# Round 24 · Named review

Act as an independent tactical shooter animation director. Work read-only,
offline. The PM collects the blind response separately first. Leave that
response sealed. Evaluate only the current evidence under @ROOT@.
Read every listed sheet at full size. Use the videos to check movement at
normal speed, quarter speed and on adjacent frames. Ignore the camera player's
own equipment. Cite any file you could not inspect as unseen.

## Main recording · 0.9

Score the unbroken action as its own item. Review sequence/index.html and
all nine sequence/{rifleman,veteran,ghillie}-{gameplay,side,close}/take.mp4
files and the events.jpg beside each. The side and close cameras follow the
soldier. The gameplay observer stays put. In the synchronized three-panel
movies the order is rifleman, veteran, ghillie. For precise frames use
measurements.json and trace.jsonl beside the take. Index 0 is game frame 151
and one step is 1/30 s. The event labels are checks to perform, not proof.

Check advance at low ready, notice and change of gaze, braking on uneven
ground, decisive turn, shoulder, shot, lowering, breathing pause, reload
onset, hit, loss of support and downhill landing. Check the hands, sling,
muzzle, stock, elbows, loaded boots and face through transitions. The gaze,
trigger, interruption and death are staged. Do not infer perception, a
complete reload, live ballistics or a first-person death from this sequence.
Report the six dimensions and an overall sequence score per take. Keep the
minimum visible score and responsible take and frame for each dimension and
the overall sequence. A broken transition in any view blocks sign-off.

## Remote weapon actions · 4.4

Review actions/index.html and all twelve actions/{reload,magazine,bolt,throw}-rifleman-{close,side,gameplay}/take.mp4
files and their events.jpg sheets. These are separate fixed-clock observer takes
through the snapshot codec. Compare a partial reload with the empty magazine
swap. Check old magazine release, pouch retrieval, insertion and return to grip.
Follow the M24 hand and handle through lift, pull, push and lock. Check the
grenade in the hand, wind-up, release, follow-through and rifle recovery.
Identify the weakest view and timestamp per action. Score visible movement
under actions. Mark obscured contact unseen. These takes do not show grenade
flight, live network latency or the other two soldier variants.

## Movement standard · 0.6 and 0.7

Open all three local UE5 Game Animation Sample Project sheets. GASP is the
10 standard for locomotion. Use @REFS@/pivot.png for braking, transfer of
support and head lead, @REFS@/coat.png for turn follow-through and garment
inertia, and @REFS@/traverse.png for contact on changing ground. Compare the
sequence directly. Separate the military character score from movement
quality. Account for weapon load and speed. Mark unmatched vaults, climbs,
starts or stops unseen. Keep these references local.

@RUBRIC@

## Supporting evidence

Open each named sheet. Each motion sheet also has a full-rate movie with
the same stem in motion/. Times are relative to the beginning of that take.

- variants.png shows rifleman, ghillie, veteran, then a group at 8 m.
- ready-stance.png and sixteen.png show the ready group and populated range.
  Fixed-clock footage cannot establish performance or bone LOD budgets.
- stances.png, prone-boots.png and hitboxes-crouch-prone.png cover crouch,
  prone, boots from behind and server volumes. Check mismatch on each side.
- binoculars.png shows carry, raised and raised with volumes. Inspect
  helmet-back.png, wrist.png and antenna.png for neck, grip and attachments.
- face-in-game.png shows veteran at rest, head hit, then rifleman.
  face-shapes.png rows show jaw, smile, effort and rifleman jaw.
  face-motion.png samples the veteran at 0.9 m over four seconds.
- stagger.png shows held chest reactions. Watch death-front.png,
  death-back.png and death-side.png for handoff, impact and settling.
- walk-motion.png and run-motion.png show side crossings at 1.4 and 3.5 m/s.
  Inspect walk-front-motion.png and walk-feet.png for sway and sole drift.
- turn-ghost.png pairs a 90° turn with a synchronized mocap skeleton.
  Check the second plant in turn-in-place.png and turn-feet.png.
  start-turn-stop.png shows stand, turn, walk and brake. aim-sweep.png
  shows horizontal aim. Track contact and weight through each change.
- ghillie-head.png, ghillie-approach.png, ghillie-run.png and ghillie-wind.png
  show head detail, frontal walk, side run and wind. Track individual ends.

## Response

Preserve the eight round 23 categories. Score continuity (joint deformation
and volume), face (proportions, attention, blink and reaction), locomotion
(traction, pivots, starts and stops), aim (spine, clavicles, cheek and grip),
actions (fingers, carried items and weapon handling), reactions (direction,
handoff and falls), secondary (gear, garment, hood, antenna and strips), and
fairness (visible hit-volume agreement). Also score sequence and military
posture separately. Explain the gap to 8.5 for each row below target.

Use @REFS@/../rocketbox-techniques.md for measured human ranges and
@REFS@/../references.md for local techniques as needed. After evaluating the
current set, reconcile each of the 54 previous defects with the first complete
object in @REFS@/../judge23/out.json. The file may repeat the result. List
previous IDs as fixed only on comparable visible evidence. Record remaining
and new defects worst first, one per line, with file, tile or timestamp,
body part, side, estimated magnitude and plausible target range. Keep
unverified prior defects in unseen. Avoid quotas and generic advice.

Return one JSON object with scores, overall, gaps, fixed, defects, unseen,
takes, lowest, plausibility, violations, improvements and next. Use a scores
object with continuity, face, locomotion, aim, actions, reactions, secondary,
fairness, sequence and military_posture. Key takes by actor-view with contact,
weight, responsiveness, military_posture, expression, continuity, overall,
evidence, unseen and plausibility. Include all nine takes. Give exactly three
improvements with change, where, defect numbers and a check on the next
recording, then five ordered priorities in next. No sign-off with a failed
or unseen gate. PM still checks the joint and gait tests, face comparison
and frame-by-frame review independently.
