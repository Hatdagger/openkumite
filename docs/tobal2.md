# Tobal 2 native port

## Start a game

Select **Game data → Main game → Tobal 2**. Convert your SLPM-86033
disc locally, then choose Play. Keep the CUE and BIN together. The build
was tested with the English v1.01b patch. It reads the original models,
motion banks, palettes and arena from the converted files. The desktop,
browser and Android hosts share the Rust simulation and renderer.

Convert an older two-fighter pack again. The compact pack now includes
the ten fighters, both outfits, portraits, title and selection scenery.
A current full gallery export also works.

The title screen starts on **Tournament**. Use Up or Down to select **VS**
and press Start or an attack button. Quest, Training and Options are dimmed
because those modes are unavailable.

- **Tournament** lets one player fight the other nine starters. The CPU
  approaches, guards, chooses different attacks and attempts timed follow-ups.
  Start after a win advances to the next opponent. A loss or draw lets you
  retry the same opponent. The final win leads to a champion screen. This
  ladder follows roster order and uses arena 632 throughout.
- **VS** lets two local players choose simultaneously. Each player can
  confirm independently. The first confirmed fighter appears in the arena
  preview while the other player chooses. Back cancels a locked choice.
  After a match, press Start to return to character select.

The starting roster in selection order is **Chuji, Epon, Oliems, Hom, Fei,
Mary, Ill, Gren, Doctor V and Chaco**. Left and Right scroll the portraits.
Up or Down switches between the two costumes. Confirm with Start or any
attack. On the title and select screens, Back or the guard button goes back
one step. Back on the title returns to Game data.

During a fight, Start skips READY, pauses or resumes. Escape or Back returns
to character select. M toggles sound on a keyboard.

| Action | Player 1 | Player 2 |
| --- | --- | --- |
| Approach, retreat and sidestep | W A S D | Arrow keys |
| Mid, high and low attack | F, G, V | Numpad 4, 5, 1 |
| Guard | B | Numpad 2 |
| Start | Enter or Space | Right Shift or Numpad Enter |

The game uses OpenKumite's controller assignments. The four attack buttons
map to mid, high, low and guard in that order. Hold down while guarding to
block low. Press toward the opponent with high or low for a different
opening attack. Some attacks accept a follow-up during the move.

On desktop you can also open a current full gallery export or a match pack
directly. Add `--vs` to open two-player selection. The screenshot commands
show the title, a VS selection and a CPU match. Match screenshots default
to Chuji against Epon. Use quotes around `"Doctor V"` on the command line.

```sh
openkumite --tobal2 /path/to/export
openkumite --tobal2 /path/to/export --title --shot title.png
openkumite --tobal2 /path/to/export --vs --select --p2 Gren --shot select.png
openkumite --tobal2 /path/to/export --p1 Mary --p1-alt --p2 Chaco --frames 23 --shot contact.png
```

## Title and character select

The [menu renderer](../app/src/games/tobal2/art.rs) combines the logo
and portraits with geometry and textures from backdrops 635 and 636.
Separate texture memory keeps the portraits from overwriting the logo.
The native renderer draws the small English labels and the selection
cursor. Their typography, transitions, lighting and animation timing can
differ from the PS1 game. The Quest save slot and unlockables are absent.

## Match graphics

The [match view](../app/src/games/tobal2/frame.rs) projects the models from
your pack into a 512×480 frame. OpenKumite scales that frame to 4:3 with
nearest sampling and adds black borders when necessary. The original
pixel aspect matters for the apparent height of the fighters.

Arena 632 combines three rows of panorama tiles, the ring and the spires.
The floor uses the color of each tile. The spires use the colors of their
individual corners. The model lighting reads directions, RGB weights and
ambient color from the stage. Textured faces address the palette and texture page
stored in the packet. The health gauges, names, timer, READY, K.O. and
PERFECT use sprites from the two match records. OpenKumite still supplies
pause and result prompts.

To compare against the PS1 version, select Chuji on the left and Epon on
the right with their first costumes in this arena. Compare the same point
in the idle cycle. The opening camera places the floor under the origin
at row 446, the health strips on rows 54–65 and the top of the central
spire near row 19. Check movement, contact and the round result separately.
The local graphics tests check framing, both gauges, the READY overlay
and a change at contact. Run them with a local pack or gallery export.

```sh
OK_TOBAL2_EXPORT=/path/to/export cargo test --release -p openkumite --lib games::tobal2 -- --include-ignored
```

## Scope

This is a local play prototype. The [fight](../crates/kumite_game/src/tobal2/fight.rs)
samples the clips at 60 ticks per second. It uses the opening attack tables,
phase markers, script damage fields and a subset of the timed links. Contact
tests use the animated hand and foot targets against body and leg capsules.
A knockout, ring out or 60-second timeout ends the round.

The [rig](../crates/kumite_game/src/tobal2/rig.rs) estimates bend planes and
secondary joints. The render path uses a depth buffer. Polygon ordering,
lighting, shadows, camera tracking and effect timing can still differ from
the PS1 game. Collision volumes, hit reactions, guard, CPU decisions,
damage trails and synthesized impact sounds are provisional.
The original sound events, throws, complete move scripts, unlockable
fighters, additional arenas, netplay and Cross-fight are outside this milestone.
The reference comparisons below only cover the specified routines.

## Motion playback

The [converter](https://github.com/openkumite/ok_tobal2_converter) reads motion
banks in the third block of ALLBIN groups 2, 6 and 7. The engine uses only
its portable Rust reader. The desktop tools, gallery and media processing
stay outside the runtime.

[The sampler](../crates/kumite_game/src/tobal2/motion.rs) reads a clip at an
integer tick into a reusable buffer. The first frame is zero. A clip with
62 frames ends at tick 61. Implicit constants, static values, linear keys,
eased keys and paired values follow separate paths. A paired value carries
a tangent. The PS1 routine rounds the two contributions to the curve separately.
Only explicitly timed intermediate keys bypass the curve. Seeking, backwards
sampling and sequential playback have the same result.

The active component count comes from the layout flags. Temporary storage
allows 73 components. The final partial byte of a descriptor is padding.

## One clock for action and pose

The [action player](../crates/kumite_game/src/tobal2/action.rs) opens the
second and third blocks of the same bank along with the exported shared
tables. It selects a clip by the disc action ID. Frame 1 samples motion
tick 0. Sampling another valid frame requires no warm-up. The positions,
angles and auxiliary values borrow the caller's buffer.

The three phase markers bound startup, active and recovery periods.
The frame at a boundary belongs to the next period. A marker of 255 keeps
its sentinel value, while finite values are capped at the frame count.
An all-zero record has no phases. Empty intervals are allowed. The phase
alone cannot establish a hit. The attack script, fighter state and
collision volumes still matter.

The archive test compares flags, frame count, starting phase, effective
markers, the associated two-byte table entry and script offsets for all
11,928 actions against the disc loader. A second digest covers phase
transitions over all 23,223 frames of the two initial banks. It uses the
original routine with no interrupting state changes. Hit stop, cancels,
controller input, damage and full fights remain unverified.

## Stage positions and follow-up attacks

[Placement](../crates/kumite_game/src/tobal2/placement.rs) turns the
local targets into stage positions. The PS1 table mirrors each quarter
turn, repeating the sample at either side of the boundary. Each signed
product is shifted before addition. Anchoring the root subtracts its
rotated position after that rounding step. The checks cover all 4,096
facings and both anchor modes over 23,223 frames. They use the same
stage origin and advance the heading by 571 units per frame.

[Links](../crates/kumite_game/src/tobal2/links.rs) reads the static part
of an action script on entry. Once an input slot has been matched, an
unconditional follow-up may start immediately, be buffered for a later
frame or expire. The comparison starts with a fresh slot table for each
action and tests each timed link on every frame of that action. The PS1
routine accepted 1,474 immediately, buffered 3,222 and rejected 6,425.
This tests the timing decision in isolation. It excludes conditional
cancels, timed events and the mapping from a controller to a slot.

## Reproduce the checks

Use your own SLPM-86033 disc. An existing archive export with unpacked `parts/` works for
motion tests. The action test needs the shared `parts/actions.bin` table
from converter PR #4 or later. To make a new export, run the following in the converter repository.

```sh
cargo run --locked --release -- /path/to/disc.cue /path/to/export --archive-only
```

Run the local reference checks and the synthetic unit tests from OpenKumite.

```sh
OK_TOBAL2_CUE=/path/to/disc.cue cargo test --locked --release -p openkumite --lib tobal2_disc -- --ignored
OK_TOBAL2_EXPORT=/path/to/export cargo test --locked --release -p kumite_game --lib tobal2 -- --include-ignored
```

The reference was collected from the motion evaluation routine in a local
English v1.01b copy of SLPM-86033. It uses the disc's frame count minus one
as the inclusive end tick. The test streams all active components as signed
little-endian 16-bit values in ascending bank, clip, tick and channel order.
Only digests and counts are stored in this repository.

| Coverage | Clips | Poses | Channel values |
| --- | ---: | ---: | ---: |
| Bank 616 | 180 | 11,625 | 732,375 |
| Bank 618 | 195 | 11,598 | 732,738 |
| All 262 banks, including three empty records | 11,928 | 834,609 | 55,197,482 |

These checks end before the skeleton transforms. The next comparisons need
to cover joint placement, movement from controller inputs, contacts and
damage. The roster tests separately check that both costumes render and
each CPU can finish a round against an idle opponent on either side.
