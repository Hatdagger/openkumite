# Virtua Fighter 4 Evolution completion

Target agreed on 2026-12-05: reproduce the original USA PS2 Evolution game
(SLUS-20616), including combat, menus, Arcade, Quest, Training, saves, and
audiovisual presentation. Gameplay accuracy takes priority. Supported targets:
macOS, Windows, Linux, Android, and playable browser VF4. Development and
original-game comparisons currently use macOS; the user subsequently required
browser gameplay and the preinstalled Android emulator for integration checks.

Architecture confirmed by the user: a native, high-level port in OpenKumite,
not an emulator or a recompilation of PS2 machine code. Reverse engineering
establishes the rules; the converter exports assets and declarative game data;
OpenKumite implements the behavior in its own simulation and presentation code.
PCSX2 is an optional development reference for measurements, never a runtime
dependency of the port.
The implementation must be our own Rust code. Optimize measured costs while
preserving the observed gameplay rules; performance gains need measurements.

Completion requires implemented behavior and evidence against the original;
exporting a table or passing the existing combat fixtures alone is insufficient.
The user requires graphics at least as good as the original: compare models,
animation, stage geometry, materials, lighting, effects, camera, and UI against
matched PS2 reference scenes. Higher resolution alone does not satisfy this.
Show a tested playable demo when the full milestone is complete.

Host resource constraint (2026-12-06): aim to keep total macOS RAM usage below
95%. Run conversion, builds and graphical checks sequentially; use limited
build parallelism. The local `target/vf4-run/memory-guard.py` checks host memory
and job headroom before starting, then terminates its own process group at 93%
to leave a margin. It cannot guarantee that unrelated host allocations remain
below the limit. At 00:15 Dubai time the host reported about 31/32 GiB used,
including 29 GiB wired, despite all emulator/engine/converter processes having
exited. Heavy validation must wait for host memory to recover.

## December 14, 2026 — PS2 controls and contact timing

The reference is the US Evolution disc (SLUS-20616), its executable and PCSX2
captures. The older entries below describe earlier builds.

- **Controllers.** The default mapping from `loGetKeyMapOnce` (`0x193b20`)
  and both saved PS2 key maps gives punch on Cross and Triangle. The four
  shoulders supply P+G, P+K, P+K+G and K+G. The main menu uses Cross/Circle
  to confirm and Triangle/Square to cancel (`0x2591c8` and `0x259654`).
  The selector accepts attack and guard buttons (`0x23d1f4`). The
  [control table](../README.md#assets) lists PlayStation and Xbox equivalents.
  A held confirm button no longer counts as the first punch in Command
  Training. A fresh press of a different button still works immediately.
- **Versus.** The selector starts at 5,940 ticks (`0x23d804`). Either profile
  menu pauses the shared timer. Each controller manages its own choice,
  including separate records when both players choose Dural. The unlocked
  Dural slot remains an OpenKumite option. The timer fits above her portrait.
- **Command Training.** Changing exercises with L2/R2 in `cmtrCpudemoDisp`
  (`0x328958` and `0x328a04`) delays the first player input by one tick.
  Automatic repeats use the usual countdown. With that entry path, Akira 106
  matches both motion IDs and counters across all 103 captured frames.
  `entCmdTrnNoActCheck` (`0x2d34c4` through `0x2d35f8`) checks whether the
  previous gap exceeded 1.5 m before placing the fighters. In a response
  exercise the held part of `CM_F_F` can continue through the countdown.
  The Wolf 77–80 saves show Dural walking only on entry from the wider gap.
  On Akira 71 and 106, Dural's horizontal hip positions during the approach
  are within 3 mm of the two saved PS2 samples. The tests allow 4 mm.
- **Countdown.** The attack task displays 3, 2 and 1 for 20 ticks each.
  The number follows the opponent's neck and disappears on attack.
  The exercise flag at byte 17 selects the explanation from the installed
  command text bank. The Akira 71 desktop capture at counters 14 and 10
  shows the same countdown and help panel as the PS2 save. The controller
  legend uses text and the metal finish on Dural still differs.
- **Contact and landing.** Damage and control locks take effect on contact.
  The pose used for that collision stays visible through the tick. The
  Vanessa 164 check now compares both fighters against the same captured
  frame throughout the grab, including hip positions. Goh 68 includes the
  kick on the contact tick. In-ring knockdowns use eligible body spheres
  and the authored hip threshold for landing. In Akira 71 both fighters'
  motion IDs and counters match all 129 recorded frames, including the
  opening walk and landing. The opponent's fractional counters are rounded
  to the nearest tick for both Akira sequences.

### Reproduce the checks

Use an installed VF4 pack made from the US disc. The real-data tests skip
their comparisons when `OK_VF4_ASSETS` is unset.

```sh
export OK_VF4_ASSETS="/path/to/game-data/packs/vf4/assets"
cargo test --release -p kumite_game --lib virtua_fighter::vf4
cargo test --release -p kumite_game --test vf4
cargo test --release -p openkumite --lib vf4
cargo run --release -p kumite_game --example command_audit -- "$OK_VF4_ASSETS" /tmp/vf4-audit.json
```

The pack-backed run passed 216 VF4 tests and 17 frontend tests. All 1,850
demonstrations triggered their expected move IDs. Recognition alone cannot
verify each hit, timing window or animation. The checked-in fixtures in
`crates/kumite_game/tests/vf4/` cover specific original sequences.

Chrome with simulated Gamepad API devices reached Versus, opened the P2
profile menu, replaced P1 without moving P2, and paused and resumed a fight.
An Android API 35 arm64 emulator accepted gamepad key events in menus,
Command Training and Free Training. Guard released correctly when the app
resumed after the key was lifted in the background. Physical controllers
and phones still need separate checks.

Desktop requests 4× multisampling where available. Comparing Akira and Brad
on TRA1 against the PS2 Free Training capture still shows differences in
lighting and stage details. Quest, replay behavior and other training modes
remain incomplete.

## Baseline

- Engine: `f6118065`, workspace 0.7.5.
- Public converter: `76acb2f`, pack format 5.
- Native macOS release build passes. A 600-frame Akira/Lau CPU fight renders on
  Metal. All 7 VF4 unit tests and 9 real-data integration tests pass.
- Current application: title and one fight; keyboard input, standing dummy,
  second player or simplified CPU. This is an alpha, not a complete game.
- Prior research under the neighboring `32_openkumite_work/vf4/` contains
  specifications, PCSX2 traces, and a coverage audit. Its old local converter
  branches are frozen; development uses the public converter's history.

## Current coverage (2026-12-07, after PR #502)

The full milestone is **incomplete**. No final demo or graphical-parity claim.
The historical entries below record incremental work; they do not close the
acceptance checklist by themselves.

| Area | Implemented and exercised | Still required |
| --- | --- | --- |
| Converter | Roster/stages, gameplay tables, UI/font/window assets, faces, voices and authored camera data | Remaining mode behavior data, exhaustive export/runtime coverage |
| Combat | Native command recognition, attacks/defense, throws/reversals/escapes, ring-out and breakable-fence cases, crossover integration; development stance tables and Shun drinks | Exhaustive roster and situational coverage, remaining stance/resource interactions, recovery/environment edge cases |
| Versus | Two-player selection, results/rematch/reselection, saved win/loss profiles | Rank progression and full original post-match presentation |
| Arcade | Four-course progression, rank parameters, clock, Continue/Game Over | Full original CPU behavior, ending, records and presentation |
| Free Training | CPU reactions, jump, speed, rings, position save/restore, guard counterattacks, input displays A/B/C, five input recordings and weighted playback | Action File save/load, original interruption/timing comparison, remaining displays/details and special states |
| Command Training | New development branch: move-history recognition, exercise list, manual completion, scripted demos, repeat practice, saved clear markers/best times and input displays A/B/C | Advice, complete original UI/effects, timing/result presentation and full roster acceptance |
| Trial / Guide | Converted text and partial data inventory | Tutorial, tactics, challenge, mission and guide runtime flows |
| Quest | Converted NPC/item/quest data inventory | Player cards, arcade map, NPC behavior, ranks, tournaments, quests, shop/customization, progression, ending and saves |
| Options / Replay | Partial shared persistence and replay infrastructure | Complete original options, recording/playback and user flows |
| Graphics/audio | Menu transitions/audio, native rendering, faces, stage lighting/animation, voices, throws and winner cameras | Matched full-game audit; reflections/specular lighting, cloth/hair, stage effects, finish/replay presentation and remaining discrepancies |
| Delivery | PR #502: required Linux CI and additional Windows/macOS Intel CI passed; local macOS checks, browser VF4 gameplay and Android emulator gameplay passed | Full-mode playthroughs, sustained stability, physical-device validation and parity evidence across platforms |

PR #502 was merged as `284387423d03324c61d083d53dea3384c77ba15f`, alongside
VF4 converter PR #3 and T4 converter PR #11. The local pre-merge verification
reported 899 passing tests and 41 ignored tests. The browser and Android checks
reached selection, combat and pause/resume; they were smoke tests, not full-mode
or audiovisual parity certification.

### Latest gameplay verification

The current simulation checkpoint passes **183 VF4 tests** in one complete
run (`stage-modes-clock-tests.log`): 83 unit tests, five camera tests, one face
test, 92 fight tests and two ring-out tests. Strict app linting also passes
(`stage-modes-clock-clippy.log`).
The whole-roster recognition audit remains **1,850/1,850**
(`motion-centre-roster-audit.json`). Recognition means the original pad
demonstration reaches its expected move number; it does not certify hit timing,
positioning, damage, UI, or full gameplay parity.

Collision resolution now translates the current sphere buffer after body
separation/leashing, matching `rob_coli_ctrl`. Class-2 dash/run requests retain
their authored push-strength flags. Non-looping root movement retains its
terminal key, and grounded transitions rebase on the posed motion centre.
The saved hip translation follows `mhara_save`; motion centre node 46 is
kept distinct from the skin's pelvis node 25 during smoothing. A new 34-row
Vanessa 164 reference covers dash contacts, the stance transition, grab and
paired entry. Dash position tolerance is 1.5 mm; the later approach retains
up to about 3.4 mm of difference and is checked within 4 mm. This reduces the
previous roughly 12 cm paired-position error to a few millimetres.

The historical Dural 66P fixture actually used Sarah, not Lau. Both engine and
converter fixture copies now record that opponent and the measured starting
distance (about 0.879 m); the attack's damage depends on distance. Frame-14,
30-damage and 32-lock checks pass with the original setup metadata.
Strict lint and the native macOS release build pass
(`motion-centre-strict-clippy.log`, `motion-centre-release-build.log`). Native main-menu Command Training launch, exercise selection, demonstration
and manual exercise advancement have been exercised. Browser/Android
verification of this checkpoint remains pending.

The converter now exports `fence_groups.normal/free_training` from
`disp_stage_fence` (0x291270–0x2913dc). The renderer applies the camera-distance
alpha-light pass to those groups, including training-room posts, instead of
limiting it to New York. Converter unit and real-disc tests, strict app lint
and the macOS release build pass (`fence-alpha-*.log`). Visual review of
`vanessa164-fence-alpha-review.jpg` confirms the nearby pillar no longer blocks
the paired animation. The 400-frame recording passed complete decoding and
stereo-audio checks; 234 MB of intermediate PNGs were removed afterward.
This fixes the observed obstruction, not the remaining close-framing or full
stage-rendering parity gaps.

The fence-alpha checkpoint also passed browser and Android smoke testing.
Chrome/WebGPU reached Command Training, list/demo playback and manual Chusui
completion (advancing to Housui): `command-browser-smoke/`. The installed
`openkumite_test` Android emulator passed the same flow using touch controls,
plus Home/background/resume: `command-android-final/`. Its updated gameplay
files and the three changed model files were transferred; initial stale-model
captures are retained as diagnostics. Dural's reflective material now appears
there too. Android remains brighter than Metal/WebGPU, so these are functional
checks, not graphical-parity certification. The emulator was closed afterward.

The converter exports mode-dependent display groups for nine stages/variants.
The renderer consumes them to distinguish normal fights from Free Training
(notably SUI's 0/1/2 versus 3/4/5). Six native captures of SUI, DJO and NOH
normal/free variants rendered successfully and were visually reviewed
(`stage-modes-native/`). Lighting/effects still differ from the original; these
captures establish the selected geometry renders, not graphical parity.

Command Training counts menu/demo time, caps at 216,000 ticks and stops on a
full-list clear, following `cmtrCtrlMain`. `command-clock-original.json`
records the original timer advancing while the list/menu freezes the fight
frame. Per-character move clears and best full-list times now use the normal
native/browser save. A new run retains prior markers but must clear the entire
list again to set a time. Native manual Chusui completion was saved and its OK
marker remained after restarting (`native-command-record-smoke/restarted-list.png`).
The 183-test VF4 suite, eight app save tests, strict app/converter lint and the
macOS release build pass. Saving a new clear immediately is an OpenKumite
persistence choice; the original merges current/prior clear bits on mode exit.
Advice, timing/result presentation and remaining original training UI are open.
The browser/Android smoke results above predate these record/timer changes.

A renderer follow-up addresses Android Vulkan's brighter gamma-space lighting.
Vulkan on Android permits alternate internal texture views but not alternate
surface views. A gamma-space scene now uses an internal target when required,
then composites through its sRGB view. A GPU regression matches direct and
fallback rendering at native/scaled resolution and with MSAA; 128 × 0.5 stays
64 in displayed bytes. That regression, the fence and two lighting tests,
and strict renderer/app lint pass. Native, browser and Android release rebuilds pass. The installed Android
emulator passed touch menu/list/demo/manual completion, background/resume and
saved OK-marker restoration after a process restart (`command-android-gamma/`).
Visual review confirms the excessive brightness is reduced and touch help uses
START/P/G; logs contain no panic or GPU-validation error. The browser also
retains its clear after a reload (`browser-command-records/`). These smoke
checks do not establish full graphical parity. The emulator was closed afterward.

Training input types A/B/C now run in native Rust in Command and Free Training.
The converter exports controller sprites, positions, direction effects and alpha
curves. The event list records press edges/direction changes with measured
inter-event timing; the 49-sample strip preserves history during idle; the
controller animates press rings, held cues and its stick. A live original-game
capture checks event history (`evo_ps2_training_input_events.json`), including
one explicitly recorded tick of PINE write latency. New unit checks cover idle
history, ring wrap, repeated held cues, menu routing and old-pack availability.
Initial native visual review caught incorrect green digits and a wrong help
index; both were corrected, including the original ASCII font and shadow.
Native, browser and Android rebuilds and 89 VF4 unit tests pass. Final
visual checks (`training-input-native-final/`, `training-input-browser/`,
`training-input-android/`) confirm A/B/C and demo playback. The final glyph
UV correction removes neighboring-letter bleed. Android touch navigation
reached manual Chusui completion, Housui and the controller demo after fixing
the test startup wait; the earlier mistimed Arcade run is not a training pass.
Free Training display navigation was also exercised natively
(`training-input-free-native/`). Recording/playback work below is not yet
part of this verified checkpoint.

Free Training's five recording slots, opponent-controller handoff, bounded
input runs, placement/camera restore, one-shot playback and weighted continuous
playback are now implemented in Rust. The converter exports the original
Record/Playback dialogs and Training move/confirm/back sound requests. A stale
development-overlay modes.json initially hid the menus; export_gameplay now
replaces that entry atomically without changing the baseline pack.
The 94 VF4 unit tests, real-asset recording/replay integration test, engine and
converter strict Clippy checks, and macOS/browser/Android builds pass. The
integration test checks attack ticks, independent player control, interruption,
and repeated playback without teleporting. Fresh UI runs in free-record-native,
free-record-browser and free-record-android exercise recording, stopping,
playback and 99% probability adjustment; Android also verifies active continuous
playback through touch navigation. Browser audio instrumentation confirms the
original Common-bank movement and confirmation cues start playing.
This is a functional recording checkpoint, not full original Training parity:
named Action File persistence, exact original interruption conditions and a
matched recording-timing/placement fixture remain open. Save/Load stay disabled
until their complete user flow is implemented and verified.

Shun 195 now runs its automatic hit continuation without a fourth input and
applies the original drink percentage to each scripted throw-damage event.
A 221-row original-game fixture checks the paired motions and damage. Lau 122
now falls through an inapplicable timed input route to its buffered ground
jump; a 162-row fixture checks the actor sequence, while receiver contact and
knockdown timing remain open. Direction-release events no longer replay the
retained direction, preserving Kage's stance combination.

The authored throw-camera switch uses the one-based motion event counter,
while curve sampling still uses counter minus one. A new 248-frame original
Vanessa fixture checks activation at counter 15 and release at counter 242.
Command Training resets now initialize the model anchor and first stance
pose before their countdown. An original 16-frame reset fixture checks both
motion counters and pre-input hip positions; reactive dummy startup, held
crouching/guarding postures and same-frame repeat resets have targeted checks.
The refreshed full suite, roster audit, strict lint and macOS release build
passed (`reset-verified-*.log`). The subsequent collision and motion-centre
checks are recorded above.

Converter tests previously passed 77 with four ignored, plus the real-disc
Command Training metadata test (`kage-converter-*.log`). Seven native macOS
recordings from the preceding Kage checkpoint passed full video decoding and
stereo-audio format checks. Their intermediate PNG sequences were deleted
only after validation. Visual review found remaining close-camera framing
and Vanessa 164 pillar occlusion caused by spatial drift. Fresh Shun 195, Lau 122 and Vanessa 164 captures now pass full decoding and
stereo-audio format checks, with intermediate PNGs removed. Visual review
confirms the Vanessa pillar occlusion persists and the Shun close framing
can crop a fighter. These captures are regression evidence, not parity demos.
Browser/Android entries
below describe PR #502; they have not verified this development checkpoint.

Kage’s stance-reversal demos now use the original two-frame startup delay,
exported from `cmtrCpudemoInit`, instead of the ordinary fifteen frames. Kage
137 now reaches its reversal. A 160-row paired-animation fixture covers the
reversal and return to Jumonji; pre-contact stance/dummy synchronization still
has a one-frame discrepancy and is excluded explicitly.

The recognizer now stops dispatching after accepting a waiting command. A
same-sample direction change previously overwrote Kage’s queued half-circle
roll follow-up. Kage 94 now executes its authored roll, follow-up and kick.
A 144-row actor fixture covers that sequence; receiver contact and later
knockdown timing remain different. A synthetic regression checks that the
pending button command survives a simultaneous direction change.

Pai’s counter-reversal now uses the original dummy response and its damaging
class-16 paired continuation. The converter preserves the final common motion
name after the table’s uncounted leading `NULL`; previously the exported catch
animation could not be resolved by the gameplay command. Conditional paired
requests now honor the original character-ID check. The new Pai 171 fixture
matches 204 original motion-counter samples, including the 10 + 10 damage
sequence, cancelled incoming damage, down lock and rise.

The earlier counter-throw audit recognized **1,846/1,850** demonstrations
(`counterthrow-roster-audit.json`), gaining Akira 89, Vanessa 94/96 and Pai 171
without losses from 1,842. Remaining recognition failures: Lau 122, Shun 195,
Kage 94/137. Recognition is not complete gameplay parity. All 167 VF4 tests and both converter real-disc checks passed before the
subsequent Kage fixes. Refreshed native recordings remain pending.

Combined G+P/K input no longer selects a held-Guard-only attack. Vanessa's
Leg Bomber and two Guard-chord throws now execute their authored commands.
The converter also exports the original dummy's reactive approach for her
two kick-to-grapple exercises. Evolution timeline type 10 is now identified
as `pp_revise`: the engine honors its facing lock and rate overrides instead
of rotating a locked kick toward the opponent. Forward dashes accept a held
direction at their recovery boundary, and entering walk no longer reapplies
the preceding dash's accumulated displacement.

Five Vanessa exercises have original motion-counter fixtures through their
paired animation chains and recovery, with additional checks for locked
heading and continuity at dash-to-walk. All 166 VF4 tests passed after these
changes (`facing-full-suite.log`), including the new fixtures. Converter unit
tests passed 76 with four ignored (`facing-converter-unit-tests.log`), and
the real-disc Command Training metadata check passed. These results precede
the next Pai counter-reversal dummy change. Updated rendered captures and
the full-roster recognition audit remain pending.

Class-16 paired requests now support a thrower's continuation as well as an
escape. Wolf's Shining Wizard matches 263 original motion-counter rows for
both fighters, through recovery, with the original 19 + 45 damage timing.
The receiver's damage-derived down lock and automatic wake-up delay are
implemented; authored down-count overrides retain their separate timing.
One-based looping animation counters now retain the terminal frame. The
original trace exposed that missing frame in the receiver's down idle.

CTRL field 0x20 now exposes the authored knockdown bit during a falling
motion. Wolf's Front Roll Kick therefore selects its ground version and
reaches the authored hit follow-up. Its fixture covers 171 actor rows and
90 receiver rows after ground contact. The initial fall's fractional timing,
horizontal placement and the passive dummy's later wake-up remain open.
The roster audit reaches 1,839/1,850, gaining Wolf 125/135 without losses
(`paired-ground-roster-audit.json`). All 163 VF4 tests passed
(`paired-ground-full-suite.log`); converter library tests passed 75 with four
ignored (`converter-paired-unit-tests.log`). These results precede the next
Guard-trigger input fix. Updated native recordings remain pending.

Leaping throws now use authored body contact and hip geometry to distinguish
an airborne grab from a standing grab. Kage 123/133/159 and Wolf 97/113 are
recognized; all 873 captured motion-counter rows pass, including both fighters
after contact. The roster audit reaches 1,837/1,850 with five gains and no
losses (`leaping-throws-roster-audit.json`). All 161 VF4 tests passed before
the subsequent paired-recovery work (`leaping-full-suite.log`). This does not
cover all combinations of airborne thrower/receiver or establish pose parity.

Fresh macOS Metal recordings of Aoi 99, Akira 60/71, Kage 123 and Wolf 113
completed with stereo 48 kHz audio and full video decode checks. The review
sheets were inspected; generated PNG sequences were removed only after those
checks, retaining videos, audio, traces and review images. Jump framing and
Dural's material still differ visibly from the original. Browser/Android
validation of this branch remains pending.

Akira deflection follow-ups 71/106 now replay recent input when the successful
parry opens their continuation. This retains a 6P entered before contact while
rejecting expired or already consumed input. A fresh PS2 fixture checks 232
actor motion/counter rows and the stable opponent windows. Opponent timing
remains imperfect: command 106's incoming punch/deflection is one frame late;
command 71 has initial dummy-posture and subsequent landing-order differences.
The complete 159-test VF4 suite passed (`deflect-buffer-full-suite.log`), and
the roster audit reached 1,832/1,850 with two gains and no losses
(`deflect-buffer-roster-audit.json`). These counters do not certify full
gameplay or audiovisual parity.


Evolution's throw-selection opcode is twelve bytes, unlike the older VF4
command-ID opcode at the same index. The converter now preserves its throw
request and continuation separately, and the engine can change a grab's
selection during startup. Aoi command 99 follows the original paired motions
in the new reference fixture. Throw continuations activate at contact and
retain inputs entered during startup; regression coverage includes Jeffry
104–107, Wolf 88/94, and Vanessa 167/168. Akira's one-frame Guard release now
reaches his knee instead of the ordinary K+G attack. Its guard, attack and
recovery counters match 62 captured original frames. The roster audit reaches
1,830/1,850 with no losses against the preceding 1,826 baseline
(`knee-throw-buffer-roster-audit.json`). These checks establish command and
selected animation timing, not full damage, positioning or visual parity.


The converter now exports the distinct character attack-height and hip offsets,
plus the original reaction-to-limb alignment tables. The native simulation
applies the character offset and eases attack alignment toward a shorter
opponent before IK, including separate hand/foot targets and mirrored attacks.
Wolf command 77's hip height matches original F+0x90 within 0.1 mm over 58
frames spanning resistance, strike startup/active frames and recovery. Seventeen
final skeleton joint heights match within 2 mm at five captured strike frames.
The hip delta must move every IK target, including the feet; moving only the
hips or upper-body targets leaves several-centimetre limb errors. Entry-blend
poses, horizontal placement, and one-frame return-punch contact timing remain
open. All 137 VF4 tests passed with that correction
(`height-targets-full-suite.log`); the roster audit gained Shun 167 with no
losses, reaching 1,805/1,850 recognized demos (`height-roster-audit.json`).
Evidence: `wolf77-collision-original.json`, `wolf77-targets.json`, and the
captured joint rows in `evo_ps2_command_resistance.json`.

Held forward dashes now enter the authored run at the original movement
threshold when more than two metres from the opponent. The command evaluator
receives the running/back-facing flags. Wolf's running slide and flying lariat
now start at their captured frame, with exact dash/run/attack counters. The
lariat enters face-down recovery instead of returning to standing; its
remaining authored stun and subsequent 40-frame automatic-rise wait are kept
separate. The capture covers the down transition and continued lying pose;
manual get-up options and broader knockdown recovery still need parity work.
The 139-test suite passed with the down-stun and Brad high-avoidance fixes
(`running-defense-full-suite.log`). Brad's authored sway/duck high-protection
windows are now consumed by the strike filter; the focused test covers all
five motions and both boundaries without disabling mids (`brad-high-test.log`).
Command Training now uses the motion lock for its demo-reset timer, allowing a
completed lariat demonstration to repeat while Wolf is still lying down. Its
168-frame dash-to-dash interval matches the original capture. All 140 VF4 tests pass with that change and the new repeat test
(`running-demo-full-suite.log`), and strict Clippy passes for VF4, assets,
rendering and the application (`running-demo-clippy.log`).

The latest roster audit recognizes 1,810/1,850 exercises, gaining Jeffry 71,
Pai 73, Kage 98, and Wolf 81/82 without losses against the preceding height
build (`running-roster-audit.json`). These are command-recognition results;
they do not certify the full animation, collision, or damage behavior.
The native Metal capture `wolf-running-native.mp4` verified a complete
168-frame loop, Wolf voice output, stereo audio, and video decode. Intermediate
PNGs were deleted only after validation (94.6 MiB). Visual/trace review exposed
a separate victim bug: the engine discarded reaction request bits 16/17 and
launched Dural when the original used a grounded fall. The simulation now
preserves those flags (also in the crossover receiver), and the down transition
uses each character's basic-motion table instead of a shared pose. Dural stays
at floor height and her 46-frame reaction and subsequent `VFX_DD_KAMAE_WN`
match the original, checked over 68 reference frames. All 140 VF4 tests pass
(`grounded-reaction-full-suite.log`), as do strict Clippy and the macOS release
build. The rebuilt Metal capture `wolf-grounded-native.mp4` shows the grounded
fall and both down poses; its 168 frames, stereo stream and full decode passed.
The 94.1 MiB of intermediate PNGs were removed after validation. Browser and
Android verification of the current branch remain pending.

Review also found a converter bug: `specials.td_normal` is four u16 motion IDs,
but was exported as four u32 values (merging pairs). The converter now reads
these separately and indexes names for flagged reaction requests. Its real-disc
test passed (`reaction-converter-test.log`). Gameplay overlay export now uses
atomic replacement so symlinked baseline metadata is not overwritten. The
engine now consumes the corrected fall variants, character-specific low-air
height, and face-down orientation. It resolves the sentinel motions by name
because base VF4 and Evolution use different IDs. Fourteen real-asset boundary
cases pass, including preserving flagged requests and leaving Evolution's
ordinary motion 520 unchanged (`dynamic-fall-test.log`). All 141 VF4 tests pass (`dynamic-fall-full-suite.log`); the roster audit
remains 1,810/1,850 with no recognition losses or gains. Live reference checks
of those additional dynamic choices remain pending. Broader
knockdown stun/get-up paths remain incomplete.

Brad Command Training 51 and 64 now reach their neck-clinch continuations.
The original counter-hit dummy has four exercise-specific guard inputs
(Vanessa 44 and Brad 51/64), now exported from the executable and consumed as
normal pad input. The prior generic counter-kick spoiled the intended opener.
The converter real-disc placement/input test passes
(`counter-guard-converter-test.log`). Two fresh 480-frame PS2 captures establish
the two Brad sequences. The portable fixture checks Brad's motion/counter for
181 frames per sequence and Dural's crouch/stand, hit and paired clinch counters.

This also repaired crouch-guard entry, which previously skipped to its idle
on the second frame. Posture changes now retain the transition and use the
original integer catch-up rule against an imminent strike, stopping that
acceleration once crouched. Reaction side selection now includes the attacker's
current mirror and victim's lead leg; omitting these picked the opposite
stagger for Brad's kick. The focused fixture passes (`brad-counter-test.log`).
Initial dummy idle counters and the pre-reaction pending-hit frame remain
separate update-order gaps; the fixture explicitly excludes those victim rows.
Position/damage and audiovisual parity are not certified by these counter checks.
All 142 VF4 tests, strict Clippy and the macOS release build pass
(`brad-posture-full-suite.log`, `brad-posture-clippy.log`). The roster audit
recognizes 1,813/1,850, gaining Vanessa 44 and Brad 51/64 without losses.
Both rebuilt Brad captures were visually reviewed and passed 240-frame video
decode and stereo-stream checks (`brad51-counter-native.mp4` and
`brad64-counter-native.mp4`). Validated PNG intermediates were removed.
These checks do not establish complete position, material or audible parity.

Jacky's backward-feint branches now use the same direction-history matcher
as normal command recognition. The former branch path rejected the 14-frame
double-tap predicate. Original captures for commands 123/124 confirm 56 and
78 consecutive actor motion/counter samples, including the feint-to-kick and
kick-to-body-blow timing (`evo_ps2_command_jacky_feint.json`). Unit coverage
rejects a single tap, a hold, a wrong direction, an expired tap and an intervening
punch. Exercise 123's subsequent crouch-to-stand transition still begins at
counter 1 in native versus 0 in the original; this remains an update-order gap.
Jacky's reverse P,K also reads the current motion mirror at F+0x306 bit 4;
CTRL previously returned zero for that field. This is distinct from the next
stance at bit 3. The fixture now includes commands 48/151 and checks 296
actor motion/counter rows across the four exercises. All 145 VF4 tests pass
(`jacky-mirror-full-suite.log`). The roster audit recognizes 1,817/1,850,
gaining all four missing Jacky exercises without losses; Jacky is 131/131
for recognition, not full gameplay parity. Strict Clippy and the macOS release
build pass. Native Metal captures `jacky48-mirror-native.mp4` and
`jacky124-feint-native.mp4` were visually reviewed, decoded completely, and
verified as 150 frames with stereo audio each. Validated intermediate PNGs
were removed.

Running P/K+G now retains the run through CTRL's combining frame instead of
letting the first G cancel it. Guard alone still brakes. Sarah 83 matches
96 original frames from dash through idle. Jeffry 86 additionally exposed
that down-ending attacks must wait for animation end as well as recovery;
its recovery is 57, but the original retains attack counter 63 before lying.
The corrected native path matches 111 captured motion/counter/down-stun rows.
The focused 207-row fixture and Guard-only braking check pass
(`running-combo-focused.log`). All 146 VF4 tests, strict Clippy for the four
affected engine packages, and the macOS release build passed. The roster audit
is now 1,819/1,850 (two gains, no losses). `running-combo-*` logs retain the
results. Sarah and Jeffry running-move Metal captures were visually reviewed,
fully decoded and verified as 150 frames with stereo audio each
(`sarah83-running-native.mp4`, `jeffry86-running-native.mp4`). Removed 171 MB
of validated PNG intermediates. These checks do not establish complete
collision/material or platform parity.


Hit-activated special-command windows now survive posture transitions, as
`play_motion` preserves RC+0x50/0x78. Receiving an unresisted hit clears them;
expiry and CTRL cancellation still work. Accepting Guard consumes the input
history through its trigger, preventing a released crouch-guard from being
reinterpreted as a sidestep. The converter exports Jeffry 55's original
neutral-dummy duck rule from `entCmdTrnNoActCheck`, using ordinary pad inputs.
The reference fixture checks 570 actor rows and 558 victim rows across Jeffry
55/59, including both completed paired throws. Jeffry 59's two posture frames
before the throw, initial dummy idle phase, pending-hit ordering, and position/
damage/presentation parity remain open. All 149 VF4 tests passed, and the
roster audit reached 1,822/1,850: Jeffry 55/59 and Wolf 54 gained recognition,
with no losses (`hit-window-full-suite.log`, `hit-window-roster-audit.json`).
Converter real-disc setup tests and strict Clippy pass. Engine strict Clippy
and the macOS release build also passed. The 360-frame Metal capture
`jeffry55-hit-throw-native.mp4` was visually reviewed and fully decoded, with
stereo audio verified. Removed 217 MB of intermediate frames after validation.

Aoi's four ground reversals now accept their grounded P+K input and catch
the original dummy's punch/kick. The converter exports the down-attack pads
and approach thresholds/sequence. Collision eligibility follows the current
authored prone flags, including timeline changes, rather than treating an
active reversal as standing. A 422-frame original-game fixture verifies both
paired motion counters for exercises 151–154. Input tests reject face-down
attempts and wait for remaining down stun. All 151 VF4 tests passed; the roster
audit reached 1,826/1,850 with four gains and no losses. Engine/converter strict
Clippy and the macOS release build passed (`ground-reversals-*`). Approach
timing, the kick demo's one-frame catch-input difference, recovery entry and
full positional/presentation parity remain open. The punch reversal's
300-frame Metal recording was visually reviewed, fully decoded and verified
with stereo audio; its 184 MB of PNG intermediates were removed afterwards.

Wolf's Reject Wall resistance now reads the original setup-40 mask, damage
limits/reduction and attacker slowdown from the converter. Setup 26 retains
the full 32-bit state flags. The native contact path consumes the resistance,
keeps Wolf's animation, applies reduced damage, slows the attacker for ten
frames and unlocks the authored continuation. Four original Command Training
captures verify resistance and the punch/kick/grab/repeated-resistance entries.
The eligibility tests cover low attacks, an excluded attack class, the damage
threshold, the reduction floor and lethal damage. Command Training also waits
for a buffered dummy attack to start and finish before scheduling its next
countdown. The former early countdown caused an unwanted second jab.

The earlier resistance audit recognized 1,804/1,850 exercises: Wolf 77..80 were the four new passes,
with no recognition losses. This is not a combat-parity percentage. The
original full captures retain later discrepancies for investigation: Wolf's
return punch currently connects one frame early, and horizontal placement
still differs from the original. The focused resistance fixture ends before each
follow-up's contact; it does not certify those subsequent strike/throw poses.
Evidence: `wolf77-original.json` through `wolf80-original.json`,
`wolf-resistance-focused.log`, and `resistance-roster-audit.json` under
`target/vf4-run/`; portable fixture `evo_ps2_command_resistance.json`.

The converter now exports Evolution's recovery poses with the correct layout:
16 records of 0x5c8 bytes, each containing 23 matrices and two hand scalars.
The old flat 64-byte matrix traversal shifted every record after the first.
Unused debug-filled slots are absent, and non-finite records are rejected.
This changes the development converter's pack format from 12 to 13; its
published engine dependency has not yet been advanced.

The native engine blends ordinary grounded motion endings over the original
nine-frame window. Targets follow the animated root rotation and blended hip
translation, and IK uses the character's actual bone offsets. Applying the
common-skeleton retarget pass again shifted the hands; the corrected pass
matches six driven joints of Lion and Dural in two throws at five original
recovery counters each within 0.001 per matrix component. The recovery side is
latched at motion entry: a later stance change must not switch the target pose.
Lion's long side throw exposed that error. This is a real-disc regression fixture,
not a graphical-parity certification. Special wall/down recovery transforms
(smoothing flags 0xd440), airborne recovery and the remaining transition cases
still need implementation/reference coverage.

Entry smoothing now blends the hips directly without rotating the motion
origin. This removes the sideways orbit/flip in a turned throw receiver. The
original's saved standing hip offset is also retained when the next motion
rebases its anchor. A seven-frame original receiver trajectory checks this
transition, relative to its final position with a 6 mm tolerance for the idle
cycle phase difference. Timed grabs now retain ordinary body collisions when
their motion lacks the strike flag, matching `rcc_init`. Saved blend roots
also track the rotated hip anchor, keeping visible hips and collision positions
together. These changes reduce Lion's roughly 12 cm final placement error to
about 2 cm; two original paired counters now check absolute stage placement
within 3 cm. Exhaustive transition/placement parity remains open. The full
134-test VF4 suite passed after these entry/collision fixes, before resistance
was added (`entry-collision-verified-suite.log`). Original measurements are in
`lion-entry-original.json` and `lion-entry-root-matrices.json` under
`target/vf4-run/`; the portable fixture is in `evo_ps2_recovery_poses.json`.

Before the subsequent entry/collision/resistance changes, the new recovery
test and existing VF4 suite passed: 134 tests. Strict Clippy
for VF4/assets/render/app and the macOS release build also passed. The updated
roster audit remains 1,800/1,850 (no gains or losses). A 180-frame, 960x720 Metal
clip was rendered and visually inspected; the MP4 decodes with video/audio
lasting three seconds. Temporary PNG frames were removed after verification,
and the joint audit was losslessly compressed, reclaiming about 152 MiB.
Evidence: `target/vf4-run/recovery-character-full-suite.log`,
`recovery-clippy.log`, `recovery-release-build.log`, `recovery-roster-audit.json`,
`lion-recovery-native.mp4`, `lion-recovery-review.jpg` and
`recovery-cleanup.json`. Browser/Android checks have not been repeated for
these uncommitted changes.


Lion's timed pull-in grab now uses its authored `pp_chk_nage` request instead
of an ordinary sphere-hit fallback. Paired throws retain control until their
animation ends, rather than dropping five frames early at recovery_end.
MOTHEAD continuations now execute class-5 requests for both fighters and
support the frame-limit instruction used by Lion's side-throw follow-up.
Standing pull-in receivers remain vulnerable to strikes; knockdown receivers
retain the original vulnerability-bit restriction.

The new Lion fixtures cover exercise 107's startup and complete 48-frame pair,
plus all five continuations (108..112), including their victim reactions and
command tags. These focused tests pass. Native hit reactions install counter
zero on the collision frame; the original changes motion on the next update.
The test explicitly checks that the next counter-one motion agrees. Throw
alignment is **not** certified: initial blending and common stage translation
still differ by roughly 0.1–0.3 m. Paired yaw now matches the captured original
from counter two, and relative hips match within 2 cm from counter ten through
the release. Absolute placement and the initial blend remain open.
All 133 VF4 tests and strict Clippy passed after these changes. The roster
audit at that point recognized 1,800 of 1,850 demos (11 gains, no regressions): Lion 107..112,
Shun 174, Lei-Fei 85 and Vanessa 189..191. Those other characters' newly
recognized demos still need their own original-game timing/alignment checks.

Attack tracking now follows authored startup/active/recovery windows. The native
anchor rotates around the hips, as in Evolution's `rob_revise_sub`; the old
fixed-facing approximation caused Lei-Fei's jumping combination to drift sideways.
The knockback angle also needed the PS2-to-native yaw sign conversion. This
fix applies to ordinary and preset-energy reactions. The expanded Lei-Fei 52
fixture checks both fighters' positions and attacker yaw through both kicks,
with 2 cm position tolerance. Reaction-entry samples are excluded because the
original motion ID changes before its displayed pose; landing/idle alignment
remains open. A new Metal capture was inspected locally at frame 62.

CTRL can now read live throw eligibility at offsets 0x1d4/0x1d8, restoring
situational branches that previously always failed. Lau's wall throws 105 and
108 match the original paired motion IDs, counters and command tags for 125
and 175 frames respectively. The full roster audit after the field and tracking
fixes recognized 1,789 of 1,850 demos, up from 1,767; recognition does not certify
alignment or gameplay parity. Timed throw suppression and the distinct masked
eligibility fields still need complete coverage.

The 129-test VF4 suite passed after the movement/direction changes; the expanded
tracking fixture and two added field/wall-throw regressions also pass. Strict
Clippy and the macOS release build passed before the last wall-throw test was
added. Current-branch browser/Android and full workspace checks remain pending.

## Command Training implementation evidence (2026-12-07)

Development branches: engine `feat/vf4-original-modes`, converter
`feat/vf4-command-training`. The current development entry is
`--command-training --player JDK`; it uses Dural and TRA1 by default. It is not
advertised as a completed menu mode.

- Retail Evolution `cmtrWazaCheckDisp` (0x328cf0) compares the selected exercise
  against `ctrWazaNumMemory` (0x325560). The CMTRCC checker is optional input
  advice, not the success criterion. A whiff may complete an exercise.
- Live PCSX2 2.8.2, SLUS-20616: Goh has 98 exercises and 99 name/command text
  pairs. K leaves the first exercise selected; P advances to PP and increments
  the cleared count from 0 to 1. Watching PP's demo leaves that count at 1.
  Captures and the raw read addresses are in local `target/vf4-run/command-ref-*`.
- Evolution CTRL opcodes 76/77 have an additional u16 operand at +4. The old
  converter treated them as four-byte instructions. The converter now retains
  that operand and tests that it cannot become a phantom instruction; native
  code consumes the ordinary, conditional and stance-dependent move tags.
- Exercise record order and text lookup order are different. The converter
  exports explicit text indices, rejects malformed table/demo ranges, and
  preserves Jacky's intentionally empty automatic-parry demonstration.
- Native move history preserves ten identities/motions, including shared
  follow-up disambiguation and delayed identities. Completing or changing an
  exercise clears recognition history; a demo never awards practice credit.
- `cargo run -p kumite_game --example command_audit -- ASSETS OUTPUT.json [CHAR_ID]`
  runs the converted demonstrations through normal native inputs and writes
  observed move IDs. Its results locate gaps; they do not prove full parity.
- Goh's retail 66P demo accepts its attack after one dash frame. The native
  command lock now follows the motion's lock flag, and historical input replay
  is limited to busy-to-free transitions. The measured eight-frame sequence is
  retained in `evo_ps2_command_dash.json`.
- The converter now preserves the opponent setup word and exports the original
  special, response, down and side placement tables. Crouching setup starts in
  the resting posture, preventing a stand-to-crouch transition from rotating a
  side-facing dummy. Stance/drink/down-state behavior is still incomplete.
- Six live Goh demos establish side/rear and crouching throw selection. The
  engine retains CTRL's throw slot, applies the converted character reach and
  situation table, then checks motion links before basic throw fallbacks.
  `evo_ps2_command_throws.json` and the native demo test verify all six paired
  motion IDs and completion identities. This is not a pose/alignment audit.
- Evolution timeline type 23 is `pp_chk_nage`, a 16-byte timed grab check. The
  converter previously emitted opaque 32-byte slices. Goh's tackle checks on
  frame 21 and starts paired motions 5975/5983 on the next update, verified
  against a live reference in `evo_ps2_command_tackle.json`. Native tests also
  reject its standing-only grab against a crouching dummy. Air/down eligibility,
  attacking-victim restrictions, request alignment and crossover consumption
  still require their own reference coverage.
- After standing throw selection: 81 VF4 tests passed using the refreshed pack;
  after timed tackle support: all four Command Training integration tests and
  strict VF4 Clippy passed. Full-workspace/platform validation remains pending
  for this development branch.

- Special stances now select their own CTRL entry, basic-motion table, guard,
  movement and reaction rules. The converter previously read past several
  non-terminated basic-table arrays into the next character's tables; it now
  uses the Evolution character boundaries and exports stance descriptors.
  Sarah's Flamingo entry and punch match 91 consecutive original-game frames
  (`evo_ps2_command_style.json`). Other stance interactions need wider coverage.
- Shun's drink gain, losses, command thresholds and integer damage scaling are
  implemented from the original rules. The converter exports timeline types
  19–21 and Command Training's drink requirements. The P+K+G drink gains one
  on frame 30; 67 captured frames match native playback, with additional cap
  checks at 39/40. Tests cover damage scaling, hit versus guard/whiff losses,
  and the zero lower bound. Round carryover still needs a live reference test.
- Demonstrations temporarily supply the required drinks and restore the
  player's count on exit. Shun's PP2K matches 83 captured frames at six drinks;
  five drinks fail to unlock it. This exposed and fixed a general input-buffer
  bug: commands entered during a follow-up's wait were discarded instead of
  replayed against the next follow-up. The complete VF4 suite passed (86 tests)
  after that change; two additional drink tests subsequently passed.
- The preceding roster audit recognized 1,461/1,850 demonstrations, up from
  1,362 after ground grabs/deflections and 1,277 after buffered follow-ups.
  The latest pass gained 99 exercises with no lost recognitions. This counts
  move IDs reached, **not** accurate moves or a percentage of full-game
  completion. Native rendering and broader platform checks remain required.

- Ground-grab setup now distinguishes face-up/down and all four approach
  directions. Goh's eight authored pairs are verified; Matasaki body positions
  match 119 captured frames within 0.025 m. The ground camera preset and paired
  orbit rule match five original camera samples within 0.15 m. These tolerances
  do not establish full camera or pose parity.
- Native VF4 now dispatches authored throw-camera events, retaining the chosen
  side while fighters cross. A receiving-fighter camera regression checks its
  anchor, curve, activation frame and release. Native render captures confirm
  close-up playback; more matched original shots remain needed.
- The converter exports 21 Dural attack sequences for Command Training opponent
  states 30–50 and seven training camera presets. The runtime feeds these
  attacks through ordinary command recognition after the countdown. Other
  active opponent modes and complete countdown presentation remain unfinished.
- Setup-30 deflections (sabaki) now check their authored class/level masks and
  timeline window, queue the side-specific reaction, and activate the successful
  deflection's timed follow-up. Timed grabs honor the authored stagger-grab
  window instead of rejecting every hit reaction. Goh exercise 60 matches both
  fighters' motion IDs/frames across 47 original frames with no incoming damage
  (`evo_ps2_command_sabaki.json`). Other deflection cases, event gates and
  ordinary stagger-throw restrictions still need original-game coverage. All
  94 VF4 tests passed at this checkpoint.
- Multi-line training instructions align each line independently. A native
  ground-grab render confirms that the formerly clipped instruction fits.
  Shun's digit atlas inset was corrected; a native six-drink demo render
  confirms that the counter is legible without neighboring glyphs.

- Original recordings exposed reversed Command Training dummy settings:
  state 2 is guard and state 3 starts a real counter-hit kick shortly before
  impact. CTRL can now read the hit result and elapsed contact frames, and
  hit/guard/counter events activate their authored timed continuations.
  Direct class-5 requests start both throw roles. Goh's low-sweep continuation
  matches a 60-frame original sequence, excluding the idle loop phase and the
  contact frame's existing reaction-display timing difference.
- Goh's separate clinch/receiver CTRL entry points now run in their authored
  flag windows. They do not replay the direction that entered the hold.
  CMTR's alternate direction encoding is preserved in demo input. All 25 Goh
  clinch exercise commands are recognized. Two original sequences verify
  311 frames of motion identities and paired animation frames, including
  the sideways pull, return to the hold and automatic release. Idle loop
  phase, body positions, escape inputs and longer rotation-counter chains
  require further comparison.
- The converter's Evolution setup-0 layout was incorrect: it now exports the
  complete 32-bit next request plus limit/alternate/increment fields rather
  than three truncated motion IDs. Native paired continuations consume the
  request and resolve the receiver's bank correctly. General next-motion
  loops remain incomplete; paired counter continuations are covered below.

- Contact audio now has native hit/guard/deflection events. The converter
  preserves setup-35 contact overrides and the 16 shared effect-sound groups;
  native playback chooses the appropriate character/seat SE bank and authored
  override. A live PCSX2 Goh demonstration requested deflection sound 814 on
  port 1; the native regression verifies one matching cue and no phantom hit.
  Wall/landing sounds, full voice dispatch, effects and rendered/audio review
  remain open. Strict VF4/application Clippy passed after this wiring.

- Paired continuation requests now update the original signed-byte grapple
  counter, including CTRL writes, setup-39 resets, limit comparisons and the
  alternate finisher. Brad's three-knee hold matches 212 original frames of
  both motion IDs, animation frames and counters (idle loop phase excluded).
  The final down pose follows the authored face-down flag, fixing the former
  face-up recovery. All 101 VF4 tests passed after these changes. The roster
  audit recognizes 1,466/1,850 commands, with five gains and no losses versus
  the preceding audit; this remains recognition coverage, not full parity.
- Dural's normal-generated texture coordinates were lost in conversion.
  Material flags now survive GLB export/loading and select animated hemisphere
  mapping in the native shader. Evidence: `cmd_prim_mater` (0x1d71a0),
  `set_rob_disp_env` (0x2b8dc0) and `glvu0IdcVertTexGenHsphere_N` (0x2f51b0).
  Two Metal lighting/mapping tests, two asset tests and three disc-backed
  converter tests passed. Native captures show chrome across Dural's body;
  brightness/specular differences remain, so this does not establish material
  parity. Generated mapping for static scenery is not yet implemented.
- A 350-frame native Brad hold recording reaches the three knees and face-down
  landing and records authored voice/impact cues. Frames were visually reviewed;
  audio events were checked in the trace, not certified by listening. Local
  evidence: `command-brad-native.mp4`, `.jsonl`, `.wav` and `command-chrome-native.png`
  under `target/vf4-run`. Brad's loose shirt and training-stage artifacts remain
  visible. Keyboard help now uses a complete font rather than dropping glyphs
  absent from the retail text subset. The updated Akira and Wolf native captures
  confirm the complete keyboard labels (`command-posture-native.png` and
  `command-low-reversal-native.png`).

- Crouching now uses the MOTHEAD posture flags and transition midpoint from
  `rob_info` (0x201558), rather than changing immediately with the down input.
  Reversing a partial transition preserves its corresponding progress, and
  walking no longer interrupts the first rising frames. Akira's Mouko Kouhazan
  now matches 32 captured frames of motion, posture, animation and move number
  (`evo_ps2_command_crouch.json`). This does not yet cover every forced-posture
  flag, guard transition or stagger case.

- The complete VF4 suite passed 102 tests after the posture repair. A roster
  audit then gained 85 commands but exposed Wolf's low-reversal regression:
  the old reversal code mistook F+0x1d0's back-facing bit for crouch. Correcting
  that condition restores Wolf 124 and reaches 1,551/1,850 recognized demos,
  with no losses against the preceding 1,466 audit. Wolf's low punch catch now
  matches 87 original frames, including both paired motion IDs and animation
  frames. The complete suite passed 103 tests, and a native capture confirms
  the kneeling receiver and catch pose. This is not an exhaustive reversal audit.

- Jump controls now retain the airborne CTRL entry and distinguish preparation,
  flight and landing. Opcode 38 checks the requested attack's landing-frame
  requirement; it was previously misidentified as a meter check. Releasing a
  held jump button can trigger the authored rising or descending attack instead
  of an unrelated evade. Goh's commands 122, 123 and 126 match 262 original
  frames of motion, animation, airborne status and command identity; airborne
  hips height matches within 0.002 m. Attack landings use the authored body
  spheres, retaining the contact frame's airborne placement before grounding.
  Ordinary jump landing still uses its separately tested anchor rule.
- The complete VF4 suite passed 104 tests after those three jump references.
  A subsequent fix for direct jump requests restores Kage 74 and retains the
  Goh jump tests. The latest roster audit recognizes 1,590/1,850 commands,
  gaining 39 with no losses against 1,551. The recognition count is not a
  full-game completion percentage.
- Kage 74 now matches 112 original frames of preparation, targeted flight,
  attack and landing. Flight height stays within 0.002 m and horizontal travel
  within 0.025 m. Native opponent gaze uses the original torso-space limits,
  hysteresis, target smoothing and blend weights; 58 captured Dural head
  positions match within 0.008 m. Collision uses the tracked pose. The native
  macOS capture `command-kage-gaze-native.png` confirms upward tracking, while
  exposing unresolved cloth and training-stage rendering defects. Camera-look
  targets and character-specific gaze exceptions remain unimplemented.
- Jump contact uses the previous/current displayed attack spheres. Reaction
  classes disable motion blending, and body-radius growth follows the lying
  flag instead of every knockdown. Body push normalizes the full hips vector;
  its vertical visual correction no longer changes the physical flight anchor.
  Late knockdown takeoff uses the previous displayed root. Grounded attacks
  still use a counter-pose approximation on the first active frame; subsequent
  active frames use the displayed sweep. Their complete collision audit is open.
- Ground attacks now recognize eligible knockdown motions before the lying
  idle, including the stagger's temporary exclusion window. This restores 29
  demonstrations across 14 fighters, reaching 1,619/1,850 with no recognition
  losses against 1,590. Subsequent prone-reaction, continuation and passive
  dummy changes were included in the subsequent 1,623-command audit. Goh 112/113 now match the original
  attack/follow-through motion, animation frame and command identity over 225
  sampled frames. Correct face-down/face-up hit reactions occur; exact victim
  contact timing and positions still need further matching.
- Setup-10 hit continuations retain their authored transition frame, exported
  explicitly by the converter with the original raw fields preserved. The
  passive command-training dummy remains down, and demo restart waits for the
  player's recovery rather than both fighters standing. The complete VF4 suite
  passes 105 tests after these changes (`command-ground-full-suite.log`).
- Goh 66's blocked-kick throw follow-up exposed an early contact caused by
  continuing the counter-pose approximation throughout the attack. Using the
  displayed sweep after activation restores the original two-frame follow-up
  window. A 229-frame original fixture now matches the kick, command identity,
  thrower's animation and receiver's paired animation. Standing guard also
  enters through the authored startup before its idle. The complete VF4 suite
  passed 106 tests; the roster audit recognized 1,623/1,850 demonstrations,
  including all 98 Goh commands. Strict engine/converter Clippy and the native
  release build passed. The native Goh ground follow-through was visually
  inspected. Recognition does not establish complete combat or visual parity.


- Back-turned input recognition distinguishes the opponent-relative pad from
  the fighter-facing command directions (`rc_read_switch`, `rctc_level`).
  Branch snapshots retain both encodings and their direction hold counters.
  Free movement selects the matching forward/backward walk. Sarah 139/140
  now match the original preparation and attack motions, animation frames
  and command identities over 127 samples (`evo_ps2_command_back_turned.json`).
- Paired motions select their input facing from the animated body under the
  original motion/flags-A rules (`rob_info_sub` 0x20e3e8). Command demos choose
  left/right from body positions (`ltcControlCtrl` 0x31ea54); animation origins
  can stay on the opposite side during a throw. Brad 139 and Wolf 106 match
  both paired motions/frames and the player's command over 172 captured
  samples (`evo_ps2_command_paired_facing.json`). The roster audit now recognizes
  1,630/1,850 demonstrations, gaining seven and losing none against 1,623.
  The complete VF4 suite passes 109 tests after these changes. Remaining
  directional/stance and full-roster gameplay parity are still open.

- Stance-relative side inputs now distinguish each fighter's lead leg; command
  demo steps retain their resolved direction throughout that step. Motion
  branches evaluate sticky directions and fighter flags, and use combined
  attack-button triggers. Kage's Juumonji roll and four back-turned follow-ups
  (165–168) match the original motion, animation frame and command identity
  over 240 captured samples (`evo_ps2_command_kage_stance.json`). The roster
  audit recognizes 1,635/1,850 demonstrations, gaining five Kage exercises
  without losing any prior recognitions. All 111 VF4 tests pass, followed by
  the expanded four-case Kage regression. These checks do not certify complete
  move behavior, poses, hit timing or full-game parity.

- Unconditional timed continuations survive the motion request that opens
  them (`rctc_tec` 0x1f11c0); event-gated continuations still wait for a hit,
  guard or deflection. Kage's Juumonji running kick and held variant now use
  the intended attack. Authored motion-flag changes update crouching posture,
  and a crouched neutral recovery plays the rising animation instead of
  jumping to standing. The six Kage cases (112/113, 165–168) match 476 original
  samples for motion, animation frame, command and posture. All 112 VF4 tests
  pass. The updated roster audit recognizes 1,637/1,850 demos with no lost
  recognitions. Strict Clippy and the macOS release build pass; native captures
  at simulation frames 180/195 show the held kick's crouch/rise recovery.
  Cloth/material and full presentation parity remain open.

- Motion-branch cancels now clear the pending command continuation before
  starting their replacement motion. Kage 104 joins the reference fixture
  (seven cases, 544 samples). Class-zero motion requests strip their bit-15
  flag as `set_motion_main` does; Lau 67 previously looked up nonexistent
  motion 35842 instead of 3074. Ordinary attacks now honor authored automatic
  continuations, including Lau's two-part tiger-claw strike. The new Lau
  fixture covers 45/47/67 against live original motion, frame, command and
  posture observations. Both newly reproduced failures were observed before
  the fixes and pass afterward. The roster audit recognizes 1,655/1,850
  demonstrations, with no lost recognitions against 1,637. All 113 VF4 tests
  and strict app/VF4/assets/render Clippy pass for this batch. These are
  command-flow checks; positional, visual and full-game parity remain open.

- Motion-branch `rctc_save` now resolves the current style's exported follow
  table, including index zero. Pai's 4K,2 stance can accept its authored
  follow-ups. Pending scripted waits retain unprocessed inputs in the
  64-frame history rather than applying the ordinary twelve-frame recovery
  limit. Pai 78/85 match 270 original samples, including the two-kick chain
  that previously dropped its second input. Together these changes raise
  the roster audit from 1,655 to 1,698 recognized demos, without losses.
  All 114 VF4 tests and strict app/VF4/assets/render Clippy pass. The macOS
  release build and rendered Pai 85/Lau 47 demonstrations were checked on
  Metal. Cloth and rendering defects remain visible; this is not a visual
  parity claim.

- Setup-10 transitions now match zero-result links and preserve the original
  mask semantics. Shun's lying stance begins on its authored frame instead
  of waiting for the entire entry animation. Stance-entry recovery also
  releases buffered commands at the authored boundary. Recovery history is
  separate from branch history so an already accepted entry press cannot
  become a second attack. `rctc_wait` retries its condition across automatic
  motion changes until `rctc_wait_end`, restoring Shun's 1P+K,P ending.
  Four Shun demonstrations (95/135/136/138) match 432 captured original motion,
  animation-frame, command and posture samples. Failures were reproduced
  before each fix. The latest roster audit recognizes 1,720/1,850 demos with
  no losses against 1,698. The shared changes also restore Aoi, Pai, Jacky
  and Lei-Fei follow-ups. Converter output already contains these fields;
  these defects were in runtime consumption. All 115 VF4 tests and strict
  app/VF4/assets/render Clippy pass. The macOS release builds and rendered
  Shun's stance roll and completed punch chain on Metal. Matched body-position,
  camera, cloth and lighting parity remain open.

- Active catches without an explicit setup-1 window now use the original
  `1..motion length` default. Aoi's Tenchi catches (155/156/157) execute
  their paired responses without taking damage. The demonstration countdown
  starts its input on the frame it reaches zero, as `cmtrCpudemoDisp` does.
  Reference collection found that shoulder-button navigation can offset the
  first demonstration cycle by one frame. Aoi 157, Goh 60 and Wolf 124 were
  recaptured from repeat cycles; Wolf's two complete 88-frame cycles agree.
  Ground-attack and Sarah back-turned tests align to the first authored input
  while retaining exact subsequent frame checks. The roster audit increases
  from 1,720 to 1,723/1,850 with no losses. All 116 VF4 tests and strict
  app/VF4/assets/render Clippy pass for this batch. These checks do not
  establish complete combat, position or graphical parity.

- Passive setup-24 catches now execute outside the active reversal window,
  restoring Jacky's neutral parry and Lei-Fei's one-legged stance parry.
  Jacky's intentionally empty demo keeps the dummy active instead of resetting
  just before contact. Paired receiver motions without the authored knockdown
  flag recover standing. Jacky's counterpunch matches 71 original motion/frame
  samples; repeated empty-demo parries and attack class/level restrictions have
  regression coverage. Movement now transforms the hips anchor by node 0's
  authored rotation/translation, matching the skeleton: the previous local-only
  calculation separated Jacky's visible body from its physical position by
  metres during a half-turn. Repeated-parry tests check that horizontal physical
  and posed hips remain aligned. The 119-test VF4 suite passed, followed by a
  new root-transform/mirroring unit test and strict app/VF4/assets/render Clippy.
  The roster audit recognizes 1,728/1,850, gaining five with no lost recognitions.
  The macOS release renders Jacky's parry/counter and Aoi's Tenchi catch on Metal;
  screenshots were inspected, but matched pose/camera/material parity is still
  open. The converter already exports the required root channels and flags.

- Evolution's timed `pp_turn` event now retains its signed angle in converter
  output and changes logical facing at the authored frame. Existing packs with
  the older `add_762` label remain readable. Recovery buffering preserves later
  inputs after accepting an earlier attack, restoring Lei-Fei's kick/punch
  continuation. Six original Lei-Fei sequences cover 613 motion/frame/command
  samples. The roster audit reaches 1,741/1,850 with no losses; this remains
  recognition coverage, not a completion percentage. All 123 VF4 tests, strict
  app/VF4/assets/render Clippy and the macOS release build pass. Native Metal
  captures show the follow-up and turned stance. Successful parries now stop
  the caught attacker's voice without adding an impact sound; the Jacky native
  trace records voice 49 stopping at frame 73. These audio events have not yet
  been certified by listening against the original recording.
- Wall command checks now use four directional rays through the converted
  stage polygons, including the original distance and incidence restrictions,
  instead of the old fixed 99 m placeholder. Standing throw eligibility adds
  the authored front/back wall slots, and angle checks include timed turns.
  Jacky's Wall Face Crush matches 110 captured original frames of both motion
  IDs/counters and command identity, aligned from the pair's first displayed
  frame. The same inputs away from the wall select the ordinary throw. Unit
  checks cover distance boundaries, angle rejection, ray direction, height,
  polygon extent and broken panels. The roster audit gains 21 commands with no losses, reaching 1,762/1,850.
  All 126 VF4 tests and strict app/VF4/assets/render Clippy pass. Matched
  placement/camera validation remains in progress. Original wall-jump traces
  then exposed a separate converter defect: timed movement targets were
  truncated to four bytes instead of 32. That export is repaired and tested;
  native target movement is undergoing reference comparison.
- The converter now also identifies timed velocity resets. The engine consumes
  full wall/opponent targets, launch velocity, landing-height contacts and
  animation-time correction. Motion flag-B can update body-separation direction
  inside the ordinary distance lock; the unapplied separation offset is retained
  as in the original. Locked wall flips preserve their facing through recovery.
  A 183-frame original-game fixture checks Jacky's wall kick and backward flip:
  motion/counter/command identity, airborne state, ballistic height and landing
  transition. All 127 VF4 tests and strict app/VF4/assets/render Clippy pass.
  This is not full position parity: the command demo begins two idle-animation
  frames earlier, the backward flip still differs by a few centimetres after
  body contact, and its final blend into idle needs comparison. An isolated
  diagnostic with the original starting counter reproduced takeoff position
  and height; it was removed from the normal demo path. Native Metal captures exercise both wall flips and a wall throw. The
  command-header icon spacing now uses the original 20-pixel arrow and
  12-pixel plus-sign advances, restoring the narrow panel. Matched camera
  and complete audio comparison remain open. A broader roster audit caught
  eight grab regressions caused by retaining the old root during blending;
  rebasing the old skeleton restores all eight, with a regression test and
  the wall-jump timing fixture still passing. Successful ordinary grabs now
  stop the receiver's old voice before any new paired-animation voice.


- Released jump attacks now preserve their authored continuation (CTRL
  `rctc_jump_save` / `rctc_jump_reset`) and run it before the jump-phase lock.
  This restores Sarah's 9K,P, Pai's 7K,6K and 9K,K, Lion's 8K,K and Lei-Fei's
  8K,K. The roster audit reaches 1,767/1,850 with no losses. Lei-Fei's
  preparation, release, follow-up and recovery match 112 captured original
  frames. The unit test covers held-button release, explicit cancellation and
  the follow-up's hit-end wait. All 129 VF4 tests pass; the added reference
  fixture and strict app/VF4/assets/render Clippy also pass. Other restored
  combinations still need independent frame-by-frame original comparisons.

Open Command Training work includes the remaining per-exercise state setup,
active dummy scripts, advice checker, command information
views, original list/effect animation, complete sound transitions and time
records. The current pause window contains only implemented controls. Broader
mode work remains in the acceptance checklist below.

## Work and acceptance criteria

Each item stays open until both converter output and engine consumption are
verified. Existing tests must continue to pass; missing assets must be reported
as skipped coverage, not as evidence that a feature works.

- [ ] Combat inputs: command recognition, directional/held motion branches,
  cancels, buffered inputs, simultaneous buttons, side changes, throw escapes.
  Compare input and motion timelines with PCSX2, including boundary frames.
- [ ] Combat rules: all fighters, Shun drink-dependent rules, stances, throws,
  reversals, evades, stagger recovery, ukemi, rising, juggles, wall/fence and
  corner interactions. Record frame, damage, position, and recovery differences.
- [ ] CPU: original mode selection, difficulty/rank parameters, Arcade scaling,
  defensive responses, and Quest NPC characteristics.
- [ ] Round/match flow: intro, calls, clock, KO/time-up/draw, replay, win poses,
  camera, retry/continue, and transitions.
- [ ] Front end: original title/attract sequence, menu tree, character/costume
  and stage selection, pause, options, controller configuration, and results.
- [ ] Arcade: all four courses, progression, Dural, continues, ending and records.
- [ ] Quest: player card, arcade map, NPCs, rankings, quests, tournaments, prizes,
  shop, customization, progression, ending, and persistent saves.
- [ ] Training: Free settings/dummy, Command checks/demos, Trial tutorials,
  tactics/challenges/missions, and Guide.
- [ ] Replay: recording/playback and the original replay user flow.
- [ ] Presentation: fonts/text, HUD effects, faces, cloth/hair, stage effects,
  reflection surfaces, breakable scenery, hit/guard/voice sounds, ambience,
  music loops, and movies. Compare representative frames and audio events.
- [ ] Conversion: complete required data, explicit versioning and compatibility,
  repeatable output, malformed input handling, and conversion from the user's
  archived disc without external conversion programs.
- [ ] Native delivery: build and meaningful platform checks for macOS, Windows,
  Linux and Android; desktop/gamepad/touch flows as applicable. Document any
  platform that has only been cross-compiled rather than exercised.
- [ ] Other games: simulation/replay regressions and representative rendering
  checks for Tekken 3, Tekken Tag Tournament, and Tekken 4.

## Evidence discipline

Keep small behavioral fixtures and their provenance with tests. Keep disc data,
emulator states, converted assets and captures outside tracked source. Use an
isolated emulator data directory and test saves. Do not replace the user's
memory cards or active game selection. Label reverse-engineered code evidence,
live emulator measurements, and approximations separately.

## Current work

Implemented directional press/hold branch conditions and release thresholds.
The converter now emits Evolution's branch rules in `gameplay/input.json`
(pack format 6); the engine reads them and supports existing format-5 packs
with the verified Evolution table. Button counters now count all held subsets,
retain counts for one release frame, and restart after a one-frame release.

Evidence on 2026-12-05:

- Table values checked against SLUS-20616 and live PCSX2 2.8.2 memory.
- Aoi Tenchi up/down/release transitions compared against PCSX2; corresponding
  native regression test checks the destination motion and its first frame.
- G+P+K hold/release/repress timeline measured from the original's input
  counters; a native unit test checks the same counter/event timeline.
- Fresh conversion from the supplied ZIP completed: format 6, 16 fighters,
  44 stage entries, fingerprint `29dd0af4684be32c`.
- Converter tests pass, including Evolution disc checks, the input-table
  assembly test, and two complete conversions with matching fingerprints.
  The vanilla VF4 disc check had no supplied disc and skipped its assertions;
  four optional converter unit tests remain ignored.
- The VF4 simulation crate passes `cargo check` for Windows x86_64 MSVC,
  Linux x86_64 GNU, and Android aarch64. These are compile checks, not complete
  application builds or device gameplay tests; performed before the user
  narrowed current testing to macOS.
- Native macOS release build, strict VF4 lint checks, 11 unit tests and 18
  real-asset fight tests pass. The Aoi test also passes with the freshly
  converted format-6 rules. A 600-frame Aoi/Lau CPU fight renders on Metal.

The public converter dependency is still `76acb2f`; local converter work is in
the neighboring `32_openkumite_work/vf4_complete_conv` checkout. A coordinated
release needs the converter changes published and the engine lockfile updated.

Additional combat work on 2026-12-05:

- Base throw damage now waits for the victim's type-7 impact frame. Akira's
  throw is checked at every victim frame: 10 damage at 34, then 10/5/10 at
  40/47/62. Changing the animation cancels pending base damage.
- Neutral throw escapes run both characters' paired animations, cancel damage
  and the previous grab alignment, and release control independently. A live
  Brad/Akira trace verifies frame-10 escape, 41/47 recovery, wrong-direction
  and late-input rejection, and Akira's frame-42 follow-up jab.
- `tests/evo_ps2_escapes.json` records live escape destinations, transition
  frames, recovery fields and facing changes for all 16 fighters. The corresponding
  native roster test passes. These traces force the loaded throw on the training
  opponent so that the human player can enter the escape; they do not establish
  pose/position parity or every situational throw variant. Dural was captured on retry after its training state settled.
- Motion-entry turns (header bit `0x400000`, setup type 23 override) now apply;
  paired throw victims retain the facing supplied by their alignment. A native
  rendered escape exposed this missing half-turn. The corrected sequence is
  `target/vf4-run/escape-native-fixed.png`; traces include yaw, stance and mirror.
- Restricted escape attempts consume their type-7 counter before direction
  checks, following `rctc_check_nuke` and setup type-25 flags. Brad's left/right side escape direction and single-attempt restriction are now
  checked against live PCSX2 runs. A wrong attempt consumes the counter even if
  the correct direction follows inside the input window. Wider side-throw
  coverage remains open.
- Escape exit rotations are preserved until the next voluntary motion, including
  the type-6/type-7 angles. Recorded exit-facing transitions pass for 14 fighters;
  the longer Lau/Lei-Fei exits were outside the reference capture window.
- Throw fixture labels now map Brad/Goh to the actual MUE/JDK banks, so the
  existing default-throw damage test exercises all 16 fighters.

- Pre-grab inputs now replay through flag-2 branch records, using a bounded
  unprocessed history and preserving each sample's direction/counters. Live
  idle/busy-jab measurements and the 11/12-frame expiry boundary are recorded in
  `tests/evo_ps2_escape_buffer.json`, exercised from both native player seats.
- Native capture review caught a coordinate-convention mistake in entry/exit
  rotations: PS2 positive yaw faces +X, while the native model transform faces
  -X. Turn deltas are now negated. The original `rob_revise` also suppresses
  idle auto-turning for motion flag `0x1000`; the engine now respects it.
  Live Brad/Akira idle recovery was captured for 140 frames; the roster test
  checks normalized exit angles and that idle facing remains fixed afterward.

- Ordinary attack recovery now replays unprocessed command samples with the
  original press-combining delay. `tests/evo_ps2_command_buffer.json` records
  ten live whiffed-jab cases, including the expiry boundary and presses after
  recovery; native tests exercise both seats. Recognition now treats the first
  actionable update as free instead of waiting an extra frame.
- Accepted CTRL follow-up requests can replace a busy attack. Previously the
  recognizer accepted Akira's follow-up, but `control` discarded the request.
  `tests/evo_ps2_jab_followup.json` captures actual P, release, P input: early P
  starts motion 1332, later P starts a new jab 1079. Both seats pass.
- CLI window capture and targeted macOS keyboard events work with the current
  permissions. An actual native window was started with Enter, moved with
  Right, and punched with K; the captured HUD reports one hit / 12 damage.
  Captures: `target/vf4-run/native-window-start.png`, `native-window-jab.png`.
  Original PCSX2 window captures also work (`pcsx2-live.png`,
  `pcsx2-escape-end.png`). CUA host startup failure does not block this route.

- Corrected converter topology for word-indexed stage polygons. The original
  `put_dc_poly` path uses perimeter quads; compact byte-indexed fighter geometry
  still uses strips. A visual check caught the distinction before accepting the
  fix. All 1,639 fighter GLBs remain byte-identical to the previous conversion.
  Training Room 1's geometry check went from 408 folded quads to zero. Converter
  validation: 61 unit tests passed (four optional fixtures ignored), plus three
  enabled real-disc/input tests. `tests/model.rs` checks actual training panels;
  `docs/model_polygons.md` records executable addresses and format differences.
  Native captures: `geometry-fixed.png`, original `pcsx2-graphics-centre.png`.
  The captures still differ in lighting, stage surface passes and presentation;
  this is not graphical parity. The new local pack is `vf4_geometry_data`.

- Added named TTB stage texture sequences to the converter and native renderer.
  The complete local pack `vf4_animation_data` has fingerprint
  `4182d0b9ae52023d`. Training Room 1 exports all 56 frames of its four
  sequences; the native render binds them to 32 stage parts. Arena's 60-frame
  sequence binds to 52 parts. Frames are uploaded once when loading the scene,
  then shared by compatible materials; each tick changes only the binding.
  Existing packs without the optional animation table remain compatible.
  Original fractional timing is checked bit-for-bit against 151 live PS2
  frames in `evo_ps2_stage_textures.json`, including wraparound. Native default
  float rounding was caught by this test and corrected.
  Captures `animated-room-frames/0000.png` and `0012.png` show the monitor
  changes; `animated-room-check.mp4` is the local 125-frame verification clip.
  Tracks for separate effect models are exported but not yet drawn there.
- VF4 now uses the renderer's existing byte-colour modulation/blending path,
  matching GS colour arithmetic instead of linear-light modulation. The
  `gamma-room.png` check shows the changed fighter shading. This does not
  supply missing gloss, reflections or proper stage passes; room surfaces
  remain visibly different from the reference.
- Validation after these graphics changes: 13 VF4 unit tests and all 18
  real-asset fight tests pass with the new pack. Strict lint checks pass for
  the application, VF4 simulation and asset loader. Converter: 62 unit tests
  pass (four optional fixtures ignored), and both real-disc model/animation
  tests pass. `docs/stage_textures.md` in the converter records the format and
  original function addresses. No claim of full game or graphics completion.

- Found and fixed indexed TEX palette alpha conversion using an original GS
  dump. The source brown-panel palette has alpha 140; original VRAM has 70.
  The converter previously doubled/clamped source alpha, making it opaque.
  The new conversion preserves the original truncation and 255 exception for
  both indexed formats and all palette variants. Direct-colour decoding is
  unchanged. Converter validation: 63 unit tests pass, four optional fixtures
  ignored, three real-disc model/texture tests pass, strict lint passes.
  Details: converter `docs/texture_alpha.md`.
  Fresh pack `vf4_alpha_data` fingerprint `01c586c655e5aa38` rendered on Metal
  in `alpha-fixed-room.png`; the brown translucent room panels are restored.
  Inspection also shows unresolved fighter layer/depth artifacts around Akira's
  belt and trousers. This pack is still under visual review; the launcher
  remains on `vf4_animation_data` until that review passes. The old opaque-layer
  filter-removal experiment was reverted; no diagnostic shader changes remain.
- The latest live-window input attempts did not establish a successful hit
  (HUD still zero); do not count them as input validation. The current
  `--training` flag affects HUD only: an early input can land during the
  100-frame Ready phase, and after 30 seconds the normal round expires, leaving
  a standing pair under the training HUD. Proper Free Training flow is still
  required. Earlier successful one-hit window evidence remains separate.

Still open within combat inputs: full branch-list semantics, broader command
history/charge coverage, wider side-specific escape coverage, cancel timing and broader directional/
side-switch measurements. These changes do not establish fidelity of all 264
branch records with directional or hold conditions. The major mode and
presentation items above remain open.

The separate VF1 10th Anniversary bonus game is deferred until VF4 Evolution is
complete (user decision, 2026-12-05).

## Local macOS run

From the engine checkout, the local launcher uses the new format-6 conversion
and isolated saves:

```sh
./target/vf4-run/launch.sh --player AOI --opponent LAU --stage ARE
```

The build is `target/release/openkumite`. The converted game is under the
neighboring `32_openkumite_work/vf4_alpha_data/packs/vf4`. Neither the
launcher nor game data is tracked. The rendered verification frame is
`target/vf4-run/aoi-format6.png`. The scripted escape video is
`target/vf4-run/escape-native.mp4` (960x720, 60 fps, captured audio; local test
artifact, not an audiovisual parity claim). Press Enter to start; arrows move, J guards,
K punches, L kicks. This front end currently launches a single fight.

## Free Training and fighter depth follow-up (2026-12-06)

The user raised the host RAM ceiling to 95%; the guard now stops its own job
at 93%. An earlier reference launch was stopped at 83.1% under the old limit.
Host memory subsequently recovered, allowing sequential validation to resume.

Free Training now enters the fight immediately in both the window and headless
front ends. Its hidden 120-second clock refreshes each frame. Damage statistics
are independent of health, as `rob_sub_energy` (SLUS-20616 `0x1fc9b8`) records
damage then bypasses health subtraction in Training. The damage HUD consumes
combo damage instead of inferring it from health loss. A standing hit's combo
clears when stun reaches zero (`rob_info`, `0x2016c4`).

Live PCSX2 evidence: `tests/evo_ps2_training.json` retains the beginning and
end of a 1,950-frame measurement (full local trace in
`target/vf4-run/training-reference.json`). Akira's jab causes 12 combo damage,
health stays 201, the clock stays 7199/7200, and the combo clears 17 frames after
the hit. Native regression checks these rules, repeated jabs totaling 252
nonlethal damage, and ordinary matches retaining health loss and countdown.
All 19 real-asset fight tests pass with the alpha-corrected pack; 13 unit tests
also pass. Free Training's full settings, reset/ring-out flow, recording,
Command, Trial and Guide remain incomplete.

The GS dump also establishes fighter transparency depth behavior:
`set_rob_alpha_mode` (`0x2bbe90`) installs `TEST_1 = 0x5140B`, meaning alpha
at least 64/128 writes depth; smaller alpha writes framebuffer only. The shared
renderer previously used Tekken Tag's 128/128 threshold for these meshes.
VF4 now supplies its own threshold through lighting mode 5's fourth parameter;
other lighting modes retain their previous threshold. Akira TEX entries 9–14
match the dump's CLUT RGB and the corrected alpha upload exactly. Native `alpha-depth-room.png` removes the belt/trouser holes seen before the
change. Live keyboard captures `training-window-after-hit.png` and
`training-window-continued-hit.png` show a 12-damage jab, a 25-damage kick and
a later successful jab beyond the former 30-second time-out. These checks
do not establish visual parity or implement missing gloss passes.

Visual follow-up also rendered Aoi/Lau in ARE (`alpha-depth-arena.png`) and
Pai/Sarah in NYC (`alpha-depth-city.png`). The alpha-corrected pack is now the
local launcher's default. The NYC check exposes remaining lighting differences;
these captures are regression evidence, not an accepted final demo.
The additional Free Training throw test passes: Akira's 10/10/5/10 damage
impacts accumulate to 35 while health stays 201. Total verified VF4 coverage
is now 13 unit tests plus 20 real-asset tests (the original 19-test run and the
subsequent targeted run covering both Training tests).

Final validation for this follow-up: macOS release build and strict Clippy
(`--all-targets`, application/assets/render/VF4) pass. A fresh 240-frame native
throw capture verifies unchanged health and 35 accumulated damage; inspected
frames 118 and 131 show the 25- and 35-damage HUD states. Local
`target/vf4-run/training-regression.mp4` is a four-second 960x720 H.264/AAC
regression recording (60 simulation frames per second, 48 kHz stereo source).
The captured audio contains samples, but audiovisual parity is not established.
This is not the finished demo. No heavy job remains running after this check.

Front-end and font work (2026-12-06, still incomplete):

- Native menu navigation now follows the converted `sMainSel_*` links, remembers
  parent selections and wraps rows. PCSX2 confirmed that ordinary Arcade enters
  character selection directly, despite a course subtree in the stored data.
- Free and VS enter native character selection. A real macOS window was driven
  from the title through Training/Free, selected Akira/Brad, loaded TRA1, moved
  and landed a 12-damage jab, then returned to the Free menu. This is only a
  navigation/basic fight check, not completion of either mode.
- The converter exports all 128 English FTS files with their original subset
  fonts and text. It preserves inline markup and unassigned custom character
  codes; `TRIAL_TITLE_A26` needs two atlas pages. Main-menu help uses the original
  font. Live font fields verified 20x22 cells, one pixel tracking and US spacing.
- Constant-colour texture layout scoring now considers coverage, fixing the
  ring and other alpha masks. UI rendering comparisons still show background,
  animation, sprite sampling and selector composition differences. The original
  asymmetric LibWindow border is implemented; its latest sampling correction
  awaits another capture. The selector was corrected from the VF1 bonus atlas
  to the ordinary Evolution atlas; this correction also awaits window review.
- Arcade now enters native character selection and course fights (see below). Pause/settings,
  costumes/stages, Quest, command/trial checks, replay and
  saves remain open. Escape currently returns directly from a fight to the menu.

CPU rank work:

- Live `enm_rank_set` measurements cover every rank 0..30, including all three
  delays and eight base rates (`tests/evo_ps2_cpu_ranks.json`). The test varied
  the relevant in-memory rank-table cell with a standing training dummy, then
  restored it and reloaded the reference state; no memory-card save was changed.
- Found that the converter's generic word export truncates two bytes from the
  final fourteen-byte rank record. Added typed `rank_parameters` preserving
  all 31 rows, alongside the existing objects. Native CPU can select the base
  attack rate/delay and chapter-dependent sequence table. Situational rate
  adjustment, defensive modes, move memory and overall CPU parity remain open.

Validation after menu/rank changes: 17 VF4 unit tests and all 20 real-asset
fight integration tests passed against the new font/mask pack
(`vf4_menu_data`, fingerprint `817cb95810121355`). This pack predates the typed
CPU rank export and must be regenerated before explicit rank selection is used.
The window now also clears held inputs on focus loss and caps overdue catch-up
at six simulation updates, avoiding a burst of stale input after suspension.


Arcade progression and selector follow-up (2026-12-06, incomplete):

- Native Arcade state now uses all four converted 11-bout courses, their stage
  mapping and difficulty-dependent CPU ranks. It advances to Dural after the
  tenth win and terminates after the eleventh; it does not wrap the course.
  Pure tests cover all four courses, retry invariants and missing assets.
- A live retail win advanced course 3 from Lion/CAS to Brad/BAN. A controlled
  loss retained the chapter and 185 elapsed frames, and Start retried that bout
  without returning to character selection. Native total time consequently
  includes losses, as the original does. The 32401-frame threshold changes
  Dural's music. Full ending/replay/records behavior remains unimplemented.
- Arcade defaults to the measured original 30-second timer. The optional CLI
  round-time setting survives a round reset. A live native macOS test used
  five-second rounds to exercise timeout loss, Continue, and retry: it restarted
  Akira/Aoi on NOH at CPU rank 3 with restored health and cleared round scores.
  Captures: `target/vf4-run/retry-check-5.png` and `retry-check-6.png`.
  This validates the branch, not CPU or fight audiovisual parity.
- Converter texture-layout scoring now checks both axes and RGBA, fixing the
  selector's striped border masks. A disc-backed pixel test protects this case.
- The converter decodes SEL_SKY.VQM into 60 256x128 frames. Each frame contains
  a 256-entry RGB555 2x2-block codebook and 8192 indices. Frame 39 matched the
  entire live PS2 decoded buffer byte for byte; its independent fingerprint is
  in the converter's `tests/evo_ps2_selector_sky.json`. Malformed/truncated frames
  are rejected. The regenerated local pack includes the 30-fps loop and the
  typed CPU rank table. The native selector's sky and borders were inspected.
- Further selector corrections add profile labels, fix the per-character
  profile mapping, use original character nameplates, dim unselected portraits,
  tint the cursor, and add the measured timer coordinates. These drawing changes were
  inspected with Akira and Goh. The native 99-second countdown expired and
  automatically launched the highlighted Goh into course 0 against Aoi/NOH.
  The portrait offsets still differed; a subsequent converter change exports
  the original signed per-character/per-costume offsets for the next build.
- Live navigation confirmed Goh cannot move vertically into the locked cell.
  Eleven observed transitions are recorded in
  `crates/kumite_game/tests/vf4/evo_ps2_selector_navigation.json`.

Remaining completion blockers still include Quest, command/trial training,
settings and pause, persistent original-mode records, costumes/accessories,
correct replay/ending transitions, full CPU and combat parity, and substantial
stage/fighter lighting, effects and animation work. These checks are development
regressions and do not constitute the finished demo.

Validation: all 22 VF4 unit tests and 21 real-asset integration tests passed
against the sky/border/rank pack (43 total). Latest converter portrait-table
checks, rebuilt pack and window comparison are still in progress.

Arcade pause and selector follow-up (2026-12-06):

- The converter now exports signed per-character portrait/figure offsets and
  profile/name frame mappings from the Evolution ELF. Native selection consumes
  those fields. Akira and Goh positions were checked against live render requests;
  the rebuilt Akira selector was reviewed on macOS.
- Live selector navigation confirms Goh cannot move vertically into the locked
  upper-left cell; horizontal wrapping is preserved. The native navigation
  fixture records those transitions. The 100-second native Arcade selector
  countdown was allowed to expire and started the selected fighter's match.
- A native five-second-round loss ran through Continue and Game Over back to the
  main menu without input. Game Over now uses the original 420-frame wait and
  requests the original jingle/announcer IDs. These sound requests have not yet
  been independently verified by listening. Original save prompts remain absent.
- Arcade pause now freezes simulation, clears held keys, and rebases the clock
  when resuming. Start or Back resumes from either dialog; confirming NO returns
  to the first pause window; YES returns to the main menu. This was checked in
  the running original and native game. Two native paused captures three seconds
  apart were pixel-identical; resumed play advanced normally.
- The live pause test exposed texture IDs being reused across separate egui
  contexts. Front-end textures now reload when the context changes. The corrected
  pause border and the return to the main menu were visually rechecked.
- Native release build and strict app/VF4 Clippy checks pass after that fix.
  The 23 VF4 unit tests passed before extending the pause model for VS.
  Pause window transitions, exact translucency and audio behavior still need
  parity work; Free Training's full pause settings are not implemented.

No completion claim: Quest, most Training modes/settings, saves, full combat/CPU,
match presentation, VS results, replay/options and graphical parity remain open.

VS pause/results and Island surface (2026-12-06):

- VS pause offers character reselection and main-menu return; confirmation
  defaults to NO. Live original checks established clamped navigation and NO
  returning to the first row. Native reselection preserves the two fighters.
- VS results now wait for input, maintain session win counts and percentages,
  and offer rematch, character selection and main menu. Percentage rounding
  follows pauMakeVsEndMenu (0x232400), including 1/7 -> 12%/88%. The native
  macOS rematch restored health/time, increased 0-1 to 0-2 after the next
  match, and both exit paths were visually checked. Result presentation still
  lacks the original replay/winner camera and save interactions.
- 26 VF4 unit tests, strict app/VF4 Clippy, and the release build passed for
  these mode changes. Native controls used the local key helper and window
  capture; reference testing used the isolated PCSX2 data directory.
- The converter incorrectly supplied a translucent water-colored collision
  floor for Evolution UMI. A new Rust sand module reconstructs its initial
  76x76 grid from ELF data, sparse depressions, staggered repeating UVs and
  lighting; it resolves efumi_tex08 by name in EVOEF_UMI.TEX. Earlier VF4's
  water stage keeps its separate path. The geometry regression checks 38
  original live samples outside footprints and their normal neighborhoods,
  at 0.00005 world/UV tolerance and one color byte; it and converter Clippy
  pass. Full pack regeneration and native visual review are in progress.

Full-mode and graphics completion remains open. In particular, VS simultaneous
selection/stage selection, Quest, Training settings/lessons, persistence, CPU,
combat coverage, stage effects, cloth/face animation and match presentation
are not complete. Sand deformation and particles are not implemented yet.

The initial-sand pack finished successfully (fingerprint `adcb910bd39c1b5a`,
16 fighters / 44 stages). Its native UMI fight was visually checked in
`sand-native-active.png`; textured sand replaces the translucent fallback.
Native pause clamping was also checked with repeated Up inputs. The full
scene still differs materially from the original, so this is not a final demo.

### VS personal panels and records (continuing work)

Pack fingerprint `391681456a4a4dca` includes the converter's typed VS
portrait/figure offsets and appearance XOR table. Both native cursors
were operated independently and their chosen Goh/Brad matchup launched.
All attack/guard buttons now confirm; a ready player's full-body figure
is hidden. The incorrect single-player profile backdrop is omitted in VS.

The personal panels now use the original DSX artwork, original ASCII
counter atlas and UF_MESSAGE rank glyphs. Local per-side/per-character
records are stored in the existing atomic, backed-up VF4 save, separately
from the resettable VS session score. Completed matches update these
records once. Rank progression, selectable profiles, selector animations
and stage/costume selection remain incomplete. The default-name renderer
currently uses UF_MESSAGE glyphs; exact string-texture font parity remains
to be verified. No full-mode or graphical-parity completion is claimed.

The native VS personal-data flow was then exercised live: a completed CPU
match saved Goh's loss and Brad's win; character reselection displayed both;
Lei had independent 0/0 records; relaunching the process retained Goh/Brad's
records. Guard confirmed both players. The selector's two local menus now
cycle profiles, remember per-character choices, exchange profiles in mirror
matches, and return directly to the main menu. A three-second screenshot
comparison showed an unchanged timer while the menu was open.

A converter omission was fixed at MRG member classification: raw PTI images
inside WINTEX.MRG had been exported as BIN and were absent from the pack.
All four are now decoded/exported; the native menu uses its original green
player icon. Regenerated pack fingerprint: `ad90c0401b13fb9a` (16 fighters,
44 stages). Five converter UI tests, strict converter Clippy, 28 VF4 unit
tests and the 21 real-asset combat regression tests passed. The combat suite
ran before the WINTEX-only pack update. Host memory readings during this
iteration stayed approximately 37–45%; guarded conversion/builds completed.

These are incremental checks, not full mode or graphical parity acceptance.

### Local converter integration

The public Cargo dependency remains at `76acb2f`; these converter changes
are local and unpublished. For validation, Cargo's `paths` override points
to `../32_openkumite_work/vf4_complete_conv` via the ignored file
`target/vf4-run/local-converter.toml`. `cargo tree` confirms that openkumite,
kumite_packs and kumite_vf4 all resolve that checkout. This does not change
the published dependency pin or replace Cargo.lock's source entry.
Use `cargo --config target/vf4-run/local-converter.toml ...` for these local
builds/tests. A coordinated converter release and engine dependency update
remain required before delivery; a plain build still uses the public version.

### Main-menu visual work

Replaced the single oversized static ring with six independently rotating,
masked rings, using Console_MainSel_DispRing/DispRingOne at 0x25b140/0x25b7c0.
The two static masks are cached; frames only transform textured quads.
Also restored the electric cursor link, moving spark, white outline pulse
and blue glow from DispCursorWindowSub (0x25ae00). Live object inspection
distinguished table entry 78 (ring3 outline) from 98 (blue-tinted hikari).
Menu transition animations and exact phase alignment remain unfinished.
Removed a per-frame clone of the entire selector JSON from personal-panel
rendering; only the few selected sprites are copied for drawing.

### Free Training settings and jump corrections

The converter now exports typed Free Training windows, choices and each
character's state list; these local LibWindow definitions were missing from
the former symbol-prefix export. The regenerated format-6 pack fingerprint
is `33a5264af8293e83`. Six converter UI tests and strict converter Clippy pass.
See the converter's `docs/evolution_free_training.md` for source addresses.

The engine has native CPU-state/reaction settings, speed selection, ring
selection and exit navigation, rendered using converted text and window
art. Unfinished branches remain disabled. CPU counter-hit practice issues
an actual attack; evade and jump settings consume the converted controller
sequences. Jump setup previously requested the attack immediately and never
created a flight velocity. It now defers attack selection until button
release before takeoff, anchors the jump to the posed hips, and uses the
converted character flight duration. The input view now recognizes normal
jumps as airborne. Air damage truncates the original 0.8 multiplier: a
12-point jab deals 9 against the jumping dummy. Straight attacks now respect
successful evade motions; directional half-circular rules remain incomplete.

Eight basic dummy behavior cases match live PS2 jab results. A separate
53-frame Brad small-jump fixture matches animation timing, airborne status
and anchor height within 2 mm, including ascent pauses and landing. This
does not validate all directional/attack jumps or other characters. The
earlier 23 combat regressions and 30 unit tests passed before the final
jump synchronization refinement; subsequent verification is recorded below.

Full Training (recording, advanced states/actions, display options and
tutorial challenges), Quest, remaining Arcade/VS presentation, Options,
Replay and graphical parity are still unfinished. No final demo acceptance
or full-game completion is claimed.

The final jump refinement passed all 30 unit tests and all 24 real-asset
combat tests. Strict engine/app Clippy also passed. Live macOS checks
verified the CPU Jump setting, Ring 2 with settings retained, the speed
menu, and a paused scene whose two screenshots were pixel-identical.
Artifacts are in `target/vf4-run/training-v2-*`. A restart overlapped the
old process releasing its save lock, so that particular window deliberately
disabled saves; these checks exercised Training, not persistent records.
RAM briefly read 86.2% during process turnover and returned to 34.4%; the
95% cap was not reached.

### Training position controls

The converter additionally exports the two original edge positions at
0x4badc0. Native Center, Player/CPU edge, Save, Move and Delete commands
restart fighters in stance, clear active attacks and input state, and
preserve facing/camera when restoring a saved location. Saving is disabled
during combat motions/flight. Ring changes discard the prior saved position.
TRA1 edge coordinates were read after selecting both original menu actions:
(-3.6,-1.8) and (1.8,3.6), with facing +90/-90 degrees. Other ring offsets
come from frtrPositionSetting and still need live reference checks.

Pack fingerprint after this addition: `906803516dc3bb14`. Six converter UI
tests and six targeted Training fight tests pass, including saving/restoring
a camera and verifying that a canceled attack cannot hit after restoration.

Live testing caught a coordinate convention error in the first position
implementation: native model yaw is the negative of the original s16
heading. The fix is covered by an assertion against ordinary starting
stances, and the rebuilt window shows both fighters facing each other.
Ring 2's (-4.6,-2.8) edge offset was also checked live and added to the
fixture. Native save/center/restore/delete navigation was exercised; the
settings renderer now hides fighters/shadows as the original does. The
final build and strict engine/app Clippy pass. An older running build showed
unexpected memory growth; paused/active measurements of the latest build
are in progress before concluding that memory behavior is stable.

The subsequent 139-second paused/active/paused run stabilized near 470 MiB
RSS (macOS physical footprint about 283 MiB), with host RAM 33.5–33.9%.
See `training-memory-watch.log` and `training-memory-phase-*.log` for the
measurements. This did not reproduce the older process's approximately
11 GiB RSS; the cause remains unresolved, and the RAM guard stays enabled.
Heap inspection temporarily paused the process and caused audio underrun
messages during profiling, so that run is not audio continuity validation.
The final native save/center/restore recheck retained the edge placement and
correct facing (`training-position-final-restored.png`); the settings-screen
capture confirms hidden fighters and shadows (`training-position-hidden-native.png`).

### Hidden-window memory and Training counterattacks (2026-12-06)

A longer native run exposed 20.9 GiB of Metal graphics allocations (22.6 GiB
physical footprint). `Renderer::render_with` previously returned on an
occluded surface after queuing writes, without submitting them. Pose uploads
from the caller accumulated too. The renderer now acquires the surface first
and submits pending uploads even when acquisition fails, allowing staging
allocations to retire. The native VF4 front end sleeps on an occluded window
and resumes its simulation clock without replaying hidden time or held input.

A four-minute native test hid/restored the window twice. Graphics virtual
allocation stayed at 41.1 MiB (407 regions); physical footprint was 301 MiB
before hiding and 269 MiB at the final hidden sample, with a 347 MiB peak.
RSS settled around 466 MiB, hidden CPU use was 0%, and host RAM remained
below 40%. Evidence: `training-hidden-watch.log`,
`training-hidden-memory-{1,23,25,47}.log`. This verifies the observed
hidden-window leak, not every long-session memory behavior. The 93% RAM
stop guard remains enabled under the user's 95% limit.

Free Training now has the Counterattack-after-guarding branch. Choices use
converted per-character pad sequences, including random normal attacks,
P/2P, throws and the two designated mid attacks. Runtime uses its own
native deterministic random generator. Commands enter through ordinary
fighter controls and input buffering; they do not force attack animations.
Brad's four fixed choices match captured PS2 motion IDs and the first attack
frame after the guard lock. All sixteen characters' command tables load.
The broader original behavior still needs testing across characters, low
throws, attack strings and stance-specific exceptions. Vanessa's offensive
stance overrides and the crouching guard-cancel prelude remain open.

That comparison also exposed an extra native idle frame after hit/guard
stun expired. Buffered recognition now runs on the same frame that control
releases the zero lock. The fixture `evo_ps2_training_counter.json` records
all seven original choices and the lock timer. The reference guard animation
anticipates actual impact by two frames; that animation behavior remains
separate from this lock-timing correction.

The converter now exports original command-icon rectangles. Training text
renders CMD tags as P/K/G/direction sprites and respects explicit BR breaks.
This fixes missing P and down-P labels in the counter menu/help.

Validation for this update: release build passed; 31 VF4 unit tests and all
26 real-asset fight tests passed, including the roster lock/advantage suite
(112.23 s). All 6 converter UI tests passed. Strict Clippy passed for the
converter, VF4 simulation, renderer and application. Pack regeneration
completed with fingerprint `d3d2c76a2bd1d2b0`.

Native macOS keyboard testing opened the counter menu, verified P/down-P
icons and help, selected P, returned to CPU settings, resumed, walked into
range and triggered Brad's counter after guarding Akira. Screenshots
`training-counter-native-{menu,punch-help,selected,response-0,response-1}.png`
were visually inspected. The eight-second window recording is
`training-counter-native-test.mov`; this is test evidence, not the final
requested demo. Native RSS was about 442 MiB and host RAM 55.8% at the end.
No runtime errors appeared in `training-counter-native.log`.

Standalone game selection fix, 2026-12-06:

The Game data screen always offers MAIN GAME, including with no converted
packs. It opens a direct selector instead of cycling through games and
launching an intermediate game. Selecting an unconverted VF4 opens its own
disc page; selecting a converted VF4 launches its native front end. VF4
readiness checks its own manifest and assets directory, with no Tekken 3,
TTT or extras requirement. The desktop event loop now hands its window and
renderer between Game data and VF4, and VF4's title/main menu offer the
Game data button. Runtime errors still propagate to the launcher.

Validation: 9 active Game data tests and 9 active pack tests passed (3
existing integration tests ignored); strict application Clippy with all
targets and the macOS release build passed. Live macOS testing used a fresh
save profile and `vf4_menu_data`, containing only `packs/vf4`, no root
Tekken 3 manifest and no TTT pack. The selector launched VF4, both its title
and main menu returned to Game data, PLAY relaunched it, and restarting the
process retained VF4 and opened its title directly. A separate empty data
folder/profile confirmed VF4 can be selected before conversion and opens
its own CHOOSE DISC IMAGE page. No new conversion was needed for this UI
fix; the existing format-6 VF4 pack was used.

Evidence in `target/vf4-run/`: `standalone-selector.png`,
`standalone-selected-title.png`, `standalone-return.png`,
`standalone-main-menu.png`, `standalone-menu-return.png`,
`standalone-empty-vf4.png`, `standalone-restart-{title,menu}.png` and the
`standalone-*.log` test/build/runtime logs. Runtime logs showed no errors;
host RAM was 64.2% at the final check. The release app was left open at
VF4's main menu. This completes the standalone selection fix, not the full
VF4 port or graphical parity work described above.

## Main-menu animation and audio repair (2026-12-06)

The main menu now has a native 60 Hz presentation clock, square-root cursor
approach with the retail overshoot, collapse/move/expand submenu phases,
row entrance/exit motion, title stretch/fade, six rotating masked rings,
and the travelling rotating HIKARI spark. Cursor navigation stops at the
first and last rows. Main-menu launches and return-to-title defer dispatch
until the outgoing animation, rather than replacing the screen immediately.
Title-to-menu now includes the 30-frame mask fade and its own cue. Descriptions
wait for the cursor to settle. This is Rust presentation code; no guest code
executes in OpenKumite.

The reported black rectangle came from treating HIKARI's opaque dark atlas
background as alpha-over. The converter now declares that image additive;
the engine preserves its RGB with zero destination-occluding alpha. The spark
also retains its over-one brightness pulse through two additive passes.
The omitted GB atlas backdrop is restored, and the rings use the original
white alpha composition over that gradient. Electric link/spark sprites use
additive drawing. Ring masks are cached per egui context, not uploaded every
frame.

The converter exports direct MainSel cues that were absent from snd_name_tbl:
move 0x802, confirm 0x903, submenu/back 0x900, entrance 0x904, list restore 0x807,
and title-to-menu mask 0x806. Restore is not treated as an unconditional exit
sound. Character selector movement and confirmation now use system-bank sound
ids 926/925 (set 0, sequences 0/1). MainSel BGM is PS2_TOP, stream 41. Existing
format-6 packs have fallbacks; the local pack was regenerated from the user's
disc with the active converter and has fingerprint `2531a172b51dde81`.

Validation: eight menu/navigation/clock tests, seven disc-backed converter UI
tests, the real-texture Metal GPU blending regression, strict engine and
converter Clippy, and a macOS release build passed. The GPU regression checks
that HIKARI never darkens a gray background, including its opaque atlas corners.
Interactive testing exercised title entry, main navigation, Training entry,
FREE selector movement/confirmation, returning to Training and main, title exit
and re-entry. `target/vf4-run/menu-fixed-demo.mp4` includes captured system audio;
`menu-fixed-demo-inputs.json` records the inputs. The contact sheet and native
screenshot are `menu-fixed-contact.png` and `menu-fixed-native.png`.

This repair does not establish full original-game or graphical parity. Quest,
Command/Trial/Guide and several settings/replay flows remain incomplete as
recorded above. MainSel entrance/exit timing, mask details, text layout, selector
transitions/voices and combat SFX/VFX still need broader retail comparison.

### 2026-12-06: gameplay-demo facing and end-of-round cameras

The ordinary motion-transition path now consumes the old MOTHEAD exit turn
(flag `0x100`, default half-turn, setup 6/7/15 overrides, old mirror sign),
following `set_motion_main` at `0x200370`. Previously only throw escapes did
this, so Lau could recover from Akira's leg sweep still facing away and
continue walking/guarding backwards. Explicit paired throw/escape placement
still overrides the previous motion's turn. The existing 27 fight regressions
passed with this correction, including roster escapes, throw damage and frame
advantage; a new regression checks the exit heading in both stances.

The converter now exports `gameplay/cameras.json`: 288 authored camera tracks
from `pose_sicam_tbl`, eight half-float Hermite channels per track (eye, target,
roll and FOV), and all 17 characters' winner-pose mappings. Camera tangents use
seconds, unlike MOTDAT's frame/30 convention. The engine samples these curves
in the same model anchor frame used by the skeleton, including mirrored poses.
Recorded camera work samples for track 4 match within 0.00001 m in the checked-in
regression. A later audit found the reference motion-request prefix was wrong:
this establishes curve sampling, not verified playback of the requested winner
motion. A fresh matched winner-pose capture remains required.
All exported winner mappings are sampled for finite, nondegenerate
views and mirrored coordinates. Older packs without this file retain their
legacy camera; reconvert to get the authored shots.

Victory selection uses the original table's default three poses. The pose now
finishes before the next-round transition instead of being cut off at 180 pose
frames. The close-up hides the defeated fighter and fight HUD. A fresh round
reinitializes camera history, FOV and roll. The finishing shot holds its eye and
tracks the subject with the original stay-camera's 0.8 m dead zone / 0.02 easing,
preventing an orbit when the bodies cross after the decision.

Remaining limitations: this is not the original KO replay system; replay cuts,
slow-motion timing, stage-specific alternate winner cameras, winner selection
by held buttons, facial animation, cinematic masks and winner overlays still need parity work.
The stable finish shot is a native interim behavior, not a claim of complete
original finish/replay parity. Full game and graphics parity remain open.

The full disc pack was regenerated successfully with the new camera export
(fingerprint `fce5d9b63af476bd`). Strict Clippy passed for the app/engine and
converter. The deterministic Akira–Lau CPU-rank-3 check reached two KOs; the
finishing camera eye had zero drift across the 296 sampled pre-celebration
frames. Native macOS window captures are the final visual verification.

The second native match exposed opaque NYC foreground fences. NYC group 0
now uses the fence pass after the fighters, sorted by camera depth, with
per-vertex opacity `As * (1 - 1 / (1 + 0.1 * distance_to_eye_squared))`.
This follows `disp_stage_fence` (0x291150), `set_alpha_light_info` (0x28dbb0),
and `el_set_light_info` type 5 (0x28da38). The point at 0x4b89a0 is the live
camera eye, not its executable's initial value. An isolated PCSX2 capture
confirmed VU1 global alpha -1, material ambient alpha -0.5, point ambient
alpha 1 and attenuation (1, 0, 0.1). The converter already retains the object
display group, so this repair consumes that metadata without changing the
mesh or collision. NYC group 2 is now restricted to Free Training, as in
`disp_stage` 0x2917b0. Other stages' fence-pass selection is still pending.

The asset-independent Metal regression `vf4_fence` checks near/far opacity,
compositing over the fighter, depth rejection behind it, and unchanged opaque
materials. It passed on the host. Reference values and disassembly are in
`target/vf4-run/fence-light-reference.json` and `fence-vu1.txt`.

Final native verification: Akira–Lau on ARE and Sarah–Goh on NYC, CPU rank 3,
30-second rounds, driven through macOS keyboard events. Both matches reached
2–0, played the winner's pose and returned to the normal camera for a new
match. The NYC recording shows the foreground fence fading during the finish
and the authored Sarah close-up. The final engine run passed 35 unit tests,
2 camera tests and 27 fight tests; the fence GPU test, app/renderer strict
Clippy and release build also passed. RAM remained below the requested 95%
limit, with the guard configured to stop its jobs at 93%.

Demo: `target/vf4-run/vf4-two-fights-demo.mp4` (Akira–Lau first, then
Sarah–Goh). It contains native window recordings and system audio, trimmed
at match boundaries and cropped to the game viewport; no simulation state
was injected for either recording. Raw captures and input helper scripts
remain in the same directory for diagnosis. This demonstrates these repairs,
not completion of the remaining original-game parity work above.

### 2026-12-06: faces, ring-out and stage lighting follow-up

The converter exports the 33-node talking-face rig, its compact 31-joint skin,
per-costume deformation corrections and motion bindings. The engine plays
expression, blink and authored eye-rotation events. Expression meshes are
selected one at a time, including Akira's suffixed variants and eyelashes.
The Goh/Akira deformation regression matches captured PS2 matrices within
0.0001. The full VF4 suite passed 37 unit, 2 camera, 1 face, 27 fight and
2 ring-out tests. Opponent/camera gaze flags and broader live close-up comparison
remain open; this is not complete facial parity.

Ring boundaries now use enabled finite vertical polygons from the disc's
collision files. An entire walled stage no longer disables ring-out. Open
edges, New York/Castle corner openings, intact walls and broken Rome panels
have regression coverage. Wall hits select the named standing/down reactions,
clear incoming slide/launch, and play the first fence-break rebound inside.
The rebound's ring-out suppression clears on the next motion. Ring-out plays
the authored motion and timeline-38 `pp_fall` shift (also fixed in the
converter), awards the round with positive HP, shows HUD entry 34 and plays
SE_SYSTEM sequence 17. The winner's walking loop stops after the decision.
Body push/leash no longer drag a ring-out fighter back inside.

The fence regression now uses normal input `6P+K,P`, waits for recovery, walks
the victim through the opening, and checks that the next round restores it.
Native Metal renders and a desktop recording verified the New York corner
ring-out and the next round. Diagnostic starting positions were supplied;
subsequent movement was simulated normally. Evidence:
`target/vf4-run/ring-open-fixed.png`, `ring-corner-fixed.png`,
`ring-desktop.mov`, and `ring-desktop-3.png`.

Converter format 9 adds `gameplay/fences.json`: the original 24 panel/post
placements for Rome and Great Wall, EVOEF2 display groups and broken rail
remnants. The renderer now draws those effect models and changes visibility
from the simulation's broken panels, including shared posts. The meshes were
previously absent: they are not part of the static stage groups. Flying debris
and the authored fence-break motion remain unimplemented.

Lighting is based on VF4's own paths. Static stages now consume STAGE_LIGHT
and their normals; fighters retain ROB_LIGHT. All three infinite-light slots
are retained. Vertex-coloured scenery uses the original normal-light formula
`min(ambient + sum(diffuse / 2 * NdotL), 1) * vertex_rgb`, without material
ambient. Material-lit geometry keeps its separate scale. A live original
Castle color matrix at 0x924220 contained light columns (.7,.7,.7) and
(.3,.45,.6), ambient (0,.05,.05); the regression checks those factors.
The converter preserves RGB above 128 through valid glTF COLOR_0 plus a
`color_scale` extra, and preserves scenery material diffuse/ambient when the
mesh has no vertex colours. Asset and converter regressions cover these cases.

This is an initial lighting repair. Material specular, New York's separate
per-character search-light code, dynamic lights/shadows, mirrors/reflections,
other stage effect passes and the Castle snow comparison still need matched
reference checks. The Castle comparison is not pixel-aligned. Low-fence vault
reactions, region-specific outer-floor selection, downed ring-out variants,
KO replay and full finish-camera parity also remain open. Do not describe
these changes or the earlier two-fight recording as full gameplay/graphics parity.


The regenerated format-9 pack has fingerprint `772868ad9912ae1b`.
The final release was exercised in a live macOS Metal window with scripted
normal pad inputs: Rome, Goh vs Sarah, `6P+K,P`, recovery, then walking through
the broken panel. The recording shows the two hits, first rebound inside,
Ring Out with positive HP, round award, and Round 2. Only initial positions
were supplied through the diagnostic CLI. Live `--p1` now actually plays its
script before returning to keyboard input; previously only `--p2` worked.
The foreground fence uses the camera alpha pass. Evidence:
`target/vf4-run/vf4-fence-ringout-demo.mp4` (20 seconds, system audio),
`fence-live-final-1.png` through `-4.png`. This is a focused regression demo,
not the promised complete-game demo.

Great Wall's corresponding headless two-hit test also breaks its panel
(`fence-yam-pack9.png` / `.log`). Castle's new material export was visually
reviewed (`light-cas-pack9.png`), as were authored Akira/Sarah facial close-ups
(`face-akira-pack9.png`, `face-sarah-pack9.png`). These close-ups show expression
meshes correctly placed; they do not establish full gaze or animation parity.
The final Metal three-light and fence-alpha regressions, strict Clippy for
app/assets/render/VF4 and converter, and release build passed. Host RAM during
this final desktop review/encoding was about 54–57%.


## Browser and Android integration (2026-12-06)

The same Rust VF4 frontend now runs on WebAssembly and Android. Browser packs
use independent `vf4.pack`/`vf4.idx` storage, and VF4 can be the main game with
no Tekken pack installed. The converter accepts the browser worker's disc
stream and includes its manifest in the runtime asset root. Folder imports
also accept older format-9 packs that only have a root manifest. The browser
adapter checkpoints the completed pack before reopening it: the first full
ISO conversion exposed that reopening without the index discarded its output.
VF4 also bypasses Tekken extras installation.

Browser rendering initializes asynchronously and resizes only when the page
changes size. Resizing every event-loop iteration cleared the canvas and was
caught by the first live Chrome test. Browser keyboard, gamepads and the touch
pad feed the VF4 controls; touch labels are G/P/K with combination buttons.
Android has its own touch overlay and forwards lifecycle events to VF4,
releasing inputs, detaching the surface and pausing audio on suspension.

Local runtime evidence (generated assets and captures are not committed):

- Chrome/WebGPU: title, animated main menu, Arcade selection, Akira vs Aoi
  combat and pause. A fresh browser profile imported the entire 2.56 GB pack;
  its state reported VF4 playable with every Tekken pack absent. Reopening the
  same origin/profile loaded the stored pack. WebAudio was running and its
  clock advanced during combat; a WebAudio analyser measured nonzero output.
  Touch-only navigation, attacks and pause were exercised, along with returning
  to Game Data. Screenshots: `target/vf4-run/browser-vf4-storage/`.
- Installed Android API 35 arm64 emulator (`openkumite_test`): updated the APK
  without clearing its existing games/saves, selected VF4 independently,
  exercised Arcade and Free Training, touch movement/attacks, pause, and
  Home/background/resume. Free Training registered 25 damage after touch
  attacks. Evidence: `android-training-attacks.png` and silent screen recording
  `vf4-android-training.mp4` under `target/vf4-run/`.
- Host memory remained below the user's 95% limit; builds use two jobs and a
  monitor that terminates its own verification process group at 93%.

These checks establish functional browser/emulator gameplay, not complete
original-game parity or physical Android device coverage. The emulator's
surface-format fallback produces a brighter image than the tested Metal and
WebGPU paths; gamma/lighting parity across those devices remains to be resolved.
Quest, the other incomplete modes and the presentation gaps listed above
remain open. Windows/Linux runtime and physical gamepad testing are not part
of this validation.

### 2026-12-07: New York dynamic fighter lighting

The converter now exports `gameplay/dynamic_lights.json` from Evolution's
search-light initializer. The native Rust evaluator follows each fighter's
motion centre and the camera yaw, changing its light direction, colour and
ambient level. A separate per-model GPU environment applies to the body,
hand variants and facial meshes without borrowing skeletal matrix slots.
The unrotated source-to-fighter vector also drives each fighter's shadow.
Other stages keep their existing lighting; older packs without the new file
retain their previous appearance.

Eight live PS2 samples (Goh/Brad, idle, walking, evasion and crouching) are
recorded in `evo_ps2_dynamic_lights.json`. The integration check agrees within
0.0001 ambient, 0.001 colour and 0.0003 normalized direction; the movement
samples can straddle adjacent simulation ticks. Metal GPU checks cover
independent simultaneous model lights, restoring stage lighting, hemisphere
mapping, and independently moving/restoring shadow directions.

This is a bounded lighting improvement. The runtime currently supplies zero
for the original F+0x166 body-tilt adjustment; nonzero tilt still needs a
matched pose mapping. Building search-beam volumes, helicopter lighting,
animated scenery point/spot lights, reflections and material specular remain
open. These checks do not establish full stage or graphical parity.

Local verification for this change passed converter extraction/reference tests,
all four lighting GPU tests, strict engine/converter Clippy, and release builds
for macOS, browser and Android. The macOS and Chrome/WebGPU NYC Training
captures show Goh/Brad before and after movement; the native four-second
preview is `target/vf4-run/vf4-dynamic-lighting.mp4`. On the installed Android
emulator, Akira/Pai rendered on NYC, with touch movement, attacks and pause
exercised and no application panic or GPU validation error in the log. That
test temporarily set the first Arcade bout's stage to NYC and restored the
emulator's original course table afterward. Captures and logs are under
`target/vf4-run/dynamic-browser/` and `target/vf4-run/dynamic-android/`.
These are functional rendering checks, not a claim of identical colour
output across platforms or physical Android device validation.

### 2026-12-07: scenery lights, beam geometry, body tilt and planar reflections

The converter now retains all seven SI light-animation programs, including
Hermite tangents, plus New York's beam and red-beacon parameters. Native
scenery updates Aquarium's moving points and New York's fighter spotlights
and alternating red corner beacons on the simulation clock. Authored
EVOEF_NYC and EVOEF_ARE meshes supply the visible searchlight shafts and
fixtures; transparent/additive beams render after fighters with depth tests.
Reusable vertex buffers preserve fence fading while updating material-lit
scenery and beam transforms. The crossover arena also advances these effects.

The body-tilt input now uses rotating hip node 1 from the preceding pose,
while the light target stays at the current motion centre. Tests compare
four original Goh poses to within two short-angle units; using node 46's
rotation had incorrectly produced zero inclination.

Planar floor reflections render the current skinned models and opaque scenery
with a reflected projection, clip geometry below the plane, and composite
only through receiver geometry. The colour/depth targets are reused and
limited to a 1024-pixel longest side (under 8 MiB at square aspect, excluding
shared models/pipelines). Palace, Temple and WAV have receiver integration;
Temple's missing group 3 is restored in both converter mode lists and the
older-pack fallback. The reflection test verifies pose changes and prevents
reflection leaking beyond a receiver edge.

This does not close original graphical parity: authored mirmap glass still
uses the existing exclusion, the original water refraction/distortion pass
is not yet matched, and the Rome lightning/statue and helicopter event paths are not
connected by this change. The native floor composite currently uses a common
0.38 opacity, not a verified per-stage original coefficient. These remaining
gaps must not be described as finished original lighting/reflections.

WAV now uses its separate water surface (46x46 vertices, origin -4, step
8/45, y=4.3), rather than mistakenly applying a reflection to its y=4 pool
bottom. The converter exports the initializer and wave constants and the
11 named collision contacts with their radii. The Rust height-field update
uses the original Courant ratio 0.25, damping 0.985, impulse radius 0.1 and
depth -0.1. The three initial disturbances and moving fighter contacts feed
the simulation. The reflection surface follows that field and uses the
original display tint/alpha (128,136,144,40)/128. It has fixed boundary
heights, bounded allocation and pause-aware simulation ticks. This adds
real wave motion; it does not reproduce the separate PS2 refraction UV pass.

Verification: 92 fight regressions, four original-light/tilt comparisons,
two water stability/input checks, five Metal GPU tests, the disc-backed
converter extraction test, strict engine/converter Clippy, and macOS/web/
Android release builds passed. Chrome/WebGPU checked ARE, VIP and WAV with
movement, attacks and pause. The installed Android AVD checked NYC, ARE,
VIP and WAV using touch controls. All paused scene captures were identical
across a 1.5-second wait. No GPU validation error or application panic was
seen in the successful runs. Android's temporary first-bout fixtures were
restored byte-for-byte; the emulator was then closed. An earlier browser
attempt used cached, incomplete WASM during packaging and was discarded;
final checks used the completed build and fresh browser storage.

The 16-second native preview (NYC, ARE, VIP, WAV, with captured game audio)
is `target/vf4-run/vf4-lighting-reflections.mp4`. Temporary PNG sequences,
segment videos and browser profiles were removed after verification.
Reference logs/screens remain in `lighting5-*` under the same directory.
Observed host RAM during the final builds/checks was about 60–62%, with
more than 48 GiB disk space free. These checks use the regenerated local
converter development pack; the engine's pinned converter revision still
needs updating when the converter branch is integrated for release.

### 2026-12-07: glass, water refraction, material highlights and Rome lightning

Native Rust/WGPU work now also includes:

- Planar mirror-mapped glass uses a live reflected scene, clipped to each
  authored plane. Coplanar panes share a capture; at most four 512-pixel targets
  are retained. Curved mirmap ornaments are still excluded.
- WAV has a separate underwater capture. Wave normals refract submerged
  scenery/body details while the main depth buffer protects above-water bodies.
  The reflection image is distorted by the same wave field. Reflection and
  refraction targets are bounded to 1024 pixels on their longest side.
- The converter preserves material specular RGB and power in GLB extras.
  Material-lit scenery evaluates the original squared reflected-eye lobe;
  vertex-colour scenery retains its separate original lighting path. This is
  not a complete fighter/material specular implementation.
- Rome uses the retail eight-way sky/bolt table, the authored bolt transforms,
  afterimage sequence and SI light curves. Its original intact statue draw
  groups are restored. The effect RNG uses the original LCG with an independent
  seed; shared global effect-RNG ordering and statue destruction are not ported.

The original PS2's Rome light output was sampled through PINE and added as
`evo_ps2_rome_lights.json`. All 20 sampled RGB results match the native curve
within 0.002 before the renderer's half-scale conversion. This verifies the
light curves, not the random event sequence or complete stage imagery.
The loaded reference save had a black floor under PCSX2's software renderer;
that screenshot is unsuitable as proof of whole-frame visual parity.

Eight GPU regressions pass, including vertical-plane clipping and water
refraction with foreground depth preservation. Seven core lighting tests and
both water tests pass with the actual converted assets. Four converter tests
pass with the retail ISO, including material extras and Rome table extraction.
Strict engine and converter Clippy pass. The rendering preview is
`target/vf4-run/vf4-glass-water-lightning.mp4`.

**Still open — do not call graphical parity complete:** Castle snow timing and depth
against the PS2 reference, Rome statue destruction and its event light, helicopter
appearance rules/flight/search-light integration, fence debris and distance
substitution, curved mirmap surfaces, exact glass/water mapping and blending,
per-stage reflection strength, the remaining material/fighter highlights,
cloth/hair dynamics, and matched camera/pose comparisons across every arena.
Glass Fresnel and water optics are high-level approximations pending matched
original VU-path measurements. Old packs without new optional exports retain
fallback behaviour; the distributed converter dependency still needs to be
updated to include this converter work before release.

Visual review then exposed an independent texture-addressing bug: the VF4
loader kept only wrapS and the renderer's default sampler always repeated U.
Both axes are now retained, with all four repeat/clamp combinations. A GPU
regression samples outside both texture bounds and checks the expected texel
for each combination. This applies to fighter and scenery textures.

Final macOS, web and Android release builds pass with the texture-axis fix.
Chrome/WebGPU and the installed Android emulator each exercised TRA1, ROM
and WAV with movement and pause. All six paused captures were pixel-identical
after waiting; no application panic or GPU validation error was reported.
The Android course fixture was restored byte-for-byte. Final Android Rome
and WAV screenshots were inspected, including the restored statues and
water surface. The refreshed 18-second preview includes these three arenas
at 960x720/60 fps with captured game audio. Temporary recording frames and
browser profiles were removed, and the Android emulator was closed.
The verification manifest is `target/vf4-run/graphics8-verification.json`;
about 48 GiB of disk space remained after cleanup.

## Statue destruction, fence fragments and secondary motion (December 7 follow-up)

The converter now exports Rome's ten destruction records, timed sprite/effect
sequences, eleven EP motion bindings and the ROM/YAM fence fragment bindings
(including skipped placeholder nodes). The native renderer plays the original
33-node effect rig, replaces intact statues with their broken groups, retains
rubble across rounds, and connects event light program 5. Fence panels break
individually; a post's fragment animation starts only after both adjacent panels
break. Buffers are reused and finished fence instances are released.

`gameplay/secondary.json` contains 48 costume tables plus 135 default-accessory
chains from OSGT files. These include Sarah's ponytail and Lau's separate braid.
The Rust chain solver uses authored roots, link lengths, stiffness, drag,
gravity, rest angles and axis/angle constraints. It advances at simulation rate,
collides against body spheres/floor, resets on discontinuities, and is included
in fight snapshots. Combat collision uses the original posed skeleton, so these
cosmetic changes do not change hit detection. Cloth surfaces use the converted
`d_*` triangles with pinned attachments, structural/bending constraints and body
collision. Front and underside layers share the same simulated surface by rest-position mapping; they cannot drift apart. The shader draws only the facing material side, preventing depth fighting as the cloth folds. Their normals and combined shadow vertices follow the deformation.
The mixed-fighter renderer also advances these surfaces.

This closes the missing-render-path gaps, not a full original-game parity audit.
The cloth integrator and its attachment inference are native approximations;
original linked-chain constraints, cloth self-collision, every Quest accessory,
original statue event sound/RNG/rearming semantics, and fence generic particle
and distance-substitution parity remain to verify or implement. Cloth surface
state resets on replay discontinuities rather than being stored in Fight
snapshots. All native/browser converter references now target the matching format-13
converter, so the built-in conversion flow produces this metadata. Older
packs require reconversion.

Validation so far: 97 core unit tests, 92 combat regression tests, three
actual-pack destruction/costume checks (32 converted costumes, 275 bound chains), and retail converter extraction tests
pass. Converter and engine strict Clippy pass. Native screenshots show the
statue explosion/fragments, broken fence fragments, Sarah/Pai clothing and
Lau/Akira braid/apron/ribbons. Browser/WebGPU ROM and YAM runs load the new
metadata, accept movement/attacks, and remain pixel-identical while paused.
Final macOS, browser and Android builds pass. The installed Android emulator
and Chrome/WebGPU each exercised ROM and YAM with combat input and pause;
all four paused image pairs are pixel-identical, with no application panic or
GPU validation error. The Android course table was restored byte-for-byte and
its temporary display-size override reset. All nine GPU regressions pass,
including two-material cloth facing independent of draw order. Native event
traces confirm statue 7 becomes persistent rubble and the three fence fragment
instances retire after their authored animations. The final native build was
smoke-tested again after the mirrored-projection winding correction.

Demo: `target/vf4-run/vf4-destruction-cloth-hair.mp4` (21 seconds, 960x720,
60 fps, captured audio and segment subtitles). Its first twelve seconds show
scripted training combat; the last nine show explicitly labelled statue/fence
inspection fixtures. Screenshots were visually reviewed and the complete MP4
decoded without errors. Verification: `target/vf4-run/secondary-verification.json`.
Raw recording frames and temporary browser profiles were removed; about
47.4 GiB remained free. No full graphical-parity claim or release is made.

### Sarah ponytail overswing correction

A stationary-head regression reproduced persistent oscillation with the retail
zero-drag ponytail settings. The native PBD solver was retaining too much
constraint-correction momentum. Flexible chains of four or more links now use
0.18 numerical drag in addition to authored drag, and velocity is bounded to
0.35 link lengths per tick (capped at the previous 0.15 m limit). This is an
explicit native stabilization choice, not a claim that those constants exist
in the original game. Original converter stiffness, gravity and angular limits
remain intact; no bad source parameters were found.

The settling fixture's peak residual motion fell from 0.00326 m/tick to below
0.000001 m/tick while preserving motion under an animated head. In the repeated
360-frame Sarah/Pai gameplay sequence, RMS movement of the final ponytail joint
relative to the head fell from 0.1379 to 0.0454 m/tick (about 67%). Fighter
motions, positions and HP match the before trace exactly. All 98 core tests and
three converted-pack checks pass, including the 32-costume attachment sweep.
New recording: `target/vf4-run/sarah-hair-corrected.mp4` (10 seconds, 60 fps).

The correction also passes strict Clippy, the macOS release build, and browser
and Android builds. Sarah gameplay was exercised and visually reviewed on
macOS, Chrome/WebGPU and the local Android emulator; pause captures remain
pixel-identical on browser and Android. The temporary Android course fixture
and display resolution were restored after testing.

### Integration for review (December 8)

The engine, pack manager, VF4 development tools and browser converter now
pin converter commit `8ef28f7830bd010a96452c1d5f06fc62dabc32ff`
([converter PR #4](https://github.com/openkumite/ok_vf4_converter/pull/4)).
Pack format 13 includes the training and graphics metadata above. Root and
fuzz lockfiles also update serde_json to 1.0.157, as required by the dependency
audit. Full original-game parity remains open.


### Castle snow

The current Castle ring (`CAS`) reads the existing `stages/effects/evoef_cas.glb`
export. Group 64 supplies the snow texture. Groups 65–96 and 97–128 supply
two animated sprays of powder. Groups 129 and 130 supply the falling flakes.
A pack without the optional effect file keeps its base stage.

The shared VF4 renderer samples contacts on simulation ticks, including
ticks with no draw. A 129 × 129 grid stores the compressed surface and
raised edges in ring coordinates. The next frame joins nearby contacts of
the same foot or hip. Airborne frames break the track. Fresh contacts can
start a spray, and resting on the same spot does not keep emitting particles.
The arena preview runs the snowfall without fighter contacts. This is a
visual approximation. Wind, depth, displacement and particle triggers still
need matched PS2 measurements.

With a converted pack and a GPU, set `OPENKUMITE_ASSETS` to the installation
root and run `cargo test --release -p openkumite --lib vf4front::snow -- --include-ignored`.
The Castle test moves Lion out and back over 100 ticks before the first draw.
