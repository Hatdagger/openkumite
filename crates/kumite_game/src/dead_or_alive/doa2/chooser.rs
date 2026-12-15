//! The set chooser 0x20CEF0 (SLUS_200.71), run per player each frame after its input ring: by the player's input
//! mode [64DC58] (the action's byte 3, 0x2BDA40) it picks which command sets the matcher 0x210268 tries (the
//! fighter's list, then the common one), the walk / crouch / guard / free-step actions the held directions give, pops
//! the action queue into +0x30 (0x2125B0) and sets the guard +0x41 (0x20FBA8). Read op by op from the executable
//! (doa2core RE.md "The set chooser"); names say what the code tests, `bNN` / `gNNN` fields are commands::Side's.

use super::commands::{self, Fight, Side, NONE, WALK};
use crate::dead_or_alive::doa2;
use serde_json::Value;

/// A fighter's tables the chooser reads (the pack's `gameplay/<fighter>.json`).
#[derive(Debug, Default)]
pub struct Fighter {
    /// the costume's chest spring's coefficients (0x466340's per character and costume: the pull to rest, the damping,
    /// the push, the drop's scale; its `<id>.face.json` "chest", set by the caller; 0: none)
    pub chest: [f32; 4],
    /// per command set its entries (the matcher's bytecode)
    pub commands: Vec<Vec<Vec<u8>>>,
    /// per action its input mode (the action record's byte 3)
    pub modes: Vec<u8>,
    /// the down timers 0x202BF8 reads: (action, frames) of bin sections [25] (own), [26] (the foe's, by its throw),
    /// [29] (the foe's, added)
    pub down_time: Vec<(u16, u16)>,
    pub down_time_thrown: Vec<(u16, u16)>,
    pub down_time_foe: Vec<(u16, u16)>,
    /// per action its frame data (bin [20], 0x2C0438 / 0x2C07F8: 6 u16)
    pub frames: Vec<[u16; 6]>,
    /// per action its record (bin [0]): move, byte 2 (the move-end table's index), byte 3 (the state), byte 4 (the
    /// attack record), bytes 5..7
    pub actions: Vec<[u16; 7]>,
    /// the attack records (bin [2])
    pub attacks: Vec<Attack>,
    /// per attack index byte 1 of its bin [4] record (1: an action of state 0xE turns to the camera's way)
    pub attack_turns: Vec<u8>,
    /// per attack index its bin [4] record (0x2CA978: byte 8, u16 +0x18 / +0x1A the follow-ups; byte 0x1C the row of
    /// `b5`, 0x2CD3C8)
    pub b4: Vec<[u8; 32]>,
    /// bin [5] as u16s: per row the 8 reactions of a fighter hit on the ground (0x2CD3C8)
    pub b5: Vec<u16>,
    /// the 16-byte records of the actions below 0x1E and from 0x25D (bin [8], index action - 0x23F; 0x2C0490)
    pub actions_b: Vec<[u8; 16]>,
    /// bins [6] / [7]: per attack index the throws' / holds' 0x18-byte records (0x2BFCA8; f32 +0 the distance 0x2BF4B0
    /// keeps)
    pub throws: Vec<[u8; 24]>,
    pub holds: Vec<[u8; 24]>,
    /// per bin [4] record its damage list (0x2BFEB0: by the hit count)
    pub throw_damage: Vec<Vec<u8>>,
    /// per bins [6] / [7] record the damage list its u32 8 points at (0x2BFEB0 in states 0xA / 0xB)
    pub throw_lists: Vec<Vec<u8>>,
    pub hold_lists: Vec<Vec<u8>>,
    /// bin [3] / [32] as u16s: per attack 6 / 17 actions (0x2C1060 / 0x2C11E8)
    pub b3: Vec<u16>,
    pub b32: Vec<u16>,
    /// bin [21]: per move id (& 0x3FF) its script's words (empty: none); bin [19]: per hit-part list [slot, b0, b1]s
    pub scripts: Vec<Vec<i16>>,
    pub hit_parts: Vec<Vec<[u8; 3]>>,
    /// bin [16] the hit spheres (x, y, z, radius), bin [14] the capsules (x, y, z, x2, y2, z2, radius) (0x292440)
    pub spheres: Vec<[f32; 4]>,
    pub capsules: Vec<[f32; 7]>,
    /// bin [13] the attack spheres (x, y, z, radius) (0x292360)
    pub hit_spheres: Vec<[f32; 4]>,
    /// bin [18] / [17] the push shapes' spheres and capsules, as [16] / [14] (0x2926C8)
    pub push_spheres: Vec<[f32; 4]>,
    pub push_capsules: Vec<[f32; 7]>,
    /// bin [23] the head's look programs (0x296A00, 0x296BB8): the bytes, program n's offset in them ([n - 1]; None:
    /// none), the points they look at
    pub look_code: Vec<u8>,
    pub look_programs: Vec<Option<u16>>,
    pub look_points: Vec<[f32; 3]>,
    /// per costume its wings (crate::dead_or_alive::doa2::skeleton::wings; none for most)
    pub wings: Vec<Option<Wings>>,
    /// bin [24]: the faces of the fighter's own voices, 8.. (crate::dead_or_alive::doa2::face; none in a pack before them)
    pub faces: Vec<doa2::face::Voice>,
    /// the motion file (the pack's motion/index.json names it; loaded apart from the JSON)
    pub mot: doa2::mot::Mot,
    /// the CPU's data (crate::dead_or_alive::doa2::cpu): the bin's bytes from [29] to [9]'s end, read by file offset from `ai_base`
    pub ai_base: u32,
    /// bin [9]'s offset (its first 10 u32s point into [29])
    pub ai_nine: u32,
    pub ai: Vec<u8>,
}

/// A character's head tables (0x52FAF8 + 16 chr): its look limits (3 records: the usual, with +0x34, Helena's
/// special moves'; s16 pitch min / max, yaw max / min, pitch / yaw offsets, lean / roll per yaw, 0x296308), its eyes'
/// limit polygon (9 points, 0x297010) and f32 +0xC.
#[derive(Clone, Copy, Debug, Default)]
pub struct Head {
    pub limits: [[i16; 8]; 3],
    pub eyes: [[i16; 2]; 9],
    pub k: f32,
}

fn i16s(v: &Value) -> Option<Vec<i16>> {
    v.as_array()?.iter().map(|x| i16::try_from(x.as_i64()?).ok()).collect()
}

impl Head {
    fn from_json(v: &Value) -> Option<Head> {
        if v.is_null() {
            return Some(Head::default());
        }
        let eyes = i16s(&v["eyes"])?;
        Some(Head {
            limits: v["limits"].as_array()?.iter().map(|l| i16s(l)?.try_into().ok()).collect::<Option<Vec<_>>>()?.try_into().ok()?,
            eyes: std::array::from_fn(|i| [eyes.get(2 * i).copied().unwrap_or(0), eyes.get(2 * i + 1).copied().unwrap_or(0)]),
            k: v["k"].as_f64()? as f32,
        })
    }
}

/// A list of lists of `N` floats.
fn float_lists<const N: usize>(v: &Value) -> Option<Vec<[f32; N]>> {
    v.as_array()?.iter().map(|l| l.as_array()?.iter().map(|x| Some(x.as_f64()? as f32)).collect::<Option<Vec<_>>>()?.try_into().ok()).collect()
}

/// An attack record (bin [2], 0x24 bytes): the victim's reactions, the hold class, the guard level, the damage.
#[derive(Debug, Default, Clone)]
pub struct Attack {
    pub react: [i16; 10],
    pub r14: u16,
    pub r16: u16,
    pub hold: i16,
    pub level: u8,
    pub b1b: u8,
    /// u16 0x1C: the action a move ends in when the hit landed (0x2C0358; 0xFFFF none)
    pub r1c: u16,
    /// bytes 0x1E..0x22 (0x20: frames the victim's reaction is shortened by, 0x2CA318)
    pub r1e: [u8; 5],
    pub damage: u8,
}

impl Fighter {
    /// From the pack's `gameplay/<fighter>.json`; None when it is not that shape.
    pub fn from_json(v: &Value) -> Option<Fighter> {
        let modes = v["actions"].as_array()?.iter().map(|a| u8::try_from(a.get(2)?.as_u64()?).ok()).collect::<Option<_>>()?;
        let pairs = |v: &Value| v.as_array()?.iter().map(|p| Some((*u16s(p)?.first()?, *u16s(p)?.get(1)?))).collect::<Option<Vec<_>>>();
        Some(Fighter {
            chest: [0.0; 4],
            commands: commands::lists(&v["commands"])?,
            modes,
            down_time: pairs(&v["down_time"])?,
            down_time_thrown: pairs(&v["down_time_thrown"])?,
            down_time_foe: pairs(&v["down_time_foe"])?,
            frames: v["frames"].as_array()?.iter().map(|r| u16s(r)?.try_into().ok()).collect::<Option<_>>()?,
            actions: v["actions"].as_array()?.iter().map(|r| u16s(r)?.try_into().ok()).collect::<Option<_>>()?,
            attacks: v["attacks"].as_array()?.iter().map(Attack::from_json).collect::<Option<_>>()?,
            attack_turns: bytes(&v["attack_turns"])?,
            b4: v["b4"].as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect::<Option<_>>()?,
            actions_b: v["actions_b"].as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect::<Option<_>>()?,
            throws: v["throws"].as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect::<Option<_>>()?,
            holds: v["holds"].as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect::<Option<_>>()?,
            throw_damage: v["throw_damage"].as_array()?.iter().map(bytes).collect::<Option<_>>()?,
            throw_lists: v["throw_lists"].as_array()?.iter().map(bytes).collect::<Option<_>>()?,
            hold_lists: v["hold_lists"].as_array()?.iter().map(bytes).collect::<Option<_>>()?,
            b3: u16s(&v["b3"])?,
            b5: u16s(&v["b5"])?,
            b32: u16s(&v["b32"])?,
            scripts: scripts(&v["scripts"])?,
            hit_parts: triples(&v["hit_parts"])?,
            spheres: float_lists(&v["spheres"])?,
            capsules: float_lists(&v["capsules"])?,
            hit_spheres: float_lists(&v["hit_spheres"])?,
            push_spheres: float_lists(&v["push_spheres"])?,
            push_capsules: float_lists(&v["push_capsules"])?,
            look_code: if v["look"].is_null() { Vec::new() } else { bytes(&v["look"]["code"])? },
            look_programs: if v["look"].is_null() {
                Vec::new()
            } else {
                v["look"]["programs"].as_array()?.iter().map(|x| if x.is_null() { Some(None) } else { Some(Some(u16::try_from(x.as_u64()?).ok()?)) }).collect::<Option<_>>()?
            },
            look_points: if v["look"].is_null() { Vec::new() } else { float_lists(&v["look"]["points"])? },
            wings: v["wings"].as_array().map_or(Some(Vec::new()), |w| w.iter().map(|w| if w.is_null() { Some(None) } else { Wings::from_json(w).map(Some) }).collect())?,
            faces: doa2::face::voices(&v["faces"]).unwrap_or_default(),
            mot: Default::default(),
            ai_base: v["ai"]["base"].as_u64().and_then(|b| u32::try_from(b).ok()).unwrap_or(0),
            ai_nine: v["ai"]["nine"].as_u64().and_then(|b| u32::try_from(b).ok()).unwrap_or(0),
            ai: if v["ai"].is_null() { Vec::new() } else { bytes(&v["ai"]["bytes"])? },
        })
    }
}

/// A costume's `.dat` kind 5 record (0x231BA8's): its key frames, the rest angles, per bone its keys (x, y, z) and
/// its place in the bone before.
#[derive(Debug, Default)]
pub struct Wings {
    pub frames: u16,
    pub rest: [[u16; 3]; 3],
    pub keys: [Vec<[u16; 3]>; 3],
    pub places: [[f32; 3]; 3],
}

impl Wings {
    fn from_json(v: &Value) -> Option<Wings> {
        let angles = |v: &Value| v.as_array()?.iter().map(|a| a.as_array()?.iter().map(|x| Some(x.as_i64()? as u16)).collect::<Option<Vec<_>>>()?.try_into().ok()).collect::<Option<Vec<[u16; 3]>>>();
        let places = float_lists(&v["places"])?;
        Some(Wings {
            frames: u16::try_from(v["frames"].as_u64()?).ok()?,
            rest: angles(&v["rest"])?.try_into().ok()?,
            keys: [angles(&v["keys"][0])?, angles(&v["keys"][1])?, angles(&v["keys"][2])?],
            places: places.try_into().ok()?,
        })
    }
}

impl Attack {
    fn from_json(v: &Value) -> Option<Attack> {
        let i16s: Vec<i16> = v["react"].as_array()?.iter().map(|x| i16::try_from(x.as_i64()?).ok()).collect::<Option<_>>()?;
        let n = |k: &str| v[k].as_u64();
        Some(Attack {
            react: i16s.try_into().ok()?,
            r14: u16::try_from(n("r14")?).ok()?,
            r16: u16::try_from(n("r16")?).ok()?,
            hold: i16::try_from(v["hold"].as_i64()?).ok()?,
            level: u8::try_from(n("level")?).ok()?,
            b1b: u8::try_from(n("b1b")?).ok()?,
            r1c: u16::try_from(n("r1c")?).ok()?,
            r1e: bytes(&v["r1e"])?.try_into().ok()?,
            damage: u8::try_from(n("damage")?).ok()?,
        })
    }
}

/// Per script its s16 words (null: none).
fn scripts(v: &Value) -> Option<Vec<Vec<i16>>> {
    v.as_array()?.iter().map(|s| if s.is_null() { Some(Vec::new()) } else { s.as_array()?.iter().map(|w| i16::try_from(w.as_i64()?).ok()).collect() }).collect()
}

/// Lists of [byte; 3].
fn triples(v: &Value) -> Option<Vec<Vec<[u8; 3]>>> {
    v.as_array()?.iter().map(|l| l.as_array()?.iter().map(|t| bytes(t)?.try_into().ok()).collect()).collect()
}

fn rows16(v: &Value) -> Option<Vec<[u8; 16]>> {
    v.as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect()
}

fn bytes(v: &Value) -> Option<Vec<u8>> {
    v.as_array()?.iter().map(|x| u8::try_from(x.as_u64()?).ok()).collect()
}

/// The executable's tables the action state machines read (common.json "fight"; crate::dead_or_alive::doa2::action).
#[derive(Debug, Default)]
pub struct Tables {
    /// 0x5AF458: the 16-byte records of the actions 0x1E..0x25C (0x2C0490)
    pub actions: Vec<[u8; 16]>,
    /// the 23 tests of 0x2BDED8: (character (0xFF any), state, action)
    pub state_tests: Vec<Vec<(u8, u8, u16)>>,
    /// 0x5A81D0: per character (action, distance with byte 1, distance with byte 0) of 0x2C0B50
    pub near: Vec<Vec<(u16, f32, f32)>>,
    /// 0x5B1A18: per index (what 0x2BDAD0 returns, the action a move ends in); 0x5AC080 the index remap (0x2C4640)
    pub move_ends: Vec<(u16, u16)>,
    pub move_end_remap: Vec<(u8, u8)>,
    /// 0x5ABFF8: the moves 0x2C46A0 looks for
    pub keep_hit: Vec<u16>,
    /// the move start's: per character 0x2BEA48's turns (by +0x34 == 1), whether 0x2C2518 swaps actions and its
    /// records (character or 0xFF, -, action, the one it becomes), the moves 0x2C44B8 turns around
    pub turn_by_character: Vec<[i16; 2]>,
    pub swap_by_character: Vec<u8>,
    pub swaps: Vec<[u16; 4]>,
    pub turned_moves: Vec<u16>,
    /// the win poses' (crate::dead_or_alive::doa2::action::win_pose): per character the match's last round's (test, action), the
    /// (character, test, 7 actions) records and the 7 when none; the actions of state 0xC by +0x35 and +0x37
    pub win_last: Vec<Vec<(u8, u16)>>,
    pub win_lists: Vec<(u8, u8, [u16; 7])>,
    pub win_none: [u16; 7],
    pub win_state_c: [u16; 8],
    /// 0x5AD0E8: per character the intro's {wins in a row, action} (0x2C6E10)
    pub intro: Vec<Vec<(u8, u16)>>,
}

impl Tables {
    fn from_json(v: &Value) -> Option<Tables> {
        let pair16 = |p: &Value| Some((*u16s(p)?.first()?, *u16s(p)?.get(1)?));
        Some(Tables {
            actions: v["actions"].as_array()?.iter().map(|r| bytes(r)?.try_into().ok()).collect::<Option<_>>()?,
            state_tests: v["state_tests"]
                .as_array()?
                .iter()
                .map(|l| l.as_array()?.iter().map(|t| Some((u8::try_from(t[0].as_u64()?).ok()?, u8::try_from(t[1].as_u64()?).ok()?, u16::try_from(t[2].as_u64()?).ok()?))).collect())
                .collect::<Option<_>>()?,
            near: v["near"]
                .as_array()?
                .iter()
                .map(|l| l.as_array()?.iter().map(|t| Some((u16::try_from(t[0].as_u64()?).ok()?, t[1].as_f64()? as f32, t[2].as_f64()? as f32))).collect())
                .collect::<Option<_>>()?,
            move_ends: v["move_ends"].as_array()?.iter().map(pair16).collect::<Option<_>>()?,
            move_end_remap: v["move_end_remap"].as_array()?.iter().map(|p| Some((*bytes(p)?.first()?, *bytes(p)?.get(1)?))).collect::<Option<_>>()?,
            keep_hit: u16s(&v["keep_hit"])?,
            turn_by_character: v["turn_by_character"].as_array()?.iter().map(|t| Some([i16::try_from(t.get(0)?.as_i64()?).ok()?, i16::try_from(t.get(1)?.as_i64()?).ok()?])).collect::<Option<_>>()?,
            swap_by_character: bytes(&v["swap_by_character"])?,
            swaps: v["swaps"].as_array()?.iter().map(|r| u16s(r)?.try_into().ok()).collect::<Option<_>>()?,
            turned_moves: u16s(&v["turned_moves"])?,
            win_last: v["win_last"].as_array()?.iter().map(|l| l.as_array()?.iter().map(|r| Some((u8::try_from(*u16s(r)?.first()?).ok()?, *u16s(r)?.get(1)?))).collect()).collect::<Option<_>>()?,
            win_lists: v["win_lists"]
                .as_array()?
                .iter()
                .map(|r| Some((u8::try_from(r[0].as_u64()?).ok()?, u8::try_from(r[1].as_u64()?).ok()?, u16s(&r[2])?.try_into().ok()?)))
                .collect::<Option<_>>()?,
            win_none: u16s(&v["win_none"])?.try_into().ok()?,
            win_state_c: u16s(&v["win_state_c"])?.try_into().ok()?,
            intro: v["intro"]
                .as_array()?
                .iter()
                .map(|l| l.as_array()?.iter().map(|r| Some((u8::try_from(r[0].as_u64()?).ok()?, u16::try_from(r[1].as_u64()?).ok()?))).collect())
                .collect::<Option<_>>()?,
        })
    }
}

/// The executable's tables the hits read (common.json "hits"; crate::dead_or_alive::doa2::action::hits).
#[derive(Debug, Default)]
pub struct HitTables {
    /// 0x5AC138: (character, move, frames) after which a move may be thrown (0x2C5EA8)
    pub late: Vec<(u8, u16, u8)>,
    /// 0x5AC120: (character, move) throws whose foe may be thrown back (0x2C5E28)
    pub throws: Vec<(u8, u16)>,
    /// 0x5AC460: per character the actions its throws catch in states 0xA / 0xB (0x2C5930)
    pub thrown: Vec<Vec<u16>>,
    /// 0x5AE4C0: a throw's kind on a downed foe by where it stands (0x2C1258)
    pub down_kinds: Vec<u16>,
    /// f64 [634990] / [634998]: added to a throw's range on a foe in state 5 / down in front (0x2CEFF0)
    pub range_scale: [f64; 2],
    /// 0x5AADA8: per character the 16-byte records of the attacks that blow the foe away (u16 action first; 0x2C4938);
    /// 0x5AC4E8: the reactions a wall near behind changes (u16 move, f32 distance, s32 turn, u32; 0x2C4A30)
    pub blows: Vec<Vec<[u8; 16]>>,
    pub wall_reactions: Vec<[u8; 16]>,
    /// 0x532640: the slides a hit pushes its victim back with (speed, slowing, reach, turn) and their first address
    pub slides: Vec<(f32, f32, f32, i32)>,
    pub slides_at: u32,
    /// 0x532D70: per character the walks' (actions 0x15..0x1C) {way, speed}, 5 near then 5 far (none: empty)
    pub walks: Vec<Vec<(i32, f32)>>,
    /// the launches (0x29E860): `falls` {pitch, speed, kind} by a falling hit's byte 0xC (0x531C70), `kinds` {fall,
    /// fall past the top, slowing, slowing on} (0x532340), `turns` {pitch, speed} by an attack's byte 0x21 and the
    /// victim's +0x45 (0x5324B0), per character `speeds` (0x532528) and `heights` x `height_scale` (0x532590, 0x64B4B4)
    pub falls: Vec<(i32, f32, u8)>,
    pub fall_kinds: Vec<[f32; 4]>,
    pub turns: Vec<Vec<(i32, f32)>>,
    pub speeds: Vec<f32>,
    pub heights: Vec<f32>,
    pub height_scale: f32,
    /// the jumps (0x29EF50): {frames, way} by +0x43 x 3 + +0x44 (0x5324C0), the fall and x / z slowing (0x532518), the
    /// first speed's less (0x64B4BC)
    pub jumps: Vec<(i32, f32)>,
    pub jump_fall: [f32; 3],
    pub jump_lift: f32,
    /// 0x5AB7D8: the wall throws (0x2BEF30): {character, action, new action, farthest (0: any), place (0: none), the
    /// hit's side (0x2BF360)} and the first record's address ([64FC48] keeps a record's)
    pub wall_throws: Vec<(u8, u16, u16, f32, f32, u8)>,
    pub wall_throws_at: u32,
}

impl HitTables {
    fn from_json(v: &Value) -> Option<HitTables> {
        let n = |x: &Value| x.as_u64();
        Some(HitTables {
            late: v["late"].as_array()?.iter().map(|e| Some((u8::try_from(n(&e[0])?).ok()?, u16::try_from(n(&e[1])?).ok()?, u8::try_from(n(&e[2])?).ok()?))).collect::<Option<_>>()?,
            throws: v["throws"].as_array()?.iter().map(|e| Some((u8::try_from(n(&e[0])?).ok()?, u16::try_from(n(&e[1])?).ok()?))).collect::<Option<_>>()?,
            thrown: v["thrown"].as_array()?.iter().map(u16s).collect::<Option<_>>()?,
            down_kinds: u16s(&v["down_kinds"])?,
            range_scale: [v["range_scale"][0].as_f64()?, v["range_scale"][1].as_f64()?],
            blows: v["blows"].as_array()?.iter().map(rows16).collect::<Option<_>>()?,
            wall_reactions: rows16(&v["wall_reactions"])?,
            slides: v["slides"]["records"]
                .as_array()?
                .iter()
                .map(|r| Some((r[0].as_f64()? as f32, r[1].as_f64()? as f32, r[2].as_f64()? as f32, i32::try_from(r[3].as_i64()?).ok()?)))
                .collect::<Option<_>>()?,
            slides_at: u32::try_from(v["slides"]["base"].as_u64()?).ok()?,
            falls: v["launches"]["falls"].as_array()?.iter().map(|r| Some((i32::try_from(r[0].as_i64()?).ok()?, r[1].as_f64()? as f32, u8::try_from(r[2].as_u64()?).ok()?))).collect::<Option<_>>()?,
            fall_kinds: v["launches"]["kinds"].as_array()?.iter().map(|r| Some([0, 1, 2, 3].map(|i| r[i].as_f64().unwrap_or(0.0) as f32))).collect::<Option<_>>()?,
            turns: v["launches"]["turns"]
                .as_array()?
                .iter()
                .map(|c| c.as_array()?.iter().map(|r| Some((i32::try_from(r[0].as_i64()?).ok()?, r[1].as_f64()? as f32))).collect())
                .collect::<Option<_>>()?,
            speeds: v["launches"]["speeds"].as_array()?.iter().map(|x| Some(x.as_f64()? as f32)).collect::<Option<_>>()?,
            heights: v["launches"]["heights"].as_array()?.iter().map(|x| Some(x.as_f64()? as f32)).collect::<Option<_>>()?,
            height_scale: v["launches"]["height_scale"].as_f64()? as f32,
            jumps: v["jumps"]["records"].as_array()?.iter().map(|r| Some((i32::try_from(r[0].as_i64()?).ok()?, r[1].as_f64()? as f32))).collect::<Option<_>>()?,
            jump_fall: [0, 1, 2].map(|i| v["jumps"]["fall"][i].as_f64().unwrap_or(0.0) as f32),
            jump_lift: v["jumps"]["lift"].as_f64()? as f32,
            wall_throws: v["wall_throws"]["records"]
                .as_array()?
                .iter()
                .map(|r| {
                    let (b, h) = (|i: usize| u8::try_from(r[i].as_u64()?).ok(), |i: usize| u16::try_from(r[i].as_u64()?).ok());
                    Some((b(0)?, h(1)?, h(2)?, r[3].as_f64()? as f32, r[4].as_f64()? as f32, b(5)?))
                })
                .collect::<Option<_>>()?,
            wall_throws_at: u32::try_from(v["wall_throws"]["base"].as_u64()?).ok()?,
            walks: v["walks"].as_array()?.iter().map(|c| c.as_array()?.iter().map(|r| Some((i32::try_from(r[0].as_i64()?).ok()?, r[1].as_f64()? as f32))).collect()).collect::<Option<_>>()?,
        })
    }
}

/// The executable's tables (the pack's `gameplay/common.json`: "commands", "input", "fight").
#[derive(Debug, Default)]
pub struct Common {
    /// the executable's data the CPU reads (crate::dead_or_alive::doa2::cpu), as (address, bytes) blocks
    pub cpu: Vec<(u32, Vec<u8>)>,
    pub commands: Vec<Vec<Vec<u8>>>,
    /// 0x3B7FB0: actions a queued action may stay (0x203480)
    pub keep: Vec<u16>,
    /// 0x3B80D8: per character, more of them
    pub keep_by_character: Vec<Vec<u16>>,
    /// 0x3B8178: (set, set) pairs the chooser swaps when [48F9A2 + side] is set
    pub set_remap: Vec<(u16, u16)>,
    /// free step 0x212B40: per action 0x1D.. its direction code (0x3B8268) and numpad direction (0x3B8248); per numpad
    /// direction the action facing one way (0x3B81E8) or the other (0x3B8200)
    pub step_codes: Vec<u16>,
    pub step_numpad: Vec<u32>,
    pub step_actions: Vec<u16>,
    pub step_turned: Vec<u16>,
    /// 0x3B52D8: per character the foe's moves (+0x50) 0x203408 looks for
    pub foe_moves: Vec<Vec<u16>>,
    /// 0x3B5280: the wake-up actions by direction (x8), +0x35 (x4) and +0x37 (0x2032E8)
    pub wake_ups: Vec<u16>,
    pub fight: Tables,
    pub hits: HitTables,
    /// bin/anime_cm.bin's scripts (the moves >= 0x2000)
    pub scripts: Vec<Vec<i16>>,
    pub script: ScriptTables,
    /// 0x52ED40: per character the 23 bone offsets (x, y, z) the skeleton task builds the bones with (none: 0)
    pub bones: Vec<[[f32; 3]; 23]>,
    /// 0x52FAF8: per character the head's look limits and eye polygon; 0x52F980 the look limits when [64EF60]
    pub head: Vec<Head>,
    pub look_limits_ef60: [i16; 8],
    /// 0x294340: the turns a motion's end takes by its kind, per character (by 0x52F0C8; none: 0) and thrown ([0x52F148])
    pub end_turns: Vec<[u16; 12]>,
    pub end_turns_thrown: [u16; 12],
    /// the facing's (0x2BEDC0, 0x2030E8): per character {s32, s32} limits (0x5A8540); Ryu's actions that face back
    /// (0x3B5340)
    pub facing_limits: Vec<[i32; 2]>,
    pub facing_backs: Vec<u16>,
    /// 0x5324C0: the sidesteps' (frames, f32) by +0x43 x 3 + +0x44 (0x2A1C60)
    pub sidesteps: Vec<(u32, f32)>,
    /// motion/comon.mot: the motions >= 0x2000 and those of the moves >= 0x2000 (loaded apart from the JSON)
    pub mot: doa2::mot::Mot,
    /// gameplay/camera.bin at "camera" "base" (its bytes loaded apart from the JSON)
    pub camera: doa2::camera::Data,
    pub round: doa2::round::Tables,
    /// common.json "light" (none in a pack before it: the fighters drawn as before)
    pub light: Option<doa2::light::Tables>,
    /// common.json "faces" (crate::dead_or_alive::doa2::face; none in a pack before it: no faces)
    pub faces: doa2::face::Tables,
}

/// The executable's tables the script interpreter reads (common.json "script"; crate::dead_or_alive::doa2::script): the hit-part lists of
/// ops 0x20 (0x52D5D0) and 0x34 (0x52D750), per character the sound lists of ops 0x51 / 0x52 (5 each), the sounds of
/// ops 0x3F (3) and 0x58 (6, the other language's from 3), op 0x4D's flags, the voices of ops 0x42 / 0x5E.
#[derive(Debug, Default)]
pub struct ScriptTables {
    pub hit_parts_20: Vec<Vec<[u8; 3]>>,
    pub hit_parts_34: Vec<Vec<[u8; 3]>>,
    pub sounds_51: Vec<Vec<u16>>,
    pub sounds_52: Vec<Vec<u16>>,
    pub sounds_3f: Vec<Vec<u32>>,
    pub sounds_58: Vec<Vec<u32>>,
    pub flags_4d: Vec<u8>,
    pub voices: Vec<i16>,
    /// the motion set 0x28D820's (crate::dead_or_alive::doa2::motion): per character the hit-part list a move starts with (0x52CD68: neutral,
    /// others, state 0xD 0x40..0x67, state 9 at a move end), the turns of state 3 actions 0xA4 / 0xA5 by the action
    /// before - 0x40 (0x52F150), per character the slow frames of state 0xA (0x52F578), the frames by (action before,
    /// action) below 0x12 (0x52F598) and per character the action of 0x2C6088 (0x5AB710 + 2)
    pub start_hit_parts: Vec<Vec<i8>>,
    pub turns_a4: Vec<u16>,
    pub slow_frames: Vec<u8>,
    pub start_waits: Vec<Vec<i8>>,
    pub action_2c6088: Vec<u16>,
    /// 0x2937A8's fixed stances (0x52D780: [64E440] 1 / not 1 of: [64F308] 2, +0x34 0, +0x34 not 0): the pelvis
    /// rotation A and the limbs; Tengu's legs lifted by [64B434]
    pub stances: Vec<([i32; 3], [doa2::mot::Limb; 4])>,
    pub tengu_leg_up: f32,
}

impl ScriptTables {
    fn from_json(v: &Value) -> Option<ScriptTables> {
        let u32s = |v: &Value| v.as_array()?.iter().map(|l| l.as_array()?.iter().map(|x| u32::try_from(x.as_u64()?).ok()).collect()).collect::<Option<Vec<_>>>();
        let u16l = |v: &Value| v.as_array()?.iter().map(u16s).collect::<Option<Vec<_>>>();
        Some(ScriptTables {
            hit_parts_20: triples(&v["hit_parts_20"])?,
            hit_parts_34: triples(&v["hit_parts_34"])?,
            sounds_51: u16l(&v["sounds_51"])?,
            sounds_52: u16l(&v["sounds_52"])?,
            sounds_3f: u32s(&v["sounds_3f"])?,
            sounds_58: u32s(&v["sounds_58"])?,
            flags_4d: bytes(&v["flags_4d"])?,
            voices: v["voices"].as_array()?.iter().map(|x| i16::try_from(x.as_i64()?).ok()).collect::<Option<_>>()?,
            start_hit_parts: i8s(&v["start_hit_parts"])?,
            turns_a4: u16s(&v["turns_a4"])?,
            slow_frames: bytes(&v["slow_frames"])?,
            start_waits: i8s(&v["start_waits"])?,
            action_2c6088: u16s(&v["action_2c6088"])?,
            stances: v["stances"].as_array()?.iter().map(stance).collect::<Option<_>>()?,
            tengu_leg_up: v["tengu_leg_up"].as_f64()? as f32,
        })
    }
}

fn stance(v: &Value) -> Option<([i32; 3], [doa2::mot::Limb; 4])> {
    let ints = |v: &[Value]| v.iter().map(|x| i32::try_from(x.as_i64()?).ok()).collect::<Option<Vec<_>>>();
    let rot = ints(v["rot"].as_array()?)?.try_into().ok()?;
    let limbs = v["limbs"].as_array()?.iter().map(|l| {
        let l = l.as_array()?;
        let (f, n) = (l.get(..3)?.iter().map(|x| Some(x.as_f64()? as f32)).collect::<Option<Vec<_>>>()?, ints(l.get(3..8)?)?);
        Some(doa2::mot::Limb { pos: f.try_into().ok()?, rot: n[..3].try_into().ok()?, hinge: n[3..].try_into().ok()? })
    });
    Some((rot, limbs.collect::<Option<Vec<_>>>()?.try_into().ok()?))
}

fn i8s(v: &Value) -> Option<Vec<Vec<i8>>> {
    v.as_array()?.iter().map(|l| l.as_array()?.iter().map(|x| i8::try_from(x.as_i64()?).ok()).collect()).collect()
}

fn u16s(v: &Value) -> Option<Vec<u16>> {
    v.as_array()?.iter().map(|x| u16::try_from(x.as_u64()?).ok()).collect()
}

impl Common {
    /// From the pack's `gameplay/common.json`; None when it is not that shape (or the disc's tables are not known).
    pub fn from_json(v: &Value) -> Option<Common> {
        let i = &v["input"];
        let by_chr = |v: &Value| v.as_array()?.iter().map(u16s).collect::<Option<Vec<_>>>();
        let fs = &i["free_step"];
        Some(Common {
            commands: commands::lists(&v["commands"])?,
            keep: u16s(&i["keep"])?,
            keep_by_character: by_chr(&i["keep_by_character"])?,
            set_remap: i["set_remap"].as_array()?.iter().map(|p| Some((u16s(p)?.first().copied()?, u16s(p)?.get(1).copied()?))).collect::<Option<_>>()?,
            step_codes: u16s(&fs["codes"])?,
            step_numpad: fs["numpad"].as_array()?.iter().map(|x| u32::try_from(x.as_u64()?).ok()).collect::<Option<_>>()?,
            step_actions: u16s(&fs["actions"])?,
            step_turned: u16s(&fs["actions_turned"])?,
            foe_moves: by_chr(&i["foe_moves_by_character"])?,
            wake_ups: u16s(&i["wake_ups"])?,
            fight: Tables::from_json(&v["fight"])?,
            hits: HitTables::from_json(&v["hits"])?,
            scripts: scripts(&v["scripts"])?,
            script: ScriptTables::from_json(&v["script"])?,
            bones: v["skeleton"]["offsets"].as_array()?.iter().map(|o| if o.is_null() { Some([[0.0; 3]; 23]) } else { float_lists(o)?.try_into().ok() }).collect::<Option<_>>()?,
            head: v["skeleton"]["head"].as_array()?.iter().map(Head::from_json).collect::<Option<_>>()?,
            look_limits_ef60: i16s(&v["skeleton"]["look_limits_ef60"])?.try_into().ok()?,
            end_turns: v["skeleton"]["end_turns"].as_array()?.iter().map(|o| if o.is_null() { Some([0; 12]) } else { u16s(o)?.try_into().ok() }).collect::<Option<_>>()?,
            end_turns_thrown: u16s(&v["skeleton"]["end_turns_thrown"])?.try_into().ok()?,
            facing_limits: i["facing"]["limits"].as_array()?.iter().map(|p| Some([i32::try_from(p[0].as_i64()?).ok()?, i32::try_from(p[1].as_i64()?).ok()?])).collect::<Option<_>>()?,
            facing_backs: u16s(&i["facing"]["backs"])?,
            sidesteps: i["sidesteps"].as_array()?.iter().map(|p| Some((u32::try_from(p[0].as_u64()?).ok()?, p[1].as_f64()? as f32))).collect::<Option<_>>()?,
            mot: Default::default(),
            cpu: match v["cpu"]["blocks"].as_array() {
                Some(b) => b.iter().map(|b| Some((u32::try_from(b[0].as_u64()?).ok()?, bytes(&b[1])?))).collect::<Option<_>>()?,
                None => Vec::new(),
            },
            round: doa2::round::Tables::from_json(&v["round"])?,
            light: doa2::light::Tables::from_json(&v["light"]),
            faces: doa2::face::Tables::from_json(&v["faces"]).unwrap_or_default(),
            camera: doa2::camera::Data {
                base: u32::try_from(v["camera"]["base"].as_u64()?).ok()?,
                bytes: Vec::new(),
                win_views: v["camera"]["win_views"]
                    .as_array()?
                    .iter()
                    .map(|c| c.as_array()?.iter().map(|l| l.as_array()?.iter().map(|a| u32::try_from(a.as_u64()?).ok()).collect()).collect())
                    .collect::<Option<_>>()?,
            },
        })
    }
}

/// The jump tables 0x612820 / 0x612840 / 0x612880: a button nibble 1..7 (F 1, P 2, K 4) -> the set's offset.
const BY_BUTTONS: [u16; 7] = [0, 1, 3, 2, 4, 5, 6];

struct Ch<'a> {
    f: &'a mut Fight,
    d: [&'a Fighter; 2],
    c: &'a Common,
    side: usize,
}

impl Ch<'_> {
    fn me(&mut self) -> &mut Side {
        &mut self.f.sides[self.side]
    }
    fn s(&self) -> Side {
        self.f.sides[self.side]
    }
    fn held(&self, n: i16) -> u16 {
        self.f.sides[self.side].ring.held_ago(n)
    }
    fn press(&self, n: i16) -> u16 {
        self.f.sides[self.side].ring.press_ago(n)
    }
    fn merged(&self, n: i16) -> u16 {
        self.f.sides[self.side].ring.merged_ago(n)
    }
    /// 0x2107B8 forward / back by the side's facing.
    fn remap(&self, c: u16) -> u16 {
        if self.s().facing == 1 {
            c & 0xFF3F | (c & 0x80) >> 1 | (c & 0x40) << 1
        } else {
            c
        }
    }
    /// [64DD91] when [64DD92] is 1, else 1: where the ring is read from
    fn from(&self) -> u8 {
        if self.f.d92 == 1 {
            self.f.d91
        } else {
            1
        }
    }
    /// The inline queue push: `a` at the end of the side's queue when it has room.
    fn push(&mut self, a: u16) {
        let s = self.me();
        if s.count < 4 {
            if let Some(q) = s.queue.get_mut(s.count as u8 as usize) {
                *q = a;
            }
            s.count += 1;
        }
    }
    /// push the picked action unless it is NONE
    fn push_picked(&mut self) {
        if self.f.action != NONE {
            self.push(self.f.action);
        }
    }
    fn run(&mut self, list: Option<&Vec<Vec<u8>>>) {
        let ring = self.s().ring;
        let from = self.from();
        let mut a = self.f.action;
        commands::run(list.map_or(&[][..], |l| &l[..]), &ring, self.f, self.side, from, &mut a);
        self.f.action = a;
    }
    /// 0x20FF88: command set `n`, the fighter's list then the common one.
    fn set(&mut self, n: u16) {
        // shortcut: tag battles first pick the partner's side (0x203B68); port with tag
        let mut n = n;
        if self.s().f9a2 != 0 {
            if let Some(&(_, to)) = self.c.set_remap.iter().find(|p| p.0 == n) {
                n = to;
            }
        }
        (self.f.dbe8, self.f.dbec, self.f.dbf0) = (i32::from(n), 0, 0);
        let d = self.d[self.side];
        self.run(d.commands.get(usize::from(n)));
        if self.f.action == NONE {
            self.f.dbf0 = 1;
            let c = self.c;
            self.run(c.commands.get(usize::from(n)));
        }
    }
    /// 0x2101B8: command set `n` of the foe's list (against my ring), then the common one.
    fn foe_set(&mut self, n: u16) {
        (self.f.dbe8, self.f.dbec, self.f.dbf0) = (i32::from(n), 2, 0);
        let d = self.d[self.side ^ 1];
        self.run(d.commands.get(usize::from(n)));
        if self.f.action == NONE {
            self.f.dbf0 = 1;
            let c = self.c;
            self.run(c.commands.get(usize::from(n)));
        }
    }
    /// 0x2BDA40: the input mode of action `a` (from the foe's tables when I am thrown, +0x32 == 1).
    fn mode_of(&self, a: u16) -> u8 {
        let bin = if self.s().b32 == 1 { self.side ^ 1 } else { self.side };
        self.d[bin].modes.get(usize::from(a)).copied().unwrap_or(0)
    }
    /// 0x203480 on 0x3B7FB0 / on 0x3B80D8[character]
    fn keeps(&self, a: u16) -> bool {
        self.c.keep.contains(&a)
    }
    fn keeps_mine(&self, a: u16) -> bool {
        self.c.keep_by_character.get(usize::from(self.s().chr)).is_some_and(|l| l.contains(&a))
    }
    /// 0x212548 empties the queue.
    fn clear(&mut self) {
        let s = self.me();
        s.queue = [NONE; 4];
        s.count = 0;
    }
    /// [64E45A] ^ side ^ [652E78 + side] ^ +0x3A: the free step's and the wake-ups' facing switch
    fn turned(&self) -> bool {
        let s = self.s();
        (i32::from(self.f.e45a ^ self.side as u8 ^ s.x2e78) ^ i32::from(s.b3a)) != 0
    }

    /// 0x2125B0: the queue's head into +0x30 when +0x30 is free.
    fn pop(&mut self) {
        let s = self.s();
        if s.next != NONE || s.count <= 0 {
            return;
        }
        if s.queue[0] == 0xC3 && (2..=3).contains(&s.state) && s.b39 != 2 {
            return;
        }
        {
            let s = self.me();
            s.next = s.queue[0];
            s.queue = [s.queue[1], s.queue[2], s.queue[3], NONE];
            s.count -= 1;
        }
        let s = self.s();
        if (0x1D..0x25).contains(&s.next) && s.gbd0 == 0 {
            let m = self.me();
            m.gbd0 = 1;
            m.gbe0 = u32::MAX;
            self.free_step();
            let a = self.f.action;
            self.me().next = a;
        }
        // shortcut: Helena's 0xF3 / 0xF7 (0x212C88) and character 24's 0xE2 / 0xE3 (0x212D60) are not ported yet
        let s = self.s();
        if s.next == 0xC3 {
            // shortcut: in tag battles 0xC3 is the tag (0x26D6A0, 0x203F10); outside them it becomes the stance below
            let m = self.me();
            m.next = if (2..=3).contains(&s.state) {
                NONE
            } else if s.ga0 != 0 {
                u16::from(s.b34) * 2 + 0x8A
            } else {
                u16::from(s.b34) * 2 + 0x84
            };
        }
    }

    /// 0x212B40: a free step starts (+0x30 in 0x1D..0x24): its direction, and the action facing that way.
    fn free_step(&mut self) {
        let s = self.s();
        let k = usize::from(s.next.wrapping_sub(0x1D));
        let code = self.c.step_codes.get(k).copied().unwrap_or(0);
        let numpad = self.c.step_numpad.get(k).copied().unwrap_or(0);
        let turned = self.turned();
        let gd8 = self.remap(code);
        self.me().gd8 = gd8;
        let t = if turned { &self.c.step_turned } else { &self.c.step_actions };
        let a = t.get(numpad as usize).copied().unwrap_or(0);
        if a != 0 {
            self.f.action = a;
        } else {
            self.f.action = NONE;
            self.me().gbd0 = 0;
        }
        let m = self.me();
        m.gbe0 = numpad;
        let n = usize::try_from(m.count).unwrap_or(0);
        for q in m.queue.iter_mut().take(n) {
            if (0x1D..0x25).contains(q) {
                *q = NONE;
            }
        }
    }

    /// 0x212F38: F held starts the guard (0xC6 standing, 0xC7 crouching, +2 in the low stance).
    fn guard(&mut self) {
        let s = self.s();
        if s.gbd0 != 0 || matches!(s.action, 0xC8 | 0xC9) || self.f.action != NONE || matches!(s.action, 0xC6 | 0xC7) {
            return;
        }
        if s.b62 != 0xFF {
            if s.chr == 7 && self.held(1) & 1 != 0 {
                self.f.action = 0xF1;
                self.push(0xF1);
                self.pop();
            }
            return;
        }
        if self.held(1) & 1 == 0 {
            return;
        }
        self.f.action = if self.held(1) & 0x10 != 0 { 0xC7 } else { 0xC6 };
        if s.ga0 != 0 {
            self.f.action += 2;
        }
        self.push(self.f.action);
        self.pop();
    }

    /// 0x212E98: a free step ends into its stop action.
    fn step_end(&mut self) {
        let a = self.s().action;
        self.f.action = NONE;
        if (0x15..0x25).contains(&a) {
            self.f.action = if a < 0x1D { a + 0x10 } else { a + 8 };
        } else if (0x2D..=0x2E).contains(&a) {
            self.f.action = 0x2F;
        }
        self.push_picked();
    }

    /// 0x212880: during a free step the held direction (numpad) picks the next step action.
    fn step_dir(&mut self) {
        let h = self.held(i16::from(self.from()));
        let dir = h & 0xF0;
        let s = self.s();
        let was = s.gbe0;
        let turned = self.turned();
        let n: u32 = if dir == s.gd8 && dir != 0 && (was as i32) > 0 {
            was
        } else {
            match self.remap(h) & 0xF0 {
                0x20 => 8,
                0x10 => 2,
                0x40 => 6,
                0x80 => 4,
                0x50 => 3,
                0x90 => 1,
                0xA0 => 7,
                0x60 => 9,
                _ => 0,
            }
        };
        self.me().gd8 = dir;
        let t = if turned { &self.c.step_turned } else { &self.c.step_actions };
        let a = t.get(n as usize).copied().unwrap_or(0);
        if n == was {
            if n == 0 {
                if self.f.e452 == 0 {
                    self.me().gc10 -= 1;
                }
                if self.s().gc10 > 0 {
                    self.me().gbd0 = u32::MAX;
                }
            }
        } else {
            self.me().gc10 = 4;
            if a != 0 {
                self.f.action = if was == u32::MAX { a } else { a.wrapping_sub(8) };
            } else {
                let act = self.s().action;
                if (0x15..0x25).contains(&act) && act < 0x1D {
                    self.f.action = act + 0x10;
                }
            }
        }
        self.me().gbe0 = n;
    }

    /// 0x2130C0: L with a direction starts a free step; then set 0 (with 0x212880's step actions).
    fn step_or_set0(&mut self) {
        let h = self.remap(self.held(i16::from(self.from())));
        self.f.action = NONE;
        let s = self.s();
        if s.count > 0 || s.next != NONE || s.ga0 != 0 {
            return;
        }
        if h & 0xF0 != 0 && h & 0x200 != 0 {
            if s.state != 0 || s.action < 0x15 || s.action >= 0x30 {
                self.me().gbe0 = u32::MAX;
            }
            self.me().gbd0 = 0;
            self.guard();
            if h & 1 == 0 {
                self.me().gbd0 = 1;
            }
        }
        if self.s().gbd0 == 1 && self.f.action == NONE {
            self.set(0);
            if self.f.action == NONE {
                self.step_dir();
                let s = self.s();
                if s.state == 0 {
                    match (s.action, self.f.action) {
                        (5 | 3, 0x1D) => self.f.action = 1,
                        (4, 0x1E) => self.f.action = 2,
                        _ => {}
                    }
                }
            }
        }
        // (a match is queued twice: by the matcher or 0x212F38, then here)
        self.push_picked();
    }

    /// 0x20FBA8: the guard this frame, +0x41 (1 standing, 2 crouching), from the held direction and the action.
    fn guard_flag(&mut self) {
        let s = self.s();
        if s.ga0 != 0 {
            return;
        }
        let dir = s.ring.at[usize::from(s.ring.newest & 15)].held & 0xF0;
        let back = if usize::from(self.f.e45a) == self.side { [0x80, 0xA0] } else { [0x40, 0x60] };
        let low = if usize::from(self.f.e45a) == self.side { 0x90 } else { 0x50 };
        if back.contains(&dir) {
            self.me().b41 = 1;
        } else if dir == low || dir == 0x10 {
            self.me().b41 = 2;
        }
        let s = self.s();
        let v = match s.action {
            0xC6 => Some(1),
            0xC7 => Some(2),
            0xC8 if s.g48 >= 8 => Some(1),
            0xC9 if s.g48 >= 8 => Some(2),
            0xF0 if s.chr == 7 && s.g48 >= 6 => Some(1),
            0xF1 if s.chr == 7 && s.g48 != 0 => Some(2),
            _ => None,
        };
        if let Some(v) = v {
            self.me().b41 = v;
        }
        let s = self.s();
        if s.b41 == 0 {
            match s.next {
                0xC6 => self.me().b41 = 1,
                0xC7 => self.me().b41 = 2,
                _ => {}
            }
        }
    }

    /// A walk / crouch / jump action from the held direction (0x20DCC8's table, standing; `low`: the low stance's).
    fn by_direction(&self, low: bool) -> u16 {
        match (self.remap(self.held(1)) & 0xF0, low) {
            (0x50, _) => 0xB,
            (0x20, false) => 0x31,
            (0x20, true) => 0x32,
            (0x10, _) => 0xA,
            (0x40, _) => 1,
            (0x80, false) | (0xA0, false) => 2,
            (0x80, true) | (0xA0, true) => 0x12,
            (0x60, false) => 0x30,
            (0x60, true) => 1,
            (0x90, false) => 0xC,
            (0x90, true) => 0x13,
            _ => NONE,
        }
    }

    /// 0x20DCC8: the neutral chooser of a human player.
    fn neutral(&mut self) {
        let a = self.s().action;
        if self.s().ga0 != 0 {
            self.neutral_low(a);
        } else if self.press(1) & 0xF != 0 {
            let m = self.merged(1);
            match m & 0xF {
                n @ 1..=7 => self.set(0x13 + BY_BUTTONS[usize::from(n - 1)]),
                _ if m & 0x200 != 0 => self.step_or_set0(),
                _ => {}
            }
        } else if self.held(1) != 0 {
            if a == 0xC6 || a == 0xC7 {
                // (a match is queued twice: by the matcher, then here)
                self.set(0x12);
                if self.f.action == NONE {
                    let down = self.held(1) & 0x10 != 0;
                    let f = self.held(1) & 1 != 0;
                    self.f.action = match (a, down, f) {
                        (0xC6, true, true) => 0xC7,
                        (_, true, false) => 0xA,
                        (0xC6, false, true) | (_, true, true) => NONE,
                        (_, false, true) => 0xC6,
                        (_, false, false) => 0,
                    };
                }
                self.push_picked();
            } else {
                self.step_or_set0();
                if self.f.action == NONE {
                    if self.s().gbd0 == 0 {
                        let s = self.s();
                        if s.state != 0 || matches!(s.action, 0xC8 | 0xC9) {
                            self.set(0);
                        } else {
                            self.guard();
                            if self.f.action == NONE {
                                self.set(0);
                            }
                        }
                    }
                    if self.f.action == NONE && self.s().gbd0 == 0 {
                        if !matches!(self.s().action, 0xC8 | 0xC9) {
                            self.f.action = self.by_direction(false);
                        }
                        self.push_picked();
                    }
                }
            }
        } else if a == 0xC6 || a == 0xC7 {
            self.f.action = if a == 0xC6 { 0 } else { 0xA };
            self.push(self.f.action);
        }
        self.neutral_end();
    }

    /// 0x20E158..: the neutral chooser in the low stance ([64DCA0] set).
    fn neutral_low(&mut self, a: u16) {
        if self.press(1) & 0xF != 0 {
            if !matches!(self.s().action, 0xC8 | 0xC9) {
                self.set(3);
            }
            return;
        }
        if self.held(1) != 0 {
            if self.s().state == 0 {
                self.guard();
                if !matches!(a, 0xC6 | 0xC7) && self.f.action == NONE {
                    self.set(2);
                }
            } else {
                self.set(2);
            }
            if self.f.action != NONE {
                return;
            }
            if !matches!(a, 0xC6..=0xC9) {
                self.f.action = self.by_direction(true);
                self.push(self.f.action);
            }
        }
        if self.f.action != NONE || !matches!(a, 0xC6 | 0xC7) {
            return;
        }
        let f = self.held(1) & 1 != 0;
        let down = self.held(1) & 0x10 != 0;
        match (a, f, down) {
            (0xC6, false, _) => self.f.action = 0,
            (_, false, _) => self.f.action = 0xA,
            (0xC6, true, true) => self.f.action = 0xC9,
            (0xC7, true, false) => self.f.action = 0xC8,
            _ => {}
        }
        self.push_picked();
    }

    /// 0x20E418..: the neutral chooser's end: a free step that stopped, the queue pop, the guard flag.
    fn neutral_end(&mut self) {
        let s = self.s();
        if s.gbd0 == u32::MAX {
            self.me().gbd0 = 0;
            if s.count <= 0 && s.next == NONE {
                self.step_end();
            }
        }
        // shortcut: tag battles queue the tag 0xC3 here when the partner may come in (0x203C48); port with tag
        self.pop();
        self.guard_flag();
    }

    /// 0x20E660: back to neutral: an input buffered in the last 12 frames (7 after a guard) starts the next action.
    fn buffered(&mut self) {
        let s = self.s();
        let mut lim = 12;
        if matches!(s.action, 0xC8 | 0xC9) {
            lim = 7;
        } else if i32::from(s.g50) <= 12 && s.gd30 != 1 {
            lim = i32::from(s.g50);
        }
        {
            let m = self.me();
            m.gc68 = m.gc60;
            m.gc60 = m.gc58;
            m.gc58 = 0;
        }
        self.f.d92 = 1;
        self.f.c8a = 1;
        let ring = s.ring;
        let (idx, k) = ring.walk(2);
        let t4 = ring.at[idx].frames.wrapping_add(1).wrapping_sub(k as u16) as u8;
        self.f.d91 = t4;
        let mut found = 0;
        if lim >= i32::from(t4) {
            let mut i = idx;
            for _ in 0..WALK {
                if ring.at[i].new & 0xF0F != 0 {
                    found = 2;
                    let p = i.wrapping_sub(1) & 15;
                    if ring.at[p].frames == 1 && ring.at[p].new & 0xF0F != 0 {
                        self.f.d91 = self.f.d91.wrapping_add(1);
                    }
                    break;
                }
                i = i.wrapping_sub(1) & 15;
                self.f.d91 = self.f.d91.wrapping_add(ring.at[i].frames as u8);
                if lim < i32::from(self.f.d91) {
                    break;
                }
            }
        }
        if found == 0 {
            self.f.d91 = t4;
            if lim >= i32::from(t4) {
                let mut i = idx;
                for _ in 0..WALK {
                    if ring.at[i].new & 0xF0 != 0 {
                        found = 1;
                        break;
                    }
                    i = i.wrapping_sub(1) & 15;
                    self.f.d91 = self.f.d91.wrapping_add(ring.at[i].frames as u8);
                    if lim < i32::from(self.f.d91) {
                        break;
                    }
                }
            }
        }
        self.f.action = NONE;
        if found == 0 {
            return;
        }
        let back = i16::from(self.f.d91);
        if found == 2 {
            if self.s().ga0 != 0 {
                self.set(3);
            } else {
                let m = self.merged(back);
                match m & 0xF {
                    n @ 1..=7 => self.set(0x13 + BY_BUTTONS[usize::from(n - 1)]),
                    _ if m & 0x200 != 0 => self.step_or_set0(),
                    _ => {}
                }
            }
        } else if self.s().ga0 == 0 {
            self.step_or_set0();
            if self.f.action == NONE {
                if self.s().gbd0 == 0 {
                    self.set(0);
                }
                if self.f.action == NONE {
                    if self.s().gbd0 != 0 {
                        return;
                    }
                    self.f.action = match self.remap(self.held(back)) & 0xF0 {
                        0x20 => 0x31,
                        0x60 => 0x30,
                        _ => return,
                    };
                    self.push(self.f.action);
                }
            }
        } else {
            self.set(2);
            if self.f.action == NONE {
                if self.remap(self.held(back)) & 0xF0 == 0x20 {
                    self.f.action = 0x32;
                }
                if self.f.action == NONE {
                    return;
                }
                self.push(self.f.action);
            }
        }
        if self.f.action == NONE {
            return;
        }
        let a = self.f.action;
        let m = self.mode_of(a);
        self.me().gc58 = m;
        let s = self.s();
        let t3 = self.f.d91;
        let special = m != 0 || matches!(a, 3 | 4 | 0x10 | 0x11 | 0x1D..=0x24) || (a == 0xE2 && s.chr == 0xD) || (a == 0xED && s.chr == 7);
        let cancel = !special || ((0x30..0x40).contains(&a) && self.held(1) & 1 != 0) || (s.chr == 7 && s.action == 0x12 && (0x30..=0x31).contains(&a) && t3 >= 7);
        let mut t1 = a;
        if cancel {
            self.f.action = NONE;
            let m = self.me();
            if m.count > 0 {
                m.count -= 1;
                if let Some(q) = m.queue.get_mut(m.count as u8 as usize) {
                    *q = NONE;
                }
            }
            t1 = NONE;
        } else if matches!(s.gc58, 2 | 3 | 0xD) {
            self.me().gc40 = 1;
        }
        let d91 = self.f.d91;
        let m = self.me();
        m.g80 = t1;
        m.g98 = i16::from(d91);
        m.gc60 = m.gc58;
        if t3 != 2 {
            m.gc68 = m.gc58;
        }
    }

    /// 0x20F438: input mode 1 (rising?): +0x42 / +0x44 pick sets 7..10.
    fn mode1(&mut self) {
        let s = self.s();
        if s.b42 < 3 {
            if s.b42 == 0 {
                if self.press(1) != 0 {
                    self.step_or_set0();
                    if self.f.action == NONE {
                        self.set(7);
                    }
                }
            } else {
                match s.b44 {
                    0 => self.set(9),
                    1 => self.set(8),
                    2 => self.set(0xA),
                    _ => {}
                }
            }
        }
        self.pop();
    }

    /// 0x20F980: input mode 8: every new input entry speeds +0x10 up by [64AA18] (to 2.0), else it slows by [64AA1C]
    /// (to 1.0).
    fn mash(&mut self) {
        if self.s().b5a == 1 {
            self.me().gdd0 = 1.0;
        }
        if self.f.e452 == 0 {
            let s = self.s();
            let m = self.me();
            if s.ring.at[usize::from(s.ring.newest & 15)].frames == 1 {
                m.gdd0 += 0.03;
                if 2.0 < m.gdd0 {
                    m.gdd0 = 2.0;
                }
            } else {
                m.gdd0 -= 0.01;
                if m.gdd0 < 1.0 {
                    m.gdd0 = 1.0;
                }
            }
        }
        let m = self.me();
        m.f10 = m.gdd0;
    }

    /// 0x20F7F0: input mode 0xD in actions 0x40..0x67 (0x2033A0's groups other than 2): a button after state 0xC
    /// picks set 0xF.
    fn mode_d(&mut self) {
        let a = self.s().action;
        let group = match a {
            0x40..=0x47 => 0,
            0x48..=0x4F => 1,
            0x50..=0x57 => 2,
            0x58..=0x5F => 3,
            0x60..=0x67 => 4,
            _ => 0xFF,
        };
        if group == 0xFF || group == 2 || self.s().gd78 != 0xC || self.press(1) & 0xF == 0 {
            return;
        }
        self.me().next = NONE;
        self.set(0xF);
    }

    /// 0x20F508: input mode 0xC (down). Going down sets the timer (0x202BF8); while [64DCC8] is 0 it runs out
    /// (0x20F878, taps speed it up) and opens the wake-ups ([64DCC8] 1 for [64DCC0] = 20 frames, not while the foe's
    /// [64FC00] is 1); then a button picks sets 0xB..0xE by +0x35 / +0x37, or with the held direction a wake-up
    /// (0x2032E8), and when [64DCC0] runs out the newest entry's direction picks one.
    fn down(&mut self) {
        let s = self.s();
        if s.state != s.gd30 {
            down_timer(self.f, self.d, self.side);
            let m = self.me();
            (m.gf8, m.gc00) = (0, 180);
        }
        match self.s().gcc8 {
            0 => {
                self.down_count();
                if self.s().gcb8 <= 0 && self.f.sides[self.side ^ 1].fc00 != 1 {
                    let m = self.me();
                    (m.gcc8, m.gcc0) = (1, 20);
                }
            }
            1 => {
                if self.press(1) != 0 {
                    let s = self.s();
                    self.set(match (s.b35 != 0, s.b37 != 0) {
                        (false, false) => 0xB,
                        (false, true) => 0xC,
                        (true, false) => 0xD,
                        (true, true) => 0xE,
                    });
                }
                self.pop();
                if self.f.action != NONE {
                    return;
                }
                let b = self.press(1) & 0xF;
                if b != 0 {
                    let d = self.wake_dir(self.held(1));
                    let dir = if b & 1 == 0 {
                        if d & 0x40 != 0 {
                            1
                        } else {
                            d >> 7 << 1
                        }
                    } else if d & 0x40 != 0 {
                        1
                    } else if d & 0x80 != 0 {
                        2
                    } else if d & 0x20 != 0 {
                        4
                    } else if d & 0x10 != 0 {
                        3
                    } else {
                        0
                    };
                    let a = self.wake_up(dir);
                    self.me().next = a;
                    return;
                }
                if self.f.e452 == 0 {
                    let m = self.me();
                    m.gcc0 = m.gcc0.wrapping_sub(1);
                }
                if self.s().gcc0 < 0 {
                    // 0x20F770: the newest entry's direction
                    let r = self.s().ring;
                    let d = self.wake_dir(r.at[usize::from(r.newest & 15)].new);
                    let a = self.wake_up(if d & 0x40 != 0 { 1 } else { d >> 7 << 1 });
                    self.me().next = a;
                }
            }
            _ => {}
        }
    }

    /// The direction nibble of `v`, forward / back swapped when [64E45A] is not this side.
    fn wake_dir(&self, v: u16) -> u16 {
        let d = v & 0xF0;
        if self.f.e45a == self.side as u8 {
            d
        } else {
            d & 0x3F | (d & 0x80) >> 1 | (d & 0x40) << 1
        }
    }

    /// 0x20F878: a frame of the down timer [64DCB8]; [64DBF8] counts the input changes (each takes 4 frames off),
    /// [64DC00] (180) ends it.
    fn down_count(&mut self) {
        let e452 = self.f.e452;
        let r = self.s().ring;
        let m = self.me();
        if e452 == 0 {
            m.gcb8 = m.gcb8.wrapping_sub(1);
        }
        if m.gf8 & i32::from(m.gcb8) == 0 {
            m.gcb8 = 1;
            if e452 == 0 {
                m.gc00 = m.gc00.wrapping_sub(1);
            }
            if m.gc00 == 0 {
                m.gcb8 = 0;
            }
        }
        if r.at[usize::from(r.newest & 15)].frames == 1 {
            m.gcb8 = m.gcb8.wrapping_sub(4);
            m.gf8 = m.gf8.wrapping_add(1);
        }
        if m.gcb8 < 0 {
            m.gcb8 = 0;
        }
    }

    fn wake_up(&self, dir: u16) -> u16 {
        wake_up(self.f, self.c, self.side, dir)
    }

    /// 0x203408: the foe's move +0x50 is in its character's list 0x3B52D8.
    fn foe_move_listed(&self) -> bool {
        let foe = self.f.sides[self.side ^ 1];
        self.c.foe_moves.get(usize::from(foe.chr)).is_some_and(|l| l.contains(&foe.b50))
    }

    /// 0x20F1F8: a button tapped twice within [5B1A10] frames while down sets +0x5B (| 0x80: the roll's direction).
    fn taps(&mut self) {
        let s = self.s();
        let mut t4 = i32::from(self.f.x5b1a10);
        if s.g48 == 1 {
            if i32::from(s.g50) + 1 < t4 {
                t4 = i32::from((s.g50 as u8).wrapping_add(1));
            }
        } else if i32::from(s.g48) < t4 {
            t4 = i32::from(s.g48 as u8);
        }
        self.me().b5b = 0;
        let r = s.ring;
        let mut t1 = usize::from(r.newest & 15);
        let mut a2 = t1.wrapping_sub(1) & 15;
        let mut a1 = r.at[t1].frames as i16;
        for _ in 0..WALK {
            if t4 < i32::from(a1) {
                break;
            }
            let v = if r.at[a2].frames == 1 && i32::from(a1) < t4 {
                a1 = (a1 as u16).wrapping_add(r.at[a2].frames) as i16;
                let v = r.at[t1].new | r.at[a2].new;
                a2 = a2.wrapping_sub(1) & 15;
                v
            } else {
                r.at[t1].new
            };
            if v & 0xF0F != 0 {
                if self.s().b5b == 1 {
                    self.me().b5b = 0;
                    break;
                }
                self.me().b5b = 1;
            }
            t1 = a2;
            a2 = a2.wrapping_sub(1) & 15;
            a1 = (a1 as u16).wrapping_add(r.at[t1].frames) as i16;
        }
        if self.s().b5b != 1 {
            return;
        }
        let s = self.s();
        let a0 = if s.state == 0xA || s.gd30 == 0xA || s.state == 0xB || s.gd30 == 0xB || self.foe_move_listed() {
            2
        } else {
            let mut h = self.held(1) & 0xF0;
            if usize::from(self.f.e45a) != self.side {
                h = h & 0x3F | (h & 0x80) >> 1 | (h & 0x40) << 1;
            }
            if h & 0x80 != 0 {
                2
            } else if h & 0x20 != 0 {
                4
            } else {
                3
            }
        };
        self.me().b5b = a0 | 0x80;
    }

    /// 0x20F140: actions 0x23B / 0x23C: up or down picks 0xCA..0xCD (0x2032A8).
    fn sway(&mut self) {
        let turned = self.turned();
        if self.s().next != NONE {
            return;
        }
        let h = self.held(1) & 0xF0;
        let up = if turned { 4 } else { 3 };
        let k = if h & 0x20 != 0 {
            up
        } else if h & 0x10 != 0 {
            7 - up
        } else {
            return;
        };
        let a = self.s().action;
        self.me().next = match (a == 0x23C, k == 4) {
            (true, true) => 0xCD,
            (true, false) => 0xCC,
            (false, true) => 0xCB,
            (false, false) => 0xCA,
        };
    }

    /// Input modes 2, 3, 0xE (0x20D2DC): a button picks sets 0x1A..0x20, else set 4.
    fn mode2(&mut self) {
        let s = self.s();
        if s.gc40 != 1 {
            if self.merged(1) & 0xF == 7 {
                self.set(0x20);
            }
            return;
        }
        let go = if s.gc58 == s.gc60 && s.gc58 == s.gc68 { true } else { (2..=3).contains(&s.gc68) };
        if !go {
            return;
        }
        if self.press(1) & 0xF == 0 || self.press(2) & 0xF != 0 {
            self.set(4);
            return;
        }
        let n = self.merged(1) & 0xF;
        if (1..=7).contains(&n) {
            self.set(0x1A + BY_BUTTONS[usize::from(n - 1)]);
            if n == 1 && self.f.action == NONE {
                let m = self.me();
                m.gc40 = 0;
                m.gc38 = 0;
            }
        }
    }

    /// Input modes 4 / 6 (0x20D500): a button within the 15-frame window [64DD80] picks set 5 / 6.
    fn mode46(&mut self, set: u16) {
        let s = self.s();
        if s.gc58 != s.gc60 || s.gc58 != s.gc68 || self.press(1) & 0xF == 0 || s.gc38 != 1 || s.next != NONE {
            return;
        }
        self.window(|c| c.set(set));
    }

    /// The window test of modes 4, 6, 0xA, 0xB: [64DD80] running and the action's frame [64DC48] before
    /// [64DD98] + 20 holds the input back ([64DDA0] = 1, the window to 15); else `pick`, and none: the same.
    fn window(&mut self, pick: impl FnOnce(&mut Self)) -> bool {
        let s = self.s();
        if s.gd80 > 0 && i32::from(s.g48) < i32::from(s.gd98) + 0x14 {
            let m = self.me();
            m.gda0 = 1;
            if m.gd80 < 0xF {
                m.gd80 = 0xF;
            }
            return true;
        }
        pick(self);
        if self.f.action == NONE {
            let m = self.me();
            m.gda0 = 1;
            m.gd80 = 0xF;
        }
        false
    }

    /// Input modes 0xA / 0xB (0x20D7E4): a button picks the foe's set 0x10 (a reversal?), then down / roll taps.
    fn mode_ab(&mut self) {
        let s = self.s();
        if s.action == 0x7F {
            if self.press(1) & 0xF != 0 {
                self.foe_set(0x10);
            }
        } else if self.merged(1) & 0xF != 0 && s.gc38 == 1 && s.next == NONE && self.window(|c| c.foe_set(0x10)) {
            self.foe_set(0x10);
        }
        self.pop();
        self.down_taps();
    }

    /// 0x20D8F8..: down (+0x4B == 1, [64DD70] != 1) taps; actions 0x23B / 0x23C sway.
    fn down_taps(&mut self) {
        let s = self.s();
        if s.b4b == 1 && s.gd70 != 1 {
            self.taps();
        } else if (0x23B..=0x23C).contains(&s.action) {
            self.sway();
        }
    }
}

/// 0x20CEF0: the chooser for side `side` of `f`, with both sides' fighter tables `d` (by side) and the common ones.
pub fn choose(f: &mut Fight, d: [&Fighter; 2], c: &Common, side: usize) {
    let mut ch = Ch { f, d, c, side: side & 1 };
    ch.run_chooser();
}

impl Ch<'_> {
    fn run_chooser(&mut self) {
        self.me().b41 = 0;
        self.f.dbf4 = i32::from(self.s().b62);
        let s = self.s();
        if s.state != s.gd30 && ((7..=12).contains(&s.state) || s.state == 15 || s.state == 0) {
            self.clear();
            self.me().next = NONE;
        }
        // the free step's state [64DBD0]: 1 while L is held in it, -1 when it ends, 0 out of it
        let s = self.s();
        if s.gbd0 != 0 && (s.state != 0 || s.action < 0x15 || s.action >= 0x30) {
            self.me().gbd0 = 0;
        } else {
            if s.gbd0 == 1 && self.held(1) & 0x201 == 0 {
                self.me().gbd0 = u32::MAX;
            } else if s.gbd0 == 0 && (0x15..0x1D).contains(&s.action) {
                self.me().gbd0 = 1;
            }
        }
        let s = self.s();
        if (s.count <= 0 && s.next == NONE) || (s.gc58 == 0 && s.state != 0) {
            self.me().gc58 = s.state;
        }
        let s = self.s();
        let c8c9 = matches!(s.action, 0xC8 | 0xC9);
        if (s.gc58 != s.gc60 && s.gc58 == 0 && !c8c9) || (c8c9 && s.g48 == 8 && s.ga0 == 0) {
            self.f.c84 = 1;
            self.me().g80 = NONE;
            if s.b62 == 0xFF {
                self.buffered();
                if matches!(self.s().next, 0xC6..=0xC9) {
                    self.me().next = NONE;
                }
            }
            // shortcut: the CPU's 0x20ED18 (+0x62 != 0xFF) is not ported yet
            self.pop();
            self.f.action = NONE;
        }
        self.f.c8a = 0;
        self.f.d92 = 0;
        match self.s().gc58 {
            0 => self.mode0(),
            1 => {
                if self.f.c84 == 1 {
                    self.step_or_set0();
                    if self.f.action == NONE {
                        self.set(7);
                    }
                    self.pop();
                } else if self.s().next == NONE {
                    self.mode1();
                }
            }
            2 | 3 | 0xE => {
                self.mode2();
                // shortcut: tag battles queue the tag 0xC3 here (0x20D464..); port with tag
                self.pop();
            }
            4 => {
                self.mode46(5);
                self.pop();
            }
            6 => {
                self.mode46(6);
                self.pop();
            }
            5 | 0x10 => self.pop(),
            7 => {
                if self.s().b48 == 1 {
                    self.neutral();
                } else {
                    self.guard_flag();
                }
            }
            8 => {
                self.set(1);
                self.pop();
                self.mash();
            }
            9 => {
                if self.s().b48 == 1 {
                    self.neutral();
                } else {
                    self.down_taps();
                }
            }
            0xA | 0xB => self.mode_ab(),
            0xC => self.down(),
            0xD => {
                if self.s().gc40 == 1 {
                    let a = self.s().action;
                    if (0x40..0x68).contains(&a) {
                        self.mode_d();
                    } else {
                        self.set(0x11);
                    }
                    self.pop();
                } else {
                    self.pop();
                }
            }
            0xF => {
                let s = self.s();
                if s.state != s.gd30 {
                    self.me().gcd0 = self.f.sides[self.side ^ 1].action as u8;
                }
            }
            _ => {}
        }
        self.f.c84 = 0;
        if self.f.e4e1 != 0 {
            return;
        }
        let next = self.s().next;
        if next == NONE || self.keeps(next) || self.keeps_mine(next) {
            return;
        }
        // a queued action other than a movement is dropped for the movement the held direction gives
        self.f.action = NONE;
        self.clear();
        self.guard();
        if self.f.action == NONE {
            let dir = self.held(1) & 0xF0;
            let s = self.s();
            if s.state == 0 && dir != 0 && s.b62 == 0xFF && !matches!(s.action, 0xC6..=0xC9) {
                self.f.action = self.by_direction(s.ga0 != 0);
            }
        }
        if !self.keeps(self.f.action) {
            self.f.action = NONE;
        }
        let a = self.f.action;
        self.me().next = a;
    }

    /// Input mode 0 (0x20D1C4): the neutral chooser, then the picked action's input mode.
    fn mode0(&mut self) {
        let s = self.s();
        if s.b62 != 0xFF {
            // shortcut: the CPU's neutral 0x20E528 is not ported yet
        } else if !matches!(s.action, 0xC8 | 0xC9) {
            self.neutral();
        } else if s.ga0 == 0 && s.g48 >= 8 {
            self.neutral();
            if matches!(self.s().next, 0xC6..=0xC9) {
                self.me().next = NONE;
            }
        }
        let a = self.f.action;
        if a == NONE {
            return;
        }
        let m = self.mode_of(a);
        self.me().gc58 = m;
        if self.f.c84 != 1 || m == 0 || self.s().count <= 0 {
            return;
        }
        self.me().next = NONE;
        self.pop();
    }
}

/// 0x202BF8: the down timer [64DCB8] of `side` by the state before ([64DD30]): 9 +0x26 - 14 (at least 1; + 60 when
/// [64FB90] is 1); 10 / 11 +0x26 + the foe's [29] for the action before; 15 the foe's [26] for its throw; else my
/// [25] for the action before. Run out already: the wake-ups open.
pub(super) fn down_timer(f: &mut Fight, d: [&Fighter; 2], side: usize) {
    let s = f.sides[side];
    let find = |l: &[(u16, u16)], k: u16| l.iter().find(|p| p.0 == k).map_or(0, |p| p.1);
    let (mine, foe) = (d[side], d[side ^ 1]);
    let t = match s.gd30 {
        9 => {
            let mut t = s.b26.wrapping_sub(14);
            if t as i16 <= 0 {
                t = 1;
            }
            if s.fb90 == 1 {
                t = t.wrapping_add(60);
            }
            t
        }
        10 | 11 => s.b26.wrapping_add(find(&foe.down_time_foe, s.gd40)),
        15 => find(&foe.down_time_thrown, u16::from(s.gcd0)),
        _ => find(&mine.down_time, s.gd40),
    };
    let m = &mut f.sides[side];
    m.gcb8 = t as i16;
    if m.gcb8 <= 0 {
        (m.gcc8, m.gcc0) = (1, 20);
    } else {
        m.gcc8 = 0;
    }
}

/// 0x2032E8: the wake-up action for direction `dir` (0 none, 1 forward, 2 back, 3 down, 4 up; 3 / 4 swap when
/// turned) by +0x35 and +0x37 (0x3B5280).
pub(super) fn wake_up(f: &Fight, c: &Common, side: usize, dir: u16) -> u16 {
    let s = &f.sides[side];
    let t = if f.ef60 != 0 || f.db90 != 0 { 0 } else { f.e45a ^ side as u8 };
    let mut dir = usize::from(dir & 0xFF);
    if i32::from(s.b3a) ^ i32::from(t) == 1 {
        dir = match dir {
            4 => 3,
            3 => 4,
            d => d,
        };
    }
    let mut b37 = usize::from(s.b37);
    if (2..=3).contains(&b37) && s.b3a == 1 {
        b37 ^= 1;
    }
    c.wake_ups.get(dir * 8 + usize::from(s.b35) * 4 + b37).copied().unwrap_or(0)
}
