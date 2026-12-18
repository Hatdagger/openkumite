# Soulcalibur II

The native prototype uses a US PlayStation 2 disc (SLUS-20643). In **Game data → Main game**, choose **Soulcalibur II (prototype)**, select your ISO or 7z archive and choose **Play** when conversion finishes. The converted files use about 1.12 GB. An archive needs extra space while it is unpacked.

The [standalone converter](https://github.com/openkumite/ok_soulcalibur2_converter) also creates an offline gallery. Open its `index.html` to inspect the export. The game only needs the `pack` directory. Keep disc images, extracted data and galleries private.

## Playing

Press Start, choose a mode and select a fighter. On the roster, use the first attack button (Square, or F for player one) to cycle full-detail costumes. Press Start to confirm. Player two defaults to the second costume when available. In Versus, both players can select at once. In Practice and Watch, select both fighters in turn. Choose an arena with the directional controls and press Start to play.

The global **Unlock All Characters** switch starts enabled and shows 24 slots. With it off, the picker follows the 15 starting positions checked on the US disc. Both cursors and team drafting skip unavailable slots. The nine extra positions are OpenKumite assignments. Weapon Master clears can unlock additional slots when the switch is off.

| Mode | Available now |
| --- | --- |
| Arcade | Six preliminary opponents, a rival battle and Inferno |
| Versus | Two local players or two peers using rollback |
| Practice | A command list, input history, frame data, combo counters and five dummy settings |
| Weapon Master | Play missions, earn gold, buy weapons and unlock fighters |
| Watch | Two CPU players |
| Time Attack | Eight CPU matches with a cumulative clock and a best time per fighter |
| Survival | One round per opponent with partial healing and a running win count |
| Team Battle | Two or three fighters against eight CPU teams |
| VS Team Battle | Two local players each draft two to eight fighters |

For either team mode, choose the lineup size with the directional controls and confirm with Start. Choose fighters in fighting order. Each fighter can appear once per side. Back undoes your last pick. The first fighter on each team starts the match. The winner keeps the remaining life for the next opponent. A new CPU team restores the whole lineup. Only two fighters are active at a time.

The 20 standard Arcade routes reserve fight seven for a [designated opponent](https://gamefaqs.gamespot.com/ps2/471044-soulcalibur-ii/faqs/23625) in [Ostrheinsburg Chapel](https://soulcalibur.fandom.com/wiki/Ostrheinsburg_Chapel). The other four selectable fighters use a rotating seventh opponent. The preliminary order, arena rotation, boss behavior, eight-team route and Survival recovery of one quarter of maximum life are provisional. See the [US manual](https://www.videogamemanual.com/PS2/Soul%20Calibur%20II%20%28USA%29.pdf#page=6) for the original modes.

Time Attack counts live simulation frames at 60 Hz. Loading, round results and menu time are excluded. The character picker shows the selected fighter’s fastest completed run. The mode menu shows the longest Survival streak. Records use `openkumite_save_sc2.json`. Headless captures leave them alone.

Movement follows OpenKumite’s controller bindings. The first three buttons are horizontal attack (A), vertical attack (B) and kick (K). The fourth is guard (G). Directions are relative to the opponent. Start pauses or resumes outside Time Attack and Survival. If the game pauses on losing focus, press Start to resume in any mode. At a match result, press Start to continue. Back returns to character selection.

| Input | Behavior |
| --- | --- |
| Direction + A, B or K | Directional strike |
| Tap the same direction twice, then attack | Running attack, including directional A+B, A+K or B+K where supported |
| Hold down + G, release G and attack while down | Crouching attack |
| Release down + G and attack as the fighter rises | Rising attack |
| A+B, A+K or B+K | A simultaneous attack or stance. Direction matters. |
| Down, down-forward, forward + attack | Quarter circle forward. Reverse left and right for the opposite direction. |
| Hold forward + B with Raphael | Enter Preparation. Press A, forward + A, B or K for different follow-ups. Tap up or down after entry to sidestep. |
| Hold back + B with Mitsurugi | Charge the vertical attack. A tap or early release deals 42 damage against Taki in Practice. Holding through the release window deals 55. |
| G during startup | Cancel into the recovery animation when the move allows it |
| Forward + G or back + G | Attempt a high/mid repel or mid/low parry |
| Up, up-forward or up-back + G, then A, B or K | Jump straight, forward or backward. Try attacking early and again on a later jump after eight ticks. |
| A+G or B+G | Grab an opponent in reach. Their facing determines a front, side or rear throw. Tap the matching A or B to escape a front or side grab. |
| Forward, forward + B+G with Taki | Attempt her running command throw. |
| Down, down-forward, forward + A+G or B+G with Kilik | Start a crouch dash into a command throw. Talim also has a throw on the B+G sequence. |
| Forward or back when down | Roll in that direction and stand. G or up starts a normal recovery. |

For Mitsurugi, try A twice, B twice or K followed by B. Release the button between taps. Forward + A+B followed by A and back + A+B followed by A lead to different attacks. Try down + B+K followed by A, then delay A to change the follow-up. Neutral A+B has a second active window. G can cancel a basic slash during startup.

The US action programs supply the button combinations, ranges of frames, destination moves and starting frames of recognized transitions. The reader also handles some holds, releases, changes of direction, distance checks and stance loops. Of the registered transitions, 119 require a button or chord to stay held for a minimum time. Releasing one button resets its counter. Player inputs and CPU programs use the same checks. It skips unsupported script operations. The US pack test finds 2,417 input bindings, 5,434 transitions and 4,039 action records across 22 independent styles. Several records can describe different phases or variants of one move.

To audit remaining gaps, set `OK_SC2` to the converted US pack and run `cargo test --release -p kumite_game --lib us_move_coverage -- --ignored --nocapture`. It lists local action rows with damage outside the loaded strike graph for each style. Of 1,090 such rows, 476 reuse a known motion. Rows may include alternate hit properties, scripted events and unused variants. Several records can belong to one move.

Try these strings in Practice. Directions are relative to the fighter. A comma separates presses, a plus sign means press together, and brackets mean hold. Damage is from the US Practice tests against Taki at the recorded starting distances. A sequence landing against a stationary opponent does not establish that it is inescapable.

| Fighter | Input | Result |
| --- | --- | --- |
| Talim | Down-forward+B, forward+B | Release B early for an airborne follow-up and 49 total damage. Watch the defender rebound before settling on the floor. |
| Talim | Down-forward+B, forward+[B] | Hold the second B through the charge to catch the landing for 68. |
| Xianghua | Down-back+K, slide to A, A | The automatic third hit brings the total to 60. Add B for 88, K for 85 or up+B or down+B for 89 from opposite sides. |
| Nightmare | B+K, then A, B or K | Neutral stance deals 27, 42 or 18. Up, down and back with B+K enter other stances. |
| Mitsurugi | Down-back+B | Tapping and holding use the same motion with different timing. Holding delays the hit to tick 41. |

The loader reads contiguous speed changes from motion entry through the return to normal speed. It maps hit windows, hand poses, root movement, branches and recovery onto the same fixed simulation clock. Releasing a charge carries the motion frame into the next variant. Conditional speed changes remain unverified.

### Hit reactions and throws

The simulation reads the 676-row reaction table from the shared motion bank. Each hit selects a normal or counter-hit row, then the defender’s posture and facing select the reaction. Hits, launches, air hits and blocks have separate movement data. The defender can land, stay down for a short time or roll up. Wall contact limits travel. Going over an open edge can end a round. Practice keeps both fighters in the arena.

In Practice, try Mitsurugi against Taki at Eurydice Shrine. Down-forward + B launches her, down + K knocks her down, and neutral A+B can hit again while she is airborne. On the US PS2 Practice screen, A+B deals 23 and then 29 damage. The second hit deals 70% because Taki is airborne. A buffered attack can interrupt the tail of a successful launcher. The down-forward + B follow-ups A, B and K produce totals of 42, 45 and 43. The US Practice capture put Taki’s hips at a peak of 2.17 m for down-forward + B and 3.145 m for A+B. The test also checks horizontal travel to first landing. The launch calculation also uses hip heights throughout the fall. Other matchups still need independent comparisons. Mitsurugi’s down + A exposed a near miss when the sword was treated as a line. Weapon segments now have an estimated 30 mm contact radius.

The US pack tests play 176 combinations of attacker and victim clips through their final frames. These include both front throws, both sides and the rear for each of the 22 styles, plus recognized command throws, stance reaches and throws that follow a successful strike. A separate test checks 202 standard throw attempts from both starting sides, including repeated entries in the command list. The engine reads the throw destinations for each hand and angle from the style’s scripts. Necrid’s front A+G and B+G use actions 172 and 176, as observed in US Practice. Side and rear catches orient the paired motions along the contact line.

Taki can grab from Possession. Voldo can use K+G or grab during Caliostro Rush. Release both buttons within the first eight frames of the reach for the short version. Kilik’s 236A+G and 236B+G can also enter their throw chains when the button press comes just after the dash starts.

Astaroth’s 2A+G, 2B+G, 3A+G and 3B+G and Berserker’s 3A+G and 3B+G catch a crouching target. They miss a standing opponent. The CPU considers the target’s posture when choosing between standing and low grabs.

Mitsurugi’s B+K and A+K can both enter a paired sequence after a close hit. In Practice against Taki, A+K deals 58 damage. Holding forward at impact selects a different throw for 63 total. A block, miss or trade prevents the catch. The two bodies share an origin and slide together against walls. The camera tracks the upper and lower bounds of both poses during the throw. The seven-tick escape window, unbreakable rear catches, recovery timing and camera path are native approximations. The paired scripts include conditional transitions for Sophitia, Kilik and Talim. The [command guide](https://gamefaqs.gamespot.com/ps2/471044-soulcalibur-ii/faqs/18787) helps identify input sequences. Other conditional grabs still need decoding.

### CPU opponents

The CPU reads each style’s command directory, timed controller inputs and preference tables from OLK group 1. It chooses among recognized sequences using the recorded range and startup, mirrors left and right for the other side and plays each input through the same simulation as a player. Hit stop pauses the sequence. Being interrupted cancels it. The two controllers have independent random streams.

On Mode Select, use up and down to choose a mode. For modes with CPU players, left and right choose Auto or a fixed level from 1 to 10. Auto starts with preference row 4 and advances one row per cleared encounter up to row 9. On desktop, use `--cpu-level 1` through `--cpu-level 10` to set the level at launch.

CPU players can enter chained throws using the same directional sequences and button windows as a human, follow up launches, punish missed attacks, try to escape a grab and choose recovery rolls with room to land. Stance programs need a matching button, heading, startup and damage before the CPU can use them. The preference rows come from the export. Their mapping to difficulty levels and the decisions about timing, defense and spacing are estimates. Some conditional sequences and stance changes remain unsupported. Existing full exports already contain the tables.

## Scope

The game reads 24 fighter entries, their costumes, original compressed motion records, attack timing and damage tables, floor and wall triangles, terrain meshes and ADX music. The arena picker includes 41 stage records, including alternate versions of the same locations. The two narrow bridge variants start along the deck. Record 398 uses the collision and distant corridors from its matching bridge in 370. Record 316 only supplies a platform, so the renderer uses the surrounding hall from 302 while retaining the platform and its effects. These reconstructions still need comparison with the PS2 in the corresponding modes. Four fighters lack an image in the main portrait bank. Their menu portraits are rendered from the corresponding disc models.

This is an early implementation. It has no verified PS2 gameplay parity. The command bindings cover a subset of moves. Complex stance transitions, charge variations, multi-hit scripts, launchers and juggling are incomplete. CPU decisions, attack reach, wall and ring-out behavior, camera, hit effects, music selection and menus are provisional. Some weapon attachments, clothing, transparency, backgrounds and dynamic stage objects render incorrectly. Charade and Inferno rotate through borrowed disciplines with a provisional sequence. Weapon Master is a partial reconstruction. Remaining work includes complete mission conditions, named opponent and equipment choices, shop rules, console menu timing, special weapon properties and broader combat measurements.

## Practice and replay

### Practice command list

Press Start during Practice to open the list. Use Left and Right to change category. Up and Down select an entry or turn pages in Frames.

| Button | Action |
| --- | --- |
| A (horizontal attack) | Reset the position, input history and combo count |
| B (vertical attack) | Cycle through P2 control, standing guard, crouching guard, CPU and guard after a hit |
| K (kick) | Reset, play the selected inputs on P1 and resume the fight |
| Start | Resume without resetting |

The eight categories come from your US export. A, B, K, Throws and Misc. group the commands. Signature, Quick and Power repeat selected entries. The number pad describes directions facing right, with 6 forward and 2 down. A plus joins simultaneous buttons. A trailing dash means hold. Frames lists the engine's direct bindings with active frames, duration and damage. The three bonus styles without named lists open Frames directly.

Try Taki's Misc. category. The Possession entries start by playing down, down-back, back before the attack. For Talim try A+B, then down-forward+A+B. Change the dummy to guard after a hit to check where a string can be blocked.

The Throws tab includes three attacks against a downed opponent. With Astaroth, press down + A for Dark Immolator. Press down + A+B or down + B+K for Burial. With Voldo, hold down-back + B through impact for Grave Robber. Practice puts the dummy on the floor for these entries and delays automatic recovery. P2 can still roll away or get up. During a match the target must still be down when the attack connects.

Playback uses the command’s recorded setup to position the dummy for close, side and rear attacks. With the default P2 setting, the dummy crouches during the two low throw demonstrations. A live P2 input or another dummy setting overrides this behavior. A moving or guarding opponent can turn before the catch. Some moves still require a manual setup, including knockdowns and incoming hits.

The US pack test plays 2,530 named entries from 19 styles on both sides, including repeated category entries. Each entry must begin an action, including a stance or throw attempt. The tests compare the opening actions of 29 entries and six wake-up attacks with PS2 observations. They also compare the full action sequences of 21 Maxi entries against US Practice, including 18 from the Misc. tab. The three downed-target entries also follow the observed strike and paired action sequences. Other lying poses, side angles and damage totals still need comparison. Timing and follow-ups for other inputs also need individual verification.

### Maxi’s loop stances

In Practice, open **A → 20** for the Serpent’s Pleasure cancel. Tap A+B without moving to keep the second attack. Tap a direction with A+B or during the first swing to cancel into Right Cross. All eight directions worked in the US recordings. From Right Cross try A for Tiger Pounce, B for Mark of the Beast or K for Water Slice. The neutral A,A string also enters Right Cross.

Use **Misc. → 1** for Dragon Bite, **5** for Dragon Pounce, **19** for Water Slice and **28** for Canyon Carve. The engine reads the stance attack destinations and input windows from the local pack. It keeps the pending input with the fighter, including during rollback. A sufficiently early button can replace the selected attack. A late button can start the next move in the string.

The comparison checks action order on both sides. The ten-tick buffer, the two-tick adjustment to the early B branch of Nunchaku Slap, hit stops and damage still need frame-by-frame comparisons. Other stance exits and held variations remain provisional.

### Attacks from the ground

Press the buttons while lying down, before the automatic rise. Practice begins these demonstrations on the floor. For the backward roll you can press back together with the chord or one frame earlier.

| Fighter | Command | Move |
| --- | --- | --- |
| Heihachi | B+K | Spring Kick |
| Heihachi | A+B | Rising Cross-Chop |
| Heihachi | Back+A+B | Backward Roll into Rising Cross-Chop |
| Kilik | A+B | Heaven Monument |
| Kilik | A+K | Rising Flare |
| Xianghua | A+B | Guei |

The starting pose matters. For example, hold down-back+A+B with Xianghua to cancel Reverse Shui Shian into a lying position. Release the buttons, then tap A+B to use Guei. Moves against a downed opponent use separate conditions.

A decisive local knockout or ring-out in Arcade, Versus, Watch or Weapon Master replays the last 84 ticks at half speed. Start skips the replay. Team and timed modes keep their normal pace. The live score, timer and controller state remain frozen while the replay camera moves. The US announcer bank supplies round numbers, fight starts, knockouts, ring-outs, time limits and mission results. Playback timing is reconstructed.

## Weapon Master

Choose a fighter, browse unlocked missions with the directional controls and press Start to fight. The first lesson asks for A, B, K, G, A+G and B+G in sequence. Use the first attack on the map to open the shop. Choose a weapon and press Start to buy or equip it. Each chapter has its own stock. You can equip an owned weapon anywhere. The US shop records list 393 weapon offers in 16 chapters. The mission tables also award 13 weapons, including one for Xianghua that no shop sells. Existing saves receive prizes for missions already cleared. Back returns to the map. Progress, gold and equipment are saved in `openkumite_weapon_master.json`, separate from Arcade records.

The converter supplies the chapter text, 58 locations, 116 objective descriptions and 228 weapon entries. Weapon models and contact rigs change with equipment. Mission rules include ring-outs, wall and airborne combos, timed hit goals, Guard Impact, poison, wind and bombs. The US pack supplies the battle lists, timers, base rewards and room layouts for normal and Extra missions. Enter a dungeon with Start. Use the directional controls to move through cleared rooms or highlight a neighboring room. Press Start to fight. The boss is marked B. Health carries to the next room and the room rewards are banked on clearing the boss. Back abandons the run.

The PCSX2 Practice measurements and the mission table checks are separate. The [strategy guide](https://www.piggyback.com/en/wp-content/uploads/sites/7/2020/04/SCII_E_SamplePages.pdf#page=5) lists 400 EXP for the first locations. The port uses the US mission table value of 380. Some named enemy assignments, random pools, stage variants, dungeon modifiers, healing, rank thresholds and tutorial steps are provisional. Shops currently cover weapons only. The [US manual](https://www.videogamemanual.com/PS2/Soul%20Calibur%20II%20%28USA%29.pdf#page=9), [campaign guide](https://gamefaqs.gamespot.com/ps2/471044-soulcalibur-ii/faqs/29273) and [unlock guide](https://gamefaqs.gamespot.com/ps2/471044-soulcalibur-ii/cheats) describe the console progression.

## Versus with rollback

Both players must use the same build, pack, fighters, costumes and arena. On desktop, run the host command on one machine and the guest command on the other. Each player uses the first local controller. Use a private room code.

```sh
target/release/openkumite --sc2 "$OK_SC2" --vs --p1 MITSURUGI --p2 TAKI --arena 20 --online CODE --host-room
target/release/openkumite --sc2 "$OK_SC2" --vs --p1 MITSURUGI --p2 TAKI --arena 20 --online CODE
```

For direct UDP, replace the room flags with `--net-local 26841 --net-peer 127.0.0.1:26842 --net-player 0`. Reverse the ports and use player 1 on the other process. Replace loopback with peer addresses for LAN play.

On native builds add `--save-replay bout.okr` to local or network Versus. Use a new path. Replay with the same lineup and `--play-replay bout.okr`, omitting networking flags. The file contains a pack and lineup fingerprint followed by confirmed controller inputs. Recording is bounded to 7,200 ticks. A direct TCP spectator can join with `--spectate 127.0.0.1:26843` if one player supplied `--spectator-bind 127.0.0.1:26843`. Use loopback or a trusted LAN. The spectator feed is unencrypted and has no access control. A late viewer starts at the first input.

[Cross-fight](crossover.md#soulcalibur-ii) supports mixed games and up to four local players. Its network mode is two-player.

## Checking PS2 measurements

```sh
OK_SC2=/path/to/pack cargo run --release -p kumite_game --example sc2_compare
```

The default run checks [95 command and combo cases](../crates/kumite_game/examples/sc2_us.json) and 45 [starting roster cases](../crates/kumite_game/examples/sc2_starters.json) from US Practice at the shrine. The roster checks use A, B and K from each starting fighter against Taki. The optional `fighters` pair on an individual case overrides the suite pair. The PS2 HUD supplies damage, and the observed motion rows identify contacts and reactions. The input durations are replay values. Capture jitter prevents a frame-exact timing claim. Air tumbles can also vary between PS2 runs. The tool checks the ordered contacts, reaction rows, damage and selected launch peaks and landing distances. It prints observed contact ticks. Only fields supplied in a case are scored. Send an additional JSON file after `--` to test a different matchup. Each input segment contains duration, player one direction and buttons, then player two direction and buttons. Directions use the physical keypad, with 5 neutral. A, B, K and G use bits 1, 2, 4 and 8. Optional `ticks` are counted from one. Each optional `joints` entry supplies `frame`, zero-based `seat` and `index`, a world-space `xyz` triple and `tolerance` in metres. The program exits unsuccessfully on any mismatch.

### How eight-way movement works

A short input and a held direction can start with the same pose and produce different travel. For example, from player one's starting side, tap Up and release. Mitsurugi finishes a sidestep even with the stick at neutral. Hold Up instead and he starts circling. Attacking or guarding can interrupt the movement. When crossing the arena, forward and back follow the camera. Passing under an airborne opponent can still switch sides.

The [movement code](../crates/kumite_game/src/soulcalibur2/movement.rs) uses the local action bank of the current fighting style. These are the observed US Practice paths. The six lateral directions in the last row include the diagonals.

| Input | Opening | Short release | First run stride | Sustained stride |
| --- | --- | --- | --- | --- |
| Forward | 48 | 50 | 61 | 62, 63 alternating |
| Back | 49 | 51 | 67 | 86 |
| Lateral | 68–73 | 52–57 | 74–79 | 88–98, even rows |

The US executable (`SLUS_206.43`) reads the movement and attack rows separately at `0x16f130` and `0x16f154`. The lookup around `0x171424` masks the local row to 12 bits and indexes 96-byte records. A row number and a motion clip number have different meanings. For example, rows 62 and 63 select different windows of the same clip. The action record supplies the window, playback percentage and duration. The script supplies additional speed and steering choices. The script selects a different rate within 1,400 mm for the standard sidestep and 2,500 mm for sustained backward movement. Some changes of direction carry the current stride phase into the new clip. Mitsurugi's initial lateral target is 160% at long range and 123.5% close up. Taki's corresponding targets are 151.5% and 116.25%.

The reference comes from 64 local trials on the US PS2 version in PCSX2. For each trial, compare the latched direction, action row, local tick, motion phase and positions of both players. Measure travel from the first directional input. Measure separation between the two player centres. Counting displayed frames alone misses action transitions during a held input.

The table gives displacement in metres eight ticks into the first run stride, with Mitsurugi facing Taki at Eurydice Shrine. Starting separation was about 1.77 m. A lateral hold spends five ticks in the opening row. Forward and back spend twelve. Values are rounded to the nearest millimetre.

| Input | PS2 | Native |
| --- | ---: | ---: |
| Forward | 1.019 | 1.008 |
| Back | 0.448 | 0.448 |
| Up | 0.702 | 0.701 |
| Down | 0.700 | 0.699 |
| Up + forward | 0.761 | 0.761 |
| Down + forward | 0.759 | 0.759 |
| Up + back | 0.520 | 0.515 |
| Down + back | 0.514 | 0.513 |

The following tests check movement independently of the attack and combo comparisons. They require a local US export.

```sh
OK_SC2=/path/to/pack cargo test --release -p kumite_game --lib soulcalibur2::movement::tests -- --include-ignored
```

The opening measurements do not establish full parity. Steering, the hand-off between clips and how a running fighter pushes the defender remain approximations. For example, eight ticks into row 62 the PS2 fighters were about 0.80 m apart and the native pair was 0.65 m apart. Short sidesteps can also end closer to the starting point. The tests cover sampled directions and attack interruptions. They do not exhaust every style, wall contact or cancel window.

## Movies and Arcade endings

On the title screen, press Left or Right to choose the console or Arcade opening. Press Guard (Circle, or B on the default player one keyboard) to watch it. Start still opens mode select from the title.

Clearing Arcade plays the shared finale. For 20 fighters, the game then shows the two original illustrations and English text from the US pack. Inferno, Lizardman, Assassin and Berserker have no individual page set on this disc. They return to selection after the shared film.

During playback, Start skips the current item. Back leaves the entire sequence. Use Left and Right to turn pages or wait for automatic advance. The engine decodes the movies and their stereo ADX soundtracks locally. An existing complete pack works without another conversion. The ending page timing, fades and background track are provisional.

## Entrances and victories

A new match opens with an arena view and each fighter’s entrance. Press Start to skip to the fight. Practice opens immediately. Replacement team members and the next Survival challenger skip the sequence. The timer and CPUs stay stopped during these scenes. After a deciding round, Start during the victory motion goes to the last pose. Press Start at the result to continue.

The action programs in the existing US pack supply 60 entrance choices and 114 victory choices across 22 disciplines. Mitsurugi’s first entrance was checked against action 0x1002 in the US game. Mimics use the active discipline. The engine reads timed voice events from the presentation action’s VTB group and plays available English clips from the matching sound banks. The mimics do not borrow another fighter’s speech. The game shows an English subtitle when the recording labels match a complete entry in the fighter’s text table. Fighter selection calls, attacks and damage reactions use the original samples. Combat cue selection, the camera path and take selection are reconstructions. Some motions have no mapped dialogue. Full subtitle coverage, lip sync and special rival scenes remain open.

The camera follows the torso during upright entrances and pulls back for inverted poses. Mitsurugi, Taki and Xianghua have individual camera paths for selected takes. The angles and timing are estimates from reference frames. The root motion follows the walkable floor and solid walls. Foot placement, hair motion, floor lighting and shadow height follow the presentation pose without moving the fighter in the simulation.

Mitsurugi’s first sword draw uses the wrist targets in motion channels 23 and 24. The shared two-bone solver adjusts his arms while preserving wrist rotation and weapon attachment. The shoulder-relative wrist positions match the US PS2 pose at ticks 45, 84 and 123. These keys also appear on motions where the game leaves the arms alone. The correction applies only to the verified entrance.

Costume joints use their named shoulder and hip interpolation weights and half-angle elbow and knee hinges. Shoulder plates bend in rows using the swing limits stored in the model. Their contact with the upper arm and response to gravity are approximations. Axial twist along the arm and thigh is estimated from the parent’s rotation. These mesh adjustments leave gameplay and collision unchanged.

## Lighting and surfaces

The stage preview and fight use the shared renderer’s PS2 color mode where supported, with filtered mipmaps for tiled surfaces. The decoder now preserves both the upload rectangle and displayed dimensions of rectangular 4-bit textures. Existing packs work without another extraction.

The renderer shades each visible pixel using the animated normals, the arena lights and the camera direction. A fighter crossing a painted pool of light picks up the local brightness from five samples of the floor mesh. Missing light records use a neutral fallback. Gloss maps retain their colors at a distance even on matte areas.

The US castle uses different flags for its active lights. Where an arena supplies a valid haze range, the renderer takes the horizon color and distances from its lighting header. The castle metalwork, blue temple tiles, gold pillars and horse reliefs use their secondary channel for gloss. The renderer blends mist and water over the solid scenery and adds light from moving torch flames. The flames use the local 32-frame sheets. With enhanced graphics the changing warm fill reaches both the moving fighter and nearby floor surfaces, including the hall around the alternate platform. Their playback speed, glow intensity and the mapping of atmospheric layers are estimates. Some stage controllers still have no native equivalent.

The skeletal reader applies the original rest orientation to facial joints before posing the head. This keeps the eyelids, cheeks and jaw aligned with the eyes and mouth. The renderer estimates jaw opening from the selected voice recording and adds blinks and pain expressions on compatible face rigs. These are procedural approximations.

Costume rendering uses the original texture binding to distinguish gloss from coverage. This keeps low-gloss clothing and armor solid while preserving gaps between hair strands and around decals. When multiple images share the same graphics memory addresses, the page and local image number distinguish them. Extended material commands set the highlight strength and width. Skin uses softer highlights and a warmer transition into shadow. The engine estimates which materials are skin from their light coefficients because the commands do not name them.

The renderer bends the original head-attached hair chains after posing the fighter. Tied hair follows gravity and head movement, while short fringes keep more of the authored style. The effect uses the round clock, so pause and hit stop leave the hair in place. Head, torso and shoulder collisions are approximate. Only costumes with identified swing joints have this motion.

The US outfits include chains for belts, coat tails, sashes, sleeves and loose panels. The renderer reads the lengths and angular stops on 409 joints across 28 outfits. Their ends follow the wearer's movement, gravity and nearby legs. Pausing freezes the joints. A seek skips the accumulated motion and starts from the new pose. The spring response and leg clearance are estimates. Clothing does not change an attack or hurt volume.

The short pleated skirts on Sophitia and Cassandra start flat in the model data. Their panels now hang from the waist and lift over a moving thigh. The drape is an approximation and can still clip in extreme poses.

Each frame the GPU projects the posed bodies and weapons along the main light. It keeps the highest and lowest surfaces along each ray. This allows shadows to land on the actual steps and platforms, darkens contact at the feet and lets a weapon cast a shadow on its owner or the opponent. Transparent areas of cutouts let light through. This pass is opt-in for games that animate their meshes in world space.

Eurydice Shrine also uses a softened planar reflection on the two marble tile materials. This is a visual enhancement. The reflection plane, shading, distant haze and lamp selection are estimates. Other arenas keep their baked surfaces and use the same new light and shadow pass.

Use `--look original` to turn off the extra shrine reflection and automatic anti-aliasing. `--aa off|2x|4x` overrides the sample count where supported. The automatic setting requests 4× on desktop hardware up to 1080p and otherwise follows the engine’s GPU recommendation. `--shadows soft` requests the larger shadow map.

## Foot placement and combat effects

Wall contact sweeps a disc along the fighter’s path and checks the rounded ends of solid segments. The earliest contact determines the slide, including a second wall at a corner. When one fighter is pinned, the other takes the remaining separation. Open edges still allow ring-outs in combat.

The simulation measures the body's resting height with the selected discipline, including borrowed styles. At close range it separates grounded shoes along the line between the fighters. The renderer evaluates the actual costume's skinned shoe vertices and uses the shared two-bone solver to place each supporting leg on the visible surface. The collision floor remains authoritative at ledges. A lifted foot can still leave the surface during a kick or jump.

Combat reads 17 defensive spheres from each body and the attack shapes from the equipped style. The full 32-bit attack mask can select several limbs, weapon edges, tips and secondary attachments at once. The simulation sweeps each active shape against the moving opponent’s spheres. Strikes follow the heading they start with. The skeleton already contains the turn, so rotating it by the motion heading again points some kicks backwards. Planted shoes separate according to their overlap in three dimensions. Throws check the grabbing hand and arm shapes. The renderer takes trails and hit effects from the same poses. The sweep, guard response, optional attachments and timing still need comparison against the original. A valid shape on a move does not establish that its reach matches the PS2.

A brief tap during hit stop is buffered with the direction at the time of the press. For Voldo, try A,A, A,B or A,K. Kilik’s A+K and forward+B+K and Xianghua’s B+K have separate contact windows in one motion. For Mitsurugi, tap K then B quickly. Hold Down through the kick for a different second hit. At the measured shrine distance the neutral string does 64 damage and the low variation does 41.

Mitsurugi’s down-forward+B launcher followed by B,B gives 33, 12 and 11 damage in US Practice. The comparison checks the second lift against the measured 2.97 m peak. Count airborne hits separately from grounded hits in a string. The engine uses 70%, 60%, 50% and 45% for successive air hits. Later hits keep the last rate pending additional measurements.

For Kilik against Taki, try an up-run B (Raven Slaughter) into A+B (Phoenix Roar) from about two metres. Two US Practice recordings showed the launcher and five staff hits for 79 total damage. The last hit displayed 7 at 47%. The native model applies the 5% flank bonus to follow-ups from the observed front launch, carries fractional damage between those hits and rounds the individual HUD value separately. In Practice, touching an open edge during a juggle no longer refills the defender’s health. The test also resumes the sequence from a snapshot after the fourth hit.

The lift and horizontal speed of repeated hits are estimates from these recordings. The engine still shares a tumble animation across several PS2 reactions. Input timing, the exact contact frames, other launch directions and longer air strings need more comparisons.

Kilik’s rising B against Taki illustrates why landing time matters. At about 1.28 m in US Practice, the launch deals 32 damage. Taki’s hips rise to 2.17 m, fall to 0.52 m at frame 44 of the reaction and reach 0.23 m at frame 46. A buffered A+B (Phoenix Roar) starts during the fall. Its first three swings miss in this setup. A later swing can catch her as she gets up. The first active frame of an attack against an airborne target checks the current pose. Later frames also check the path between poses. The first frame of a prone landing requires a move that can hit a grounded opponent.

In US Practice against Taki at 1.27 m, Kilik’s forward+A+K lands six hits for 67 damage. Seung Mina shares the staff stagger. The duration of the initial recoil is estimated. Kilik’s down+A+B turns the body and weapon by 20 degrees during its first swing and lands four hits for 60 damage. The measured turn is local to that action. It leaves the direction of travel unchanged. On a hit or miss branch, collision testing now includes the end of the current swing before switching animations. Kilik’s forward+A+B lands all five hits at 1.27 and 2.97 m and only the final blow at 3.98 m. Around 3.12 m the native engine still takes a different second attack branch in some trials. The exact distance threshold needs further comparison.

Practice shows the attack level for recognized target masks and the dealt damage. Mitsurugi's opening horizontal, vertical and kick were checked against Taki in the US disc's Practice mode. They show High 13, Mid 17 and High 14 respectively. Grounded Practice attacks deal full damage. Other scaling rules, hit timing for the rest of the roster and the effect choreography still need verification.

A landed strike lights both nearby fighters. Blocks and deflections use a smaller flash. The 2.8 m strike radius and 1.28 m clash radius approximate the light falling on the costumes. The light does not change collision reach.

The life bars, round markers, name sheet, timer frame and particle textures are loaded from the local pack. The positioning, timer numerals, light response and emitter timing are reconstructions. The game now checks for the two existing interface records used by these effects when validating a pack.

## Local checks

A desktop build accepts an existing pack directly.

```sh
cargo run --release -p openkumite --bin openkumite -- --sc2 "$OK_SC2"
target/release/openkumite --sc2 "$OK_SC2" --watch --p1 MITSURUGI --p2 TAKI --arena 48 --frames 267 --shot fight.png
target/release/openkumite --sc2 "$OK_SC2" --practice --p1 MITSURUGI --p2 TAKI --p1-costume 1 --p2-costume 2 --arena 20 --frames 1 --shot practice.png
target/release/openkumite --sc2 "$OK_SC2" --practice --p1 MITSURUGI --p2 TAKI --arena 20 --attack 2 --distance 1.55 --frames 11 --shot high-kick.png
target/release/openkumite --sc2 "$OK_SC2" --p1 TAKI --p2 RAPHAEL --arena 90 --intro --take 2 --frames 290 --shot temple.png
target/release/openkumite --sc2 "$OK_SC2" --watch --p1 RAPHAEL --p2 TAKI --arena 328 --frames 165 --shot torches.png
```

Use `--fight` to bypass the menus in an interactive session. Use `--title`, `--modes`, `--select` or `--stages` with `--shot` to inspect a menu. The `--arena` argument takes an OLK record number. Costume numbers start at one.

For a timed run use `--time-attack` or `--survival`. Team modes accept `--team-battle` or `--vs-team` with `--team-size N`. Launching a team match directly fills the remaining slots in roster order. For example, to draft both teams by hand, run `target/release/openkumite --sc2 "$OK_SC2" --vs-team --team-size 4 --select`. Add `--cpu-demo` to a timed or team fight capture to drive both sides with CPU inputs.

The second capture reproduces the setup used for comparison with the US disc running in PCSX2 using software rendering. Check the altar direction, starting distance, framing, costumes, shadow contact and Practice counters. The PS2 reference is a quality target. Differences remain in lighting, weapon placement, materials, stage detail and the interface.

For local playback or a frame capture, add `--movie 0` for the console opening, `--movie 1` for the Arcade opening or `--movie 2` for the Arcade finale. Use `--ending --p1 MITSURUGI` to inspect an individual epilogue. For example, `target/release/openkumite --sc2 "$OK_SC2" --ending --p1 HEIHACHI --frames 920 --shot ending.png` captures the second illustration. Frame numbers are 60 Hz simulation ticks.

Headless fight captures skip the opening unless you pass `--intro`. Try `--arena 34 --p1 MITSURUGI --p2 XIANGHUA --intro --frames 195` to inspect the first entrance. Use `--victory 1` or `--victory 2` with `--frames` for a pose. The optional `--take N` selects a clip starting at zero. The interactive desktop launcher also accepts `--no-intro`.

To inspect a contact in a desktop capture, use `--practice --distance 1.43 --attack 2 --frames 13` with the fighters and arena above. The distance is in metres. Try `--attack 0` for the horizontal slash or `--attack 1` for the vertical slash. Add `--guard` for a blocking opponent. For a front throw, use `--practice --distance 1.0 --throw a --frames 50` or `--throw b`. The close-range options apply to headless Practice.

For the private tests set `OK_SC2` to an exported pack and `OK_SC2_DISC` to the source ISO. The installation test uses a temporary folder. It also checks that removing an action bank marks that copy incomplete. The private face test checks that different bones reconstruct the same mesh point along shared facial seams. The private command tests replay every loaded binding from both sides across 22 independent fighting styles. They also check both front throws per style. They also replay one tap for each of 686 distinct damaging standing entries. The opening or its automatic follow-up has to connect at one of the sampled distances against a stationary or moving opponent. This checks that a hit is possible. The exact range and timing still need comparison with the PS2. They check every loaded damaging action for a finite active shape, test close contacts and long-distance misses for the three basic attacks per style, and replay sampled Mitsurugi commands from both sides. CPU checks cover the preference tables, the original timing of AA and deterministic play when the controller polling order is reversed. Mitsurugi’s directional and follow-up selections were sampled in the original US game in Practice. Four turns also have a wrist or ankle position check against the game’s joint matrices. The US Arcade CPU also supplied reference action sequences for Xianghua’s tapped A+B and forward + B+K. The tests play her timed input programs and distinguish a held second hit from a release. Mitsurugi’s A+G and B+G throws deal 30 + 30 and 18 + 18 + 24 respectively. The private fighter tests sample actual costume soles over idle, guard, walking and attack clips on a 25 mm raised floor. They also check guard contacts, a simultaneous knockout and the Practice readout.

```sh
cargo test --release -p kumite_game --lib soulcalibur2 -- --ignored --nocapture
OPENKUMITE_SAVE_DIR="$(mktemp -d)" cargo test --release -p openkumite --lib soulcalibur2 -- --ignored --nocapture
```

Use a fresh save directory for the record test. The private mode tests exercise two independent controllers, the lead fighters in arena selection, replacements, the Arcade finale and saving both records. The ordinary launch tests use synthetic pack inventories and require no disc.

## Hand motion

The renderer decodes the original five-finger motions from the shared hand bank. Each finger has a rotating base and two hinges. The opposite hand mirrors the rotations, keeping the costume’s own bone lengths. The hand motion runs below the wrist so it does not move the weapon or affect combat.

The default grip pairs for Mitsurugi, Taki and Xianghua were checked against the US game. Mitsurugi changes grip during his first entrance at tick 100. The renderer handles the corresponding timed gesture and return commands. Other styles currently choose a grip from the weapon attachment or a fallback pose. Some gestures and transitions still need verification.

## Weapon attachments

The motion header identifies which joint drives each weapon track. The renderer follows keyed attachments when switching hands, drawing a sword or moving a linked weapon. Taki’s sheath mounts use her chest and waist keys. Mitsurugi keeps his idle hip mount in motions that omit the sheath track. Unkeyed attachments can still use fallback hand placements. Existing packs already contain the motion headers.
