# Tekken Force in Tekken 4

Install Tekken Tag Tournament and Tekken 4 from your discs in **Game data**.
Reconvert Tekken 4 if your pack predates format 40. The four Force stages now
include the scenery flags, breakable objects, stage cards and music cues.
The European disc (SCES-50878) also supplies the fog settings and ending.
When ending data is absent the game goes straight from the final results to records.

Select **Tekken 4 → Mode Select → Tekken Force**. Start on a second, third or
fourth controller brings another player into the run. Local co-op is an
OpenKumite addition. For a quick desktop check, run these commands separately
with the packs installed.

```sh
openkumite --screen t4 --force --force-stage 1
openkumite --screen t4 --force --fighters 14 --force-players 2 --ai 1,2
openkumite --screen t4 --force --force-stage 4 --boss --buttons 3
openkumite --screen t4 --force --force-players 4 --ai 2,3,4
```

## Life bars and costumes

In solo play the lower left bar is yours and the lower right tracks your target.
In co-op, 1P and 2P flank the timer. The second row shows 3P and 4P as they join.
Each player keeps their own bar after a knockout. The enemy’s health appears
under its name in the arena. Local and online co-op use the same layout.

The two-player command above starts Kazuya and Paul. Watch the two ends of
Kazuya’s belt as he turns and kicks. They should swing independently and
settle against his legs. Joining mid-stage should preserve the other players’
costume motion. The stage-clear screen holds the final pose.

## Arena checks

In the dojo, check that the floor lights stay flat as the camera turns and
the paper doors are intact before an impact. During the boss entrance the
enemy health bar should disappear and then return when the fight starts.
Check both 4∶3 and widescreen for enemy names that extend past the edge.

## Online co-op

In Mode Select, press Right on **Team Battle** and choose **Online**. Seat two to four
players, then have the host choose **Tekken Force**. Each player picks a fighter.
Players join before stage one. Leaving during a stage ends that session for the group.
Stage clears carry the score and bonuses forward. Each new stage gets a fresh rollback
session. Open **Replays** beside **Survival** to watch a completed stage.

To check rollback with converted data, run the following command from the engine repository.
The tests compare simulated peers with delayed inputs and verify replay playback.

```sh
OK_T4_PACK=/path/to/packs/t4 cargo test --release -p openkumite --lib t4net -- --nocapture
```

## Comparing the camera with the PS2

The optional tests use a local pack and frame traces from the PS2 game
running in PCSX2. Set `OK_T4_PACK` to the directory containing the Tekken 4
manifest. The trace files are local test inputs. Without the corresponding
environment variables the data-dependent tests skip their comparisons.

```sh
export OK_T4_PACK=/path/to/packs/t4
cargo test --release -p kumite_game --lib t4::force:: -- --nocapture
cargo test --release -p openkumite --lib t4front::tests::force_ -- --nocapture

OK_T4_CAM=cam6.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM_PHASE=B OK_T4_CAM=cam10_cam.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM_PHASE=R OK_T4_CAM=cam13_cam.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM13=cam13.jsonl cargo test --release -p kumite_game --lib entrance_as_ps2 -- --nocapture
```

The follow test feeds the recorded player and target positions to the camera.
For each consecutive frame it measures the largest absolute X or Z error
across the eye and look-at point. After a gap the camera restarts from the
next recorded frame. The limits are 15 mm for the median and 50 mm for the
maximum. The European captures gave these results.

| Sequence | Frames | Median (mm) | Maximum (mm) |
| --- | ---: | ---: | ---: |
| Stage 1 opening | 1,498 | 10.145 | 47.900 |
| Stage 4 boss room | 1,361 | 3.285 | 9.713 |
| Stage 4 hall | 1,131 | 3.631 | 37.923 |

The scripted entrance uses a separate check of the 3D distance for the eye
and look-at point. The larger distance stayed within 1.088 mm over 185 sampled
frames against a 5 mm limit. These measurements cover the recorded sequences
only. They do not measure pixel differences or the full combat simulation.

## Local co-op

Co-op uses a separate camera that follows the route and widens as players
spread out. It slides along walls and rises in tight spaces. Boss entrances
still use the scripted view. The test `coop_camera_keeps_the_team_in_frame`
runs four CPU players for 1,800 frames on each of the four stages. At each
step it projects the hips of every living player into a 4∶3 frame and checks
that the camera moves less than half a meter between frames. This catches
abrupt changes of direction near pillars and walls. Players can still briefly
obscure each other.

## Arena and fight checks

Use your converted packs for these tests. Set `OK_T4_ROOT` to the game data directory
containing `packs/t4` and `packs/ttt`. The build can skip tests when data is absent.
The two arena tests need a GPU and run Tekken Tag Tournament fighters on Tekken 4 stages.

```sh
export OK_T4_PACK="$OK_T4_ROOT/packs/t4"
export OK_TTT_ASSETS="$OK_T4_ROOT/packs/ttt/assets"
cargo test --release -p openkumite --test t4_walls --test t4_feet -- --nocapture
cargo test --release -p kumite_game --lib -- t4::brawl:: t4::extra:: t4::tests::
cargo test --release -p openkumite --lib -- t4net::tests:: movie::tests::tekken4
```

On Laboratory, walk from the central platform onto the sloped outer ring. Check the
soles against the visible surface during a turn, a throw and the knockout replay.
In a four-player free-for-all, check that the camera keeps the remaining fighters
in view on different elevations. Let a knockout replay play through, then try
skipping one from the fourth controller.

If you have the PAL PCSX2 CPU traces, set `OK_T4_CPU_TRACES` to the directory of
version 3 JSON recordings. This check evaluates move requirements in the simulation
and compares the CPU state, selected move and controller input on each recorded call.

```sh
OK_T4_CPU_EVAL=1 cargo test --release -p kumite_sim --lib the_cpu_decides_as_pcsx2 -- --nocapture
```
