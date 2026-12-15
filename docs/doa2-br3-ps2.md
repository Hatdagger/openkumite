# DOA2 Hardcore and Bloody Roar 3 on PS2

These checks cover the standalone games opened from **Game data**. The experimental
[crossover](crossover.md) has its own match rules and clock.

## Playing

Convert your disc in **Game data**. After a successful conversion, the named **Play** button
sets the installed game as the main game and starts it. You can change it again with **Main game**.

* **Dead or Alive 2 Hardcore** runs on desktop. The default controller layout passes L1, L2, R1
  and R2 to the PS2 input driver. Assigning an attack or direction to a shoulder button takes
  precedence. A short button tap between simulation ticks reaches the next tick once.
* **Bloody Roar 3** runs on desktop, web and Android. European data uses 50 ticks per second.
  US data uses 60. The disc determines the timing without a settings change. Install one region
  at a time. A six-second PAL interval uses 300 ticks.
  On Android, **Import a .zip** reads the disc volume ID before choosing a Bloody Roar converter.
  The converter then verifies the boot executable. A cancelled file selection leaves the picker available.

## Dead or Alive 2 Hardcore

The comparison uses the original US executable SLUS-20071 and a locally converted US pack.
For each CPU match, the test initializes a fight from the first captured state, feeds the recorded
pads and compares the resulting state against the next capture after every tick. The 21 recordings
contain 20 runs of 10,799 comparisons and one of 1,799, for 217,779 comparisons in total.
All 21 reached the end after the fixes. Eleven reached the end before this work.

| Area | Behavior checked |
| --- | --- |
| Stage 5 | Falling to the lower floor, camera bearing, round restart positions, water crossings, a 50-tick pause on a danger-zone hit and particle lifetimes that affect the CPU random sequence |
| Stage 9 | Hand motion during a lamp blast and a knockout that skips the replay |
| Stage 10 | Circular boundary and the two phases of the eight-particle effect |
| Stages 12 and 13 | Window rim contact, rotating both fighters into the lower hall, switching collision maps and scenery, the low camera and the return to play |
| Stage 21 | Choosing the launch reaction at the edge, two successive descents and the replay camera |
| Stage 36 | Cage doors, the latch, the shake at the end of travel and impacts on panels |
| Stages 40 and 41 | Rectangular bounds, camera correction after a throw, post and column contact at different heights |
| Replay | Tengu's motion reset and the recorded side of a fall |

The comparator covers the fields recorded for each match. It checks fighter state, attacks,
contacts, stage state, random sequence, camera and replay data. Some captures omit draw-only
fields such as water geometry and rig texture offsets. Separate stage tests compare those
with renderer captures. Stage 5 was recorded again with emitter clocks and the pause counter.
Stage 36 was recorded again with the door and panel counters. Older short captures omit the
wind history. The test rejects incomplete input for writing fixtures.

### Running the checks

With a converted pack, run the tests from the repository root. The long comparison also
requires local JSON traces from the PS2 executable. Supply each match's segments in order.
A trace starts with a full state and continues with changes to the recorded memory ranges.
A pack alone does not generate a trace.

```sh
export OK_DOA2_ASSETS=/path/to/assets/packs/doa2/assets
cargo test --release -p kumite_game --lib dead_or_alive::doa2
cargo test --release -p kumite_game --test doa2
DOA2_TRACE=/path/to/match_0.json:/path/to/match_1.json \
  cargo test --release -p kumite_game --test doa2 frame::our_frames_are_the_games -- --nocapture
```

Use the platform's path separator for the segment list. For stage 36 include ranges
`653474.8` and `653448.10`. Stage 5 uses `67b7b0.498` and `653078.8` for its additional counters.

## Bloody Roar 3

The original European disc SLES-50203 was run in PCSX2. The live game used a 50 Hz PAL
display. The round countdown moved from 59 to 50 over nine seconds. The PS2 program's
round settings at 0x12FB1C through 0x12FB70 give the following game ticks.

| Time limit | European | US |
| --- | ---: | ---: |
| 20 seconds | 1,000 | 1,200 |
| 40 seconds | 2,000 | 2,400 |
| 60 seconds | 3,000 | 3,600 |
| 90 seconds | 4,500 | 5,400 |

The round timer, score time, movie playback and offline video/audio export use the region.
A 100-frame PAL export at 640 × 360 took two seconds, with 50 fps video and two seconds of
48 kHz audio. The desktop game displayed 59, 58 and 57 seconds at ticks 650, 700 and 750
of a direct Yugo mirror match on Freezing Space. The arcade test reached the ending after
ten fights and returned to the title. The web and Android checks reached a live fight.

```sh
export BR3_EXPORT=/path/to/assets/packs/br3
cargo test --release -p kumite_game --lib bloody_roar::fight::br3
cargo test --release -p kumite_game --test br3_arcade -- --nocapture
```

The tests that read game data skip when the matching pack is absent. The discs, traces,
screenshots and converted data stay local.

## Remaining differences

The CPU recordings cover specific fights and seeds. They cannot establish full visual or
gameplay parity. DOA2 still lacks some stage drawings, including the glass fragments and
spray simulated for timing, some breakable objects and danger-zone sounds. Older packs
without the stage 13 map and model cannot switch scenery after a stage 12 fall. Some camera
paths still use the regular fight view. DOA2's other game modes, browser and Android support
remain unfinished. The BR3 desktop shot differs in framing, lighting and mist. The US clock
has automated coverage. Only the European BR3 disc was available for a live PS2 comparison.
