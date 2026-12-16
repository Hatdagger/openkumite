# Tobal 2 native port

## Start a game

Select **Game data → Main game → Tobal 2**. Convert your SLPM-86033
disc locally, then choose Play. Keep the CUE and BIN together. The build
was tested with the English v1.01b patch. It reads the original models,
motion banks, palettes and scenery from the converted files. The desktop,
browser and Android hosts share the Rust simulation and renderer.

Convert older packs again for the roster catalog, battle models, move
banks, arenas and title demos. The current pack has 200 battle entries.
**Game data → Unlock All Characters** starts on. Switch it off to play with
the ten starters and your earned roster. The switch changes availability,
leaving earned unlocks intact. Quest heroes are the ten starters in either
case. [Cross-fight](crossover.md#tobal-2) also reads this pack.

## Multiplayer

These are OpenKumite extensions to the PS1 modes. Use **Multiplayer** on the title
screen. Up and Down select a row, Left and Right change its value. Select **Play**
and press Start. Use the usual local assignments for P1 and P2. Assign extra
controllers to P3 and P4. Each online device controls one seat using its first pad.

| Mode | Players | Rules |
| --- | --- | --- |
| Free for all | 2–4 | Target the nearest survivor. Last fighter standing wins. |
| 2 vs 2 | 4 | P1 and P3 face P2 and P4. Teammates cannot hit each other. |
| Quest | 2–4 | Explore together. All heroes enter each encounter against one CPU opponent. |

Free-for-all and team battles run for one round. At 90 seconds, remaining
team HP decides the result. Equal top scores draw. In fighter select, Left
and Right move by one, Up and Down jump ten. High switches outfits when
available. Middle or Start confirms, Guard cancels. P1 advances the result.

### Online rooms

1. Use the same build, game pack, mode, player count, five digits and Matchbox
   server on every device. Run `matchbox_server 127.0.0.1:3536` for testing
   on one computer. Other devices need a reachable server. An HTTPS browser
   needs a secure WebSocket endpoint.
2. Choose **Host** on one device and **Join** on the others. In the room row,
   Left and Right select a digit. Middle increments it and High decrements it.
   Select **Signal** to edit the server with a keyboard, or pass `--signal URL`
   on desktop. Enter finishes editing.
3. Choose **Play**. Host is P1, guests take seats in connection order. Wait for
   all seats. The host supplies the arena, roster and any Quest checkpoint.
   Each step waits for confirmed pads with a five-frame input lead. A disconnect
   ends the session. Rejoin in the same order when loading the same heroes.

### Co-op saves

Choose **Continue or Start** to resume a party of that size, or **New Game**
to replace that party's campaign after confirming heroes. One player can
trigger travel, stairs or combat for the group. Pickups go to the player who
collects them. Open individual inventories with Low. Each hero has their
own HP, items, gold, equipment, learned skills and capture record. Only the
hero who lands a successful capture earns that creature. P1's hero determines
the Mine 1 mirror opponent. The party shares cleared rooms and dungeon keys.

Local saves use `openkumite_tobal2_local_N.json`, online campaigns use
`openkumite_tobal2_host_N.json` on the host, with N equal to the party size.
They are separate from solo Quest. Online guests do not import the host's
progress. The game checkpoints before an encounter and after its result.
Restarting a session resumes exploration or retries a pending encounter.

## Play modes

Use Up or Down on the title screen, then press Start or an attack button.

- **Tournament** has 13 fights, including the player's character in a
  different costume. The last three opponents are Mufu, Nork and Udan.
  Win the required number of rounds and press Start to advance. A draw
  repeats the round. Losing a match and choosing to retry counts as a
  continue. An older ten-fighter pack lacks the bosses and cannot earn
  Tournament rewards.
- **VS** lets two players choose simultaneously. Each player confirms
  independently. Back cancels a locked choice. Play through the set and
  press Start to return to character select.
- **Quest** saves a single expedition. Pick New Game and choose a starter
  or select Continue to resume. Back while walking saves and returns to the Quest menu.
- **Training** lets player one choose both fighters. Health refills and
  the clock stays off. Watch the motion number, frame, damage and combo
  count. Pause with Start. Use Left or Right to choose Stand, Guard, CPU
  or Player 2. Press the first attack button while paused to reset.
- **Options** includes game setup, the last saved VS round, the monster
  list and Training opponent. Left or Right changes a setting. Defaults
  are Normal, two winning rounds, 60 seconds, recovery off and stereo.
  The timer choices are 15, 30, 40, 60, 99 seconds and unlimited.
  Recovery carries the winner's remaining health plus 10–50 percent into
  the next round. With recovery off both sides start each round at full health.

- **Multiplayer** opens local and online party setup. See [Multiplayer](#multiplayer).

The starting roster in selection order is **Chuji, Epon, Oliems, Hom, Fei,
Mary, Ill, Gren, Doctor V and Chaco**. Left and Right scroll the portraits.
Up or Down switches between the two costumes. Confirm with Start or any
attack. On the title and select screens, Back or the guard button goes back
one step. Back on the title returns to Game data.

During a fight, Start skips READY, pauses or resumes. Escape or Back leaves the match. M toggles sound on a keyboard.

| Action | Player 1 | Player 2 |
| --- | --- | --- |
| Approach, retreat and sidestep | W A S D | Arrow keys |
| Mid, high and low attack | F, G, V | Numpad 4, 5, 1 |
| Guard | B | Numpad 2 |
| Start | Enter or Space | Right Shift or Numpad Enter |

The game uses OpenKumite's controller assignments. The four attack buttons
map to mid, high, low and guard in that order. Hold down while guarding to
block low. Guard plus high or low selects another opener. Quest uses
Guard plus low for a stone. Tap a direction once or twice and press an
attack for a directional move. The single tap window lasts ten ticks
including the initial press. Some attacks accept a follow-up during the move.

On desktop you can also open a current full gallery export or a match pack
directly. Add `--vs` to open two-player selection. The screenshot commands
show the title, a VS selection and a CPU match. Match screenshots default
to Chuji against Epon. Use quotes around `"Doctor V"` on the command line.

```sh
openkumite --tobal2 /path/to/export
openkumite --tobal2 /path/to/export --title --shot title.png
openkumite --tobal2 /path/to/export --vs --select --p2 Gren --shot select.png
openkumite --tobal2 /path/to/export --arena 645 --p1 Mary --p1-alt --p2 Chaco --frames 23 --shot contact.png
```

## Title and character select

The [menu renderer](../app/src/games/tobal2/art.rs) combines the logo
and portraits with geometry and textures from backdrops 635 and 636.
Separate texture memory keeps the portraits from overwriting the logo.
The native renderer draws the small English labels and the selection
cursor. Their typography, transitions, lighting and animation timing can
differ from the PS1 game. Hidden fighter cards currently show numbers and names.

## Quest and hidden characters

**Reconvert your disc for the 3D rooms.** The converter reads 51 sets of
scene resources, including 88 floor layouts and a separate dialogue bank.
The native game uses a subset of these scenes. It reads the opening speech
separately on the English v1.01b disc. Previous Quest saves keep the hero,
dungeon, floor, HP, stones, key and earned unlocks. Since old grid positions
do not identify a location in a 3D room, the hero returns to the floor
entrance and individual encounter and pickup positions reset once.

### First expedition

1. Select **Quest → New Game** and choose a starter and costume. Press
   an attack to advance dialogue or Back to skip the opening.
2. Walk using the directional pad or WASD. Use the first attack (F) to
   interact with a nearby marker. At the inn entrance, F takes you to town.
3. In town, press the second attack (G) to choose a destination. Select
   Practice to enter the first dungeon. The other destinations are the
   shop, inn and temple. You can also approach a marker and press F.
4. Approach a purple stone and use F to take it. Approaching an enemy
   starts a fight in the room. Defeat an enemy for the key, then press F at
   the green stairs. Press Start after a battle to resume the expedition.
   The marker at the entrance leads back to town.
5. For a capture, throw a purple stone while standing still with Guard
   and Low together (B and V). It must land the final hit on a living
   monster with 1–9 HP. Misses and blocks cost a stone. In the Options
   monster list, F marks a fought opponent and C marks one you can play.
   Defeat sends you to the inn and resets the current dungeon and bag.

### Inventory and progression

Press Start or Low (V) to open the status panel. Use the directional pad
to select an entry, F to confirm and Guard (B) or Back to return.
The panel shows the selected fighter, limb levels and experience, the five
gem slots, food, gold and elapsed play time. During conversations, inventory
management and battles, time advances while food and poison stay paused.
Saves made before this update count earlier walking and resting time only.

- **Item** holds up to eight items. Eat food to refill stamina. Old meat
  poisons the hero. Each new expedition shuffles potion colors. The save
  retains their effects and which ones the hero has identified.
- **Rest** spends stamina to regenerate HP. Dungeon travel consumes food
  gradually and restores missing HP. Starvation and poison drain HP.
- **Equip** has five slots. Choose an empty slot and a gem in the bag.
  Select an equipped gem to remove it. The priest can lift a curse.
- Win fights to earn gold. The shop lets you buy and sell. Attacks,
  damage and guarding affect the body-part experience shown on the status
  panel. Every 100 points increases a level. Grab progression still needs
  the native throw system.

The route covers Practice, Pyramid, Desert Ship, Mine 1, Mini Mine,
Mine 2, Castle and Final Cave. Clearing Practice, Pyramid, Desert Ship
and Castle awards Chocobo, Mark, Dog and Mark 2 respectively. The mine
mirror depends on the hero. Rewards use native progress only.

### Comparison limits

The [Quest guide](https://gamefaqs.gamespot.com/ps/199026-tobal-2/faqs/4654)
and local PS1 captures informed the inventory, food and experience rules.
The native game currently reuses disc layouts with its own floor order,
movement boundaries, encounters, item placement, travel links and events.
Interaction markers stand in for many objects and NPCs. The complete
village, story branches, animated objects, generated dungeons, equipment
and potion catalog, prices, stat growth, failure rules and original camera
still require further work. The route tests exercise the native progression
rules. They do not establish matching PS1 outcomes.

### Other unlocks

Easy, Normal and Hard Tournament clears award Mufu, Nork and Udan
respectively. Separate rewards track no-continue clears, monster clears
and all ten starter endings at each difficulty. The native build records
clears and has no ending movies yet.

New fights use 256 HP per fighter, matching the starting fields of all
106 recordings. Older Quest saves scale once from 100 to 256. VS replays
retain their saved starting health.

VS automatically keeps the last completed round of up to 36,000 input
frames. Playback uses both players' recorded directions and buttons.
SLPM-86033 checks the incremented counters at 0x8006f134 and 0x80070aa8
against 101 for Tri Horn and Spike Shield. The 14 demo groups in ALLBIN
1108 contain 106 matches. Leave the title screen idle for ten seconds to
start the next recording. The game reads the stage, both outfits and
both players' inputs from your disc. Across the full rotation the decoder
reproduced all 156,656 input pairs. The native simulation still produces
different contacts, movement and winners. Completed demonstrations count
toward Black Chocobo. Interrupting one returns to the title. The Green and Gray monster
features and their special rewards are still missing. The earned roster uses native play. The global switch does not import a PS1 save or award completion credit.

The save is `openkumite_save_tobal2.json` in the normal save directory
or browser storage. The [progress rules](../crates/kumite_game/src/tobal2/quest.rs)
use the disc tables, the [Quest guide](https://gamefaqs.gamespot.com/ps/199026-tobal-2/faqs/4654),
the [monster list](https://gamefaqs.gamespot.com/ps/199026-tobal-2/faqs/4651)
and the [move guide](https://gamefaqs.gamespot.com/ps/199026-tobal-2/faqs/4650).
Where published replay counts disagree, the checks in this disc revision
take precedence.

## Match graphics

The [match view](../app/src/games/tobal2/frame.rs) projects the models from
your pack into a 512×480 frame. OpenKumite scales that frame to 4:3 with
nearest sampling and adds black borders when necessary. The original
pixel aspect matters for the apparent height of the fighters.

Tournament uses the disc's 13-stage sequence. VS chooses from 15 arenas
and tries to avoid the last 11. Training uses 635. A saved VS round keeps
its original stage. Use `--arena` with one of the archive numbers 632,
633, 635, 636, 637, 639, 641, 642, 645, 646, 647, 648, 649, 651 or 653
for a comparison shot. Packs missing the extra scenery fall back to 632.
The [panorama reader](../app/src/games/tobal2/backdrop.rs) places the sky
tiles separately from the arena mesh and scrolls them with the camera.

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
The grounded hit response uses the attack script and facing to choose a
motion from the shared reaction table. A hit during startup normally deals
one and a half times the listed damage, rounded down. A hit can branch to
a different follow-up from a blocked attack. Earlier packs without
`parts/reactions.bin` use a generic recoil until you convert the disc again.

A knockout, ring out or timeout ends a competitive round. Monster attacks also use the animated mesh and travelling spells.

The [rig](../crates/kumite_game/src/tobal2/rig.rs) estimates bend planes and
secondary joints. The render path uses a depth buffer. Polygon ordering,
lighting, shadows, camera tracking and effect timing can still differ from
the PS1 game. Collision volumes, hit reactions, guard, CPU decisions,
damage trails, ring-out timing and synthesized impact sounds are provisional.
Original sound events, authored throws and complete move scripts are still missing. Quest encounters use the room meshes with provisional camera and collision bounds.
Options still lacks the original memory card, movie, screen and control menus.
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
original routine with no interrupting state changes. Controlled walks, neutral attacks and directional attacks have separate
tests. Cancels, aerial reactions, contact timing and full fights still differ.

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
