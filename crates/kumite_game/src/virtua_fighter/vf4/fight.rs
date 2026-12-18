//! One Virtua Fighter 4 fight, a 60 Hz step at a time: two fighters driven by their pads through their own CTRL
//! scripts, their motions' root motion and air timing, the hit routine (0x144678: guard, counter and minor counter,
//! stun, knockback, launches, juggle scaling, K.O.), the 26 body spheres per fighter (0x11993c: swept contacts, body
//! push, the 8 m leash, fences, ring-out) and the round flow. Ported from vf4conv's gallery (fight.js,
//! fight_rules.js, fight_collision.js), which follows the decompiled routines named; their [G] guesses are marked
//! here too. Addresses are SLUS_203.23's (VF4) unless said; Evolution's tables are read from the pack.

use crate::virtua_fighter::vf4;
mod alignment;
mod crossover;
mod gaze;
mod recovery;

use super::ctrl::{self, Request, Script, Vm};
use super::data::{Common, Fighter as Data, Motion, Move};
use glam::{Mat4, Vec3, Vec4};
use libm::{acosf, atan2f, cosf, sinf, sqrtf};
use ok_vf4_converter::rig;

pub const FPS: i32 = 60;
/// energy option table 161..401, default index -> 201 [V table, G default]
pub const MAX_HP: i32 = 201;
/// metres between the fighters at the round's start (PCSX2 training: x -1 and +1)
pub const START_GAP: f32 = 2.0;
const ROUND_TIME: i32 = 30;
const WINS: u32 = 2;
const TAU: f32 = core::f32::consts::TAU;
const PI: f32 = core::f32::consts::PI;

/// Pad bits as the game stores them (CMTR demos): G 1, P 2, K 4, forward 0x10, back 0x20, down 0x40, up 0x80.
pub mod pad {
    pub const G: u32 = 1;
    pub const P: u32 = 2;
    pub const K: u32 = 4;
    pub const F: u32 = 0x10;
    pub const B: u32 = 0x20;
    pub const D: u32 = 0x40;
    pub const U: u32 = 0x80;
}

/// A player's pad as on the screen (left / right, not toward / away).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub g: bool,
    pub p: bool,
    pub k: bool,
}

// reaction groups in each table (0x145d90)
const GUARD: usize = 0;
const CRUSH: usize = 2;
const NORMAL: usize = 6;
const COUNTER: usize = 8;
const DOWN: usize = 12;
const DOWN_CH: usize = 14;
const PRONE: usize = 16;
const AIR: usize = 17;
const KO: usize = 18;
const KO2: usize = 19;
/// guard stun per hit level (0x4e3fa0)
const GT: [[i32; 2]; 14] = [[0, 0], [4, 4], [6, 4], [10, 8], [6, 4], [10, 8], [10, 10], [4, 4], [0, 0], [0, 0], [0, 0], [10, 8], [10, 8], [10, 8]];
/// knockdown reaction fix-ups (0x4f4e68): VFX_TD_NORMAL by stance / height
const TD_SET: [&str; 4] = ["VFX_TD_NORMAL", "VFX_SD_NORMAL", "VFX_AIR_DOWN_UT", "VFX_AD_NORMAL_R"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Stand,
    Crouch,
    Walk,
    Guard,
    Move,
    Attack,
    Throw,
    Hitstun,
    Blockstun,
    Falling,
    Landed,
    Down,
    Rising,
    Thrown,
    Escape,
    Ko,
    Win,
}

impl State {
    /// free to act: stance, walking, crouching, guarding
    pub fn free(self) -> bool {
        matches!(self, State::Stand | State::Crouch | State::Walk | State::Guard)
    }
}

/// What happens when a motion that does not loop ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    None,
    /// back to the stance after an attack, a move, a crouch change
    Recover,
    /// a hit reaction ends: lie down when knocked down
    Fall,
    /// a rise ends
    Stance,
}

/// The motion playing.
#[derive(Clone, Debug)]
pub struct Mot {
    pub name: String,
    /// its frame (fractional in the air's timing)
    pub f: f32,
    pub len: i32,
    looped: bool,
    end: End,
    root_prev: [f32; 3],
    /// played in the other stance (F+0x306 & 0x10: `mot_calc_mirror`)
    pub mirror: bool,
    /// the frames after a motion change, blended from the pose before it
    blend: Option<Blend>,
}

/// The fence side a place is toward (+x, -x, +z, -z), the ring centred on the origin.
fn fence_side(p: Vec3) -> usize {
    if p.x.abs() >= p.z.abs() {
        usize::from(p.x < 0.0)
    } else {
        2 + usize::from(p.z < 0.0)
    }
}

/// The breakable fence's segment at `p`: 24 of 2 m, six a side from -6 m along it (PCSX2 vf4conv10 on ROME:
/// `fence_break_no` 0x737968 8 for z -2..0 and 9 for 0..2 on the +x side; `efc_fence_ctrl_sub_simple` 0x278760 walks 24;
/// the numbers here are this engine's own, not the PS2's order of the sides).
fn fence_segment(p: Vec3) -> usize {
    let side = fence_side(p);
    let along = if side < 2 { p.z } else { p.x };
    side * 6 + (((along + 6.0) / 2.0).floor() as i32).clamp(0, 5) as usize
}

/// The ring-out table's entry (PCSX2 vf4conv9 on NOH: Aoi standing, facing away from the edge, plays entry 1; knocked
/// down facing away, entry 5): standing 0 / 1 facing the edge / away; down 4 / 5 face up with the feet / the head to the
/// edge, 6 / 7 face down head / feet (the face-down pair by the tables' names).
fn ringout_entry(down: bool, face_down: bool, facing: bool) -> usize {
    match (down, face_down, facing) {
        (false, _, true) => 0,
        (false, _, false) => 1,
        (true, false, true) => 4,
        (true, false, false) => 5,
        (true, true, false) => 6,
        (true, true, true) => 7,
    }
}

/// Evolution's frame smoothing at a motion change (`smooth_before_init` 0x2aac10: F+0x392 | 5, F+0x3bc = 0,
/// F+0x3c4 = the frames): every node's matrix moves from the pose shown before the change to the motion's own by `w`,
/// which `mot_calc_ctrl` 0x2ac330 raises by 1 / frames each frame before the pose is made.
#[derive(Clone, Debug)]
struct Blend {
    w: f32,
    frames: f32,
    /// Saved horizontal hips on the new anchor: where the blended root starts
    /// (`mot_calc_smooth_loop` also blends translation, F+0x392 & 1).
    root0: [f32; 3],
    /// the nodes shown before the change, moved onto the new motion's anchor
    from: Box<[Mat4; 47]>,
}

impl Blend {
    /// Horizontal displacement follows the same blended hips as the pose.
    /// The saved standing offset can differ from the new anchor's root.
    fn sync_root(&mut self) {
        self.root0[0] = self.from[1].w_axis.x;
        self.root0[2] = self.from[1].w_axis.z;
    }
}

/// One node's smoothing (`mhara_fsmooth_on` 0x2aaa20, `rotate_smooth_mat` 0x2aad20): the matrix's first two rows and
/// its place by `w` from the saved one's, the rows made orthonormal again (a, then (a x b) x a, a x b).
fn smooth_node(saved: &Mat4, cur: &Mat4, w: f32) -> Mat4 {
    let row = |m: &Mat4, r: usize| Vec3::new(m.x_axis[r], m.y_axis[r], m.z_axis[r]);
    let unit = |v: Vec3| {
        let l = sqrtf(v.dot(v));
        if l > 1.192_092_9e-7 {
            v / l
        } else {
            v
        }
    };
    let a = unit(row(cur, 0) * w + row(saved, 0) * (1.0 - w));
    let c = a.cross(row(cur, 1) * w + row(saved, 1) * (1.0 - w));
    let (b, c) = (unit(c.cross(a)), unit(c));
    let t = cur.w_axis.truncate() * w + saved.w_axis.truncate() * (1.0 - w);
    Mat4::from_cols(Vec4::new(a.x, b.x, c.x, 0.0), Vec4::new(a.y, b.y, c.y, 0.0), Vec4::new(a.z, b.z, c.z, 0.0), t.extend(1.0))
}

#[derive(Clone, Copy, Debug)]
enum BranchFollow {
    Clear,
    Save(u32),
}

/// A fighter's state.
#[derive(Clone, Debug)]
pub struct Fighter {
    pub side: usize,
    pub pos: Vec3,
    pub yaw: f32,
    /// Per-frame joint displacement from airborne body collision. The
    /// original does not add its Y component to the ballistic anchor.
    collision_y: f32,
    separation_remainder: Vec3,
    vel: Vec3,
    ex: f32,
    pub air: bool,
    jump_phase: Option<u8>,
    jump_flags: u8,
    jump_attack: Option<(String, bool)>,
    movement_target: Option<(Vec3, i32, bool)>,
    target_flight: bool,
    motion_entry_facing: f32,
    gmul: f32,
    launch: Option<Vec3>,
    launch_min: f32,
    juggle: i32,
    /// F+0x242: hits in the combo taken (1 a ground hit, +1 each juggle hit)
    pub combo: i32,
    /// Damage in the current combo (Evolution F+0x244), independent of health.
    pub combo_damage: i32,
    /// Damage received since the round started, including Training's nonlethal hits.
    pub damage_taken: u64,
    pub hp: i32,
    pub wins: u32,
    pub mot: Mot,
    pub face: vf4::face::Face,
    gaze: gaze::Gaze,
    secondary: vf4::secondary::State,
    /// the motion nodes shown last frame (character space) and its root: a motion change blends from them
    shown: Option<Box<([Mat4; 47], [f32; 3])>>,
    /// the stance the next motion is played in (F+0x306 & 8: Brad starts in it, `rob_open` 0x20f694; a motion's
    /// timeline type 6, `pp_mirror`, turns it over; `set_motion_main` 0x200490 plays the next motion by it)
    pub stance: bool,
    /// F+0x53c: special stance, independent of mirrored lead leg.
    pub style: usize,
    /// Shun's drink resource, F+0x17e, capped at 40 by pp_drink.
    pub drinks: u8,
    /// F+0x17f: number of actions in the current grapple.
    pub rotation_counter: i8,
    /// F+0x114 result bits needed by conditional drink-loss events.
    attack_result: u32,
    contact_age: u16,
    pub state: State,
    pub pad: u32,
    pub crouch: bool,
    guarding: bool,
    /// the lock (F+0x12): frames until a reaction frees the fighter
    pub stun: i32,
    hit_done: bool,
    /// F+0x20 & 0x4000: its attack connected this frame or the last (PCSX2: Akira's jab and K, two frames each)
    struck: i32,
    throw_hit: bool,
    pub back_turned: bool,
    target: Option<f32>,
    knock: i32,
    wall_hit: bool,
    /// F+0x24 bit 29: the first fence-break rebound cannot ring out.
    break_rebound: bool,
    /// knocked down by an attack whose type 3 flags have 0x2000_0000: breaks a fence it meets
    breaks: bool,
    last_dmg: i32,
    pub out: bool,
    recent: Vec<String>,
    down_t: i32,
    /// Natural recovery after a self-down attack: remaining neutral wait
    /// after its authored stun has expired (act_rc_rise, phase 3).
    down_wait: Option<u16>,
    down_after_landing: Option<String>,
    /// landed this frame: the motion jumps to its landing frame on the next (PCSX2: Brad's VFX_TD_NORMAL shows 47 on
    /// the landing frame, 63 on the next)
    landed: bool,
    vm: Vm,
    pub move_memory: vf4::command::MoveMemory,
    motion_started: bool,
    resistance_used_at: Option<i32>,
    /// Temporary attacker playback rate after a resisted hit.
    resistance_slow: Option<(u8, f32)>,
    alignment: alignment::Alignment,
    /// pp_chk_nage schedules a paired request for the following update.
    pending_throw: Option<(String, u32, u32)>,
    request: Option<(String, bool, Option<u8>)>,
    locomotion: Option<u8>,
    /// a branch record's request held to its frame (op 16 in list mode): the motion it belongs to, the word, the frame
    branch: Option<(String, u32, i32, Option<BranchFollow>)>,
    /// the body spheres' centres (this frame, last frame) and radii; the live attack's sphere mask, the contacts
    cur: [Vec3; 26],
    prev: [Vec3; 26],
    /// the live attack's spheres at the counter's pose: they sweep from `cur` to these
    acur: [Vec3; 26],
    r: [f32; 26],
    atk: u32,
    contact: u32,
    fresh: bool,
    pub flash: i32,
    /// the reactions' damage trail of the HUD
    pub hp_trail: f32,
    /// the attack's recovery end as its result set it (type 4 @0x10 / 12 / 14), else the type 1 record's
    recovery: Option<i32>,
    /// the attack's damage as set at its start (setup type 11's, by distance; else the type 3 record's)
    damage: Option<i32>,
    /// A throw's anchor slide, alignment end and receiver heading.
    slide: Option<(Vec3, i32, f32)>,
    /// Base throw damage waiting for the victim animation's impact frame.
    throw_damage: Option<(i32, i32)>,
    throw_extra_damage: i32,
    authored_down_count: bool,
    /// smd_nagerare initializes the restricted-escape counter to one.
    escape_attempts: u8,
    /// Preserve a paired escape's facing until its next voluntary motion.
    escape_exit_turn: Option<f32>,
    /// an attack caught (`rcc_kaeshi_check` 0x1f72e0): the catch's bits (F+0x280), the reversal the attack forces
    /// (F+0x284), half its damage (`decide_en_command` 0x20c314's F+0x170)
    caught: Option<(u32, u32, i32)>,
    /// Deflections queue their reaction/paired request for the next update.
    deflected: Option<u32>,
}

/// The phase of the round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Fight,
    Ko,
    Over,
}

/// One enabled vertical collision polygon from ST_*_COL.BIN.
#[derive(Clone, Debug)]
struct Wall {
    normal: Vec3,
    d: f32,
    min: Vec3,
    max: Vec3,
    segment: usize,
    breakable: bool,
}

impl Wall {
    fn push(&self, centre: Vec3, previous: Vec3, radius: f32) -> Vec3 {
        let distance = centre.dot(self.normal) - self.d;
        // One-sided polygons: never pull a body back through a fence after
        // it has passed it. Include a swept crossing from the inside.
        if distance >= radius || (distance < -radius && previous.dot(self.normal) < self.d) {
            return Vec3::ZERO;
        }
        let projected = centre - self.normal * distance;
        let edge = projected - projected.clamp(self.min, self.max);
        let remaining = radius * radius - edge.length_squared();
        if remaining <= 0.0 {
            return Vec3::ZERO;
        }
        self.normal * (sqrtf(remaining) - distance).max(0.0)
    }
}

/// The stage as the fight sees it (collision.json's stage_collision summary).
#[derive(Clone, Debug, Default)]
pub struct Stage {
    pub floor_y: f32,
    /// the ring floor's square (x0, x1, z0, z1)
    pub ring: Option<[f32; 4]>,
    pub walled: bool,
    pub wall: f32,
    walls: Vec<Wall>,
    /// Ground below the ring, used after a ring-out.
    pub out_floor_y: f32,
    /// pp_fall correction for the stage's height below the ring.
    fall_shift: f32,
    /// its fence breaks (stages.json ring kind `breakable_fence`: ROME)
    pub breakable: bool,
    /// ring-out motions: front, back, ..., down (ringout_motion_tables' main)
    pub ringout: Vec<String>,
}

impl Stage {
    /// rcc_calc_stage_coli_ (0x202f58): four 20 m rays from the hips.
    /// Keep the nearest polygon even after it breaks, then report no active
    /// wall, as the original does for a disabled collision polygon.
    fn wall_probes(&self, origin: Vec3, yaw: f32, broken: &[bool; 24]) -> [ctrl::WallProbe; 4] {
        std::array::from_fn(|ray| {
            let direction = forward(yaw - ray as f32 * PI / 2.0);
            let mut nearest = None;
            let mut distance = 20.0;
            for wall in &self.walls {
                let into = -direction.dot(wall.normal);
                let side = origin.dot(wall.normal) - wall.d;
                if into <= 0.0 || side < 0.0 {
                    continue;
                }
                let d = side / into;
                if d >= distance {
                    continue;
                }
                let point = origin + direction * d;
                if (point - point.clamp(wall.min, wall.max)).length_squared() > 0.000_001 {
                    continue;
                }
                distance = d;
                nearest = Some((wall, into));
            }
            match nearest {
                Some((wall, into)) if !broken[wall.segment] => ctrl::WallProbe { distance, angle: (acosf(into.clamp(-1.0, 1.0)) / TAU * 65536.0).round() as i16 },
                _ => ctrl::WallProbe::default(),
            }
        })
    }

    /// The stage `code` (ARE, NYC, ...) of collision.json, its floor at `floor_y`.
    pub fn new(common: &Common, code: &str, floor_y: f32) -> Self {
        let c = &common.collision;
        let s = &c["stage_collision"][code]["summary"];
        let ring = s["ring_floor"]["x"][0]
            .as_f64()
            .map(|_| [&s["ring_floor"]["x"][0], &s["ring_floor"]["x"][1], &s["ring_floor"]["z"][0], &s["ring_floor"]["z"][1]].map(|v| v.as_f64().unwrap_or(0.0) as f32));
        let alias = match code {
            "ROM" => "ROME",
            "SUI" => "AQUARIUM",
            "GDN" => "GARDEN",
            c => c,
        };
        let stage_record = c["stages"].as_array().and_then(|l| l.iter().find(|x| x["name"].as_str().is_some_and(|n| n.starts_with(alias))));
        let table = stage_record.and_then(|st| c["ringout_motion_tables"].as_array()?.iter().find(|t| t["va"] == st["ringout_table"]));
        let ringout = table.and_then(|t| t["main"].as_array()).map(|m| m.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect()).unwrap_or_default();
        let walls = c["stage_collision"][code]["polys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let flags = u32::from_str_radix(p["flags"].as_str()?.trim_start_matches("0x"), 16).ok()?;
                if flags & 0x200 == 0 || p["state"].as_u64()? != 0 || p["pitch"].as_i64()? != 16384 {
                    return None;
                }
                let vector = |v: &serde_json::Value| -> Option<Vec3> { Some(Vec3::new(v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32)) };
                let vertices: Vec<Vec3> = p["verts"].as_array()?.iter().filter_map(vector).collect();
                let first = *vertices.first()?;
                let min = vertices.iter().copied().fold(first, Vec3::min);
                let max = vertices.iter().copied().fold(first, Vec3::max);
                Some(Wall { normal: vector(&p["normal"])?, d: p["d"].as_f64()? as f32, min, max, segment: fence_segment((min + max) * 0.5), breakable: flags & 1 != 0 })
            })
            .collect();
        Self {
            floor_y,
            ring,
            walls,
            fall_shift: match stage_record.and_then(|st| st["index"].as_u64()) {
                Some(2 | 35) => -0.4,
                Some(17 | 41) => -0.3,
                _ => 0.0,
            },
            out_floor_y: s["out_floor_y"].as_array().into_iter().flatten().filter_map(|v| v.as_f64()).map(|y| y as f32).filter(|y| *y < floor_y).max_by(f32::total_cmp).unwrap_or(floor_y - 1.0),
            walled: s["walls"]["enabled"].as_u64().is_some_and(|n| n > 0),
            wall: s["walls"]["plane_offset_max"].as_f64().unwrap_or(99.0) as f32,
            breakable: s["walls"]["breakable"].as_u64().is_some_and(|n| n > 0),
            ringout,
        }
    }
}

/// Both fighters' data, the shared tables and the stage.
pub struct Setup {
    pub common: Common,
    pub cameras: vf4::camera::Cameras,
    pub fighters: [Data; 2],
    pub scripts: [Script; 2],
    pub stage: Stage,
}

/// The fight: everything that changes, `Clone` (a rollback's snapshot).
#[derive(Clone, Debug)]
pub struct Fight {
    pub f: [Fighter; 2],
    // On contact the PS2 still displays the motion that was tested. Damage
    // and locks apply immediately. A reaction's first visible frame is 1.
    contact_pose: [Option<Box<Fighter>>; 2],
    pub phase: Phase,
    pub pt: i32,
    pub time: i32,
    round_time: i32,
    pub round: u32,
    pub winner: Option<usize>,
    pub frame: u64,
    training: bool,
    hs: i32,
    seed: u32,
    dir: Vec3,
    /// the body push's direction (frozen inside 1.2 m)
    dir_push: Vec3,
    /// F+0x1e0: the fighters' horizontal distance as `rob_info_sub` 0x20e160 left it last frame (kept while within
    /// 0.05 m)
    dist: f32,
    /// what happened (hits, guards, K.O.s), the last ones
    pub log: Vec<String>,
    /// Contact outcomes for presentation; cleared at each simulation step.
    pub contacts: Vec<vf4::sound::Contact>,
    /// the breakable fence's broken segments this round (fence_segment)
    broken: [bool; 24],
}

/// Setup type 11, damage by distance (Evolution `smd_dist_damage` 0x1ff580; charlogic.md 2.1.1): the attack's
/// damage `d0` and the record's two or three points, at the distance `d` when the motion starts.
fn dist_damage(d0: i32, (da, db, xa, xb, xc): (i32, i32, f32, f32, f32), d: f32) -> i32 {
    let ((mut n, mut dn), (mut f, mut df)) = if xc < xa { ((xc, d0), (xa, da)) } else { ((xa, da), (xc, d0)) };
    if d < n {
        return dn;
    }
    if d > f {
        return df;
    }
    if db != 0 {
        if xb <= d {
            (n, dn) = (xb, db);
        } else {
            (f, df) = (xb, db);
        }
    }
    // (f32 in this order; cvt.w.s truncates)
    (dn as f32 + (df - dn) as f32 * (d - n) / (f - n)) as i32
}

/// The swept test of two spheres moving from `.0` to `.1` (0x11a8f0): their start offset, its dot with the relative
/// motion and that motion's square when they touch on the way.
fn sweep(a: (Vec3, Vec3), b: (Vec3, Vec3), rr: f32) -> Option<(Vec3, f32, f32)> {
    let d0 = a.0 - b.0;
    let dv = a.1 - b.1 - d0;
    let aa = dv.dot(dv);
    if aa == 0.0 {
        // A held pose or equal translations can still have a live
        // strike inside a hurt sphere. There is no time to project.
        return (d0.length_squared() <= rr * rr).then_some((d0, 0.0, 0.0));
    }
    let bb = d0.dot(dv);
    let cc = d0.dot(d0) - rr * rr;
    if bb * bb - aa * cc < 0.0 || (cc > 0.0 && cc + 2.0 * bb + aa > 0.0 && (bb >= 0.0 || aa <= -bb)) {
        return None;
    }
    Some((d0, bb, aa))
}

fn wrap(mut a: f32) -> f32 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

fn forward(yaw: f32) -> Vec3 {
    Vec3::new(-sinf(yaw), 0.0, -cosf(yaw))
}

fn turn(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = (sinf(a), cosf(a));
    Vec3::new(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
}

impl Setup {
    /// A motion of fighter `i` by name: its own bank first, then COMMON, then the opponent's (a throw's victim plays
    /// the thrower's *_YA motion).
    pub fn motion(&self, i: usize, name: &str) -> Option<(&Motion, bool)> {
        self.fighters.get(i)?.bank.get(name).map(|m| (m, true)).or_else(|| self.common.bank.get(name).map(|m| (m, false))).or_else(|| self.fighters.get(1 - i)?.bank.get(name).map(|m| (m, true)))
    }

    pub fn info(&self, i: usize, name: &str) -> Option<&Move> {
        self.fighters.get(i)?.moves.get(name).or_else(|| self.common.moves.get(name)).or_else(|| self.fighters.get(1 - i)?.moves.get(name))
    }

    pub fn name_of(&self, i: usize, id: u32) -> Option<&str> {
        self.fighters.get(i)?.names.get(&id).or_else(|| self.common.names.get(&id)).map(String::as_str)
    }

    fn basic(&self, i: usize, style: usize, row: usize) -> Option<&str> {
        self.fighters.get(i)?.basic_styles.get(style)?.get(row)?.as_deref().filter(|n| self.motion(i, n).is_some())
    }

    fn style(&self, i: usize, style: usize) -> vf4::data::Style {
        self.fighters[i].styles.get(style).copied().unwrap_or_default()
    }

    /// The motion nodes of fighter `f` this frame (character space, blended after a motion change) and its root; `ahead`:
    /// the pose at the motion's counter, where its attack spheres strike.
    fn nodes(&self, i: usize, f: &Fighter, ahead: bool) -> Option<(rig::Posed, [f32; 3])> {
        self.nodes_lag(i, f, ahead, 0.0)
    }

    fn nodes_lag(&self, i: usize, f: &Fighter, ahead: bool, delay: f32) -> Option<(rig::Posed, [f32; 3])> {
        let d = self.fighters.get(i)?;
        let (m, _) = self.motion(i, &f.mot.name)?;
        let last = (m.frames.max(1) - 1) as f32;
        // (the pose, its body spheres and the hips F+0x98, our place, show the motion one frame behind its counter:
        // PCSX2, the hips less the anchor at the jab's frame n equal its root curve at n - 1, the joint matrices its
        // pose at n - 1, and the walk and jab push on the PS2's frames only so); the attack spheres strike from the
        // counter's own pose (PCSX2: Jeffry's TA_CMB_UP1, Kage's SHIJI_WARE, Goh's EL_ROKUORI hit on their first active
        // frame, which the pose at n - 1 misses by 4-7 cm) shortcut: read off the hits, not the code; find where
        // rcc_attack_hit_check's contacts (+0x34) take the attack spheres from
        let frame = (f.mot.f - 1.0 - delay).clamp(0.0, last);
        let lag = frame;
        let frame = if ahead { f.mot.f.clamp(0.0, last) } else { frame };
        // shortcut: the rig's trig is the host's (std sinf / atan2f), not detmath: VF4 has no online play yet; port
        // rig.rs onto libm before it does
        let mut v = m.ch.sample(frame);
        if f.mot.mirror {
            rig::mirror(&mut v);
        }
        let hip_offset = self.hip_offset(i, f);
        f.alignment.apply(&mut v, hip_offset, d.char_id);
        let mut posed = recovery::apply(self, i, f, &v).unwrap_or_else(|| rig::pose_sampled(d.skeleton, &v));
        let mut root = m.root(lag, f.mot.mirror);
        let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { posed.nodes[46][13] } else { 0.0 };
        let place = Mat4::from_translation(f.pos) * Mat4::from_rotation_y(f.yaw) * Mat4::from_translation(Vec3::new(-root[0], -lift, -root[2]));
        if !matches!(f.state, State::Hitstun | State::Falling | State::Down | State::Thrown) {
            f.gaze.apply(&mut posed.nodes, place);
        }
        if let Some(b) = &f.mot.blend {
            root = [0, 1, 2].map(|k| b.root0[k] * (1.0 - b.w) + root[k] * b.w);
            // (each node smoothed in its parent's frame, then made on its parent's blended matrix: mot_recalc_rot_loop
            // 0x2a78f0; PCSX2, Akira's feet swap over the walk's blend into his stance along the arc the legs turn)
            let cur = posed.nodes.map(|n| Mat4::from_cols_array(&n));
            let mut out = cur;
            // mot_calc_khara blends the hips in the new motion's frame.
            // The motion origin itself is not smoothed. Rotating that origin
            // first swings a turned throw receiver's hips around it and can
            // flip their position halfway through a 180-degree transition.
            out[1] = smooth_node(&b.from[1], &cur[1], b.w);
            out[46].w_axis = out[1].w_axis;
            for (p, children) in rig::LINKS {
                if p == 0 || p == 46 {
                    continue;
                }
                for &c in children {
                    out[c] = out[p] * smooth_node(&(b.from[p].inverse() * b.from[c]), &(cur[p].inverse() * cur[c]), b.w);
                }
            }
            // the wrists' twist frames ride on their forearms (nodes 11, 19)
            for (t, n) in [(&mut posed.tekubi_l, 11), (&mut posed.tekubi_r, 19)] {
                *t = (out[n] * cur[n].inverse() * Mat4::from_cols_array(t)).to_cols_array();
            }
            posed.nodes = out.map(|n| n.to_cols_array());
        }
        if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) {
            // The flight anchor is the posed hips, including the transition
            // blend. Using the new motion's unblended height shifts the whole
            // body vertically when a preparatory jump changes to an attack.
            root[1] = posed.nodes[46][13];
        }
        Some((posed, root))
    }

    fn hip_offset(&self, i: usize, f: &Fighter) -> f32 {
        let height = self.fighters[i].hip_offset;
        let Some(m) = self.info(i, &f.mot.name) else { return 0.0 };
        let frame = f.mot.f as i32;
        let flags = m.flags_at(frame);
        // mot_leaf_data_make (0x2a5894..0x2a5a28): grounded/paired and
        // authored suppression bits disable the character height adjustment.
        if height.abs() <= 0.001
            || flags & (0x800 | 0x1800_0000) != 0
            || m.flags_a_at(frame) & 0x40 != 0
            || m.flags_c_at(frame) & 0x10 != 0
            || (flags & 0x400 != 0 && flags & 0x30_0000 == 0 && !f.air)
            || (flags & 0x20_0400 == 0x20_0400 && frame >= m.air.map_or(f.mot.len, |air| air.land_frame))
            || (height < 0.0 && m.flags_a_at(frame) & 0x0400_0000 != 0 && !f.air)
        {
            0.0
        } else {
            height
        }
    }

    /// The joints' world matrices of fighter `f` (its placement on the stage) this frame, in the rig's joint order.
    pub fn pose(&self, i: usize, f: &Fighter) -> Vec<Mat4> {
        let mut pose = self.pose_at(i, f, false);
        if !pose.is_empty() {
            f.secondary.apply(&self.fighters[i].secondary, &mut pose);
        }
        pose
    }

    /// Which way a lying body points on the floor: hips to chest, level and of unit length (None: no such joints, or
    /// the body is upright or too short to tell).
    fn lying_axis(&self, i: usize, f: &Fighter) -> Option<Vec3> {
        let joints = &self.fighters[i].joints;
        let (hip, chest) = (joints.iter().position(|j| j.name == "k_kosi")?, joints.iter().position(|j| j.name == "k_mune")?);
        let pose = self.pose_at(i, f, false);
        let at = |n: usize| pose.get(n).map(|m| m.w_axis.truncate());
        let axis = (at(chest)? - at(hip)?).with_y(0.0);
        (axis.length() > 0.1).then(|| axis.normalize())
    }

    /// Fighter `f`'s motion centre in world space (F+0x8c, node 46).
    /// The skin's k_kosi joint is node 25 and can differ during smoothing.
    pub fn hips(&self, i: usize, f: &Fighter) -> Vec3 {
        let Some((posed, root)) = self.nodes(i, f, false) else { return f.pos };
        let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { root[1] } else { 0.0 };
        let centre = Mat4::from_cols_array(&posed.nodes[46]).w_axis.truncate();
        f.pos + turn(centre - Vec3::new(root[0], lift, root[2]), f.yaw)
    }

    /// Motion-centre position and body inclination for the NYC search lights.
    pub fn light_anchor(&self, i: usize, f: &Fighter) -> (Vec3, i16) {
        let Some((posed, root)) = self.nodes(i, f, false) else { return (f.pos, 0) };
        let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { root[1] } else { 0.0 };
        let centre = Mat4::from_rotation_y(f.yaw) * Mat4::from_cols_array(&posed.nodes[46]);
        // mot_calc_ctrl reads the preceding pose's matrix slot 1 before the
        // new matrices are stored. Slot 1 is the rotating hips (node 1), not
        // node 46's translation-only motion centre. Runtime fixtures agree
        // to one short-angle unit when this extra tick is preserved.
        let tilt = self.nodes_lag(i, f, false, 1.0).map_or(0, |(p, _)| vf4::lighting::body_tilt(Mat4::from_rotation_y(f.yaw) * Mat4::from_cols_array(&p.nodes[1])));
        (f.pos + centre.w_axis.truncate() - turn(Vec3::new(root[0], lift, root[2]), f.yaw), tilt)
    }

    /// The same model-to-world anchor used by the skeleton and authored cameras.
    pub fn model_transform(&self, i: usize, f: &Fighter) -> Mat4 {
        let root = self.nodes(i, f, false).map_or([0.0; 3], |(_, root)| root);
        let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { root[1] } else { 0.0 };
        Mat4::from_translation(f.pos + Vec3::Y * f.collision_y) * Mat4::from_rotation_y(f.yaw) * Mat4::from_translation(Vec3::new(-root[0], -lift, -root[2]))
    }

    fn pose_at(&self, i: usize, f: &Fighter, ahead: bool) -> Vec<Mat4> {
        let Some(d) = self.fighters.get(i) else { return Vec::new() };
        let Some((posed, root)) = self.nodes(i, f, ahead) else { return Vec::new() };
        let joints: Vec<rig::JointIn> = d.joints.iter().map(|j| rig::JointIn { name: &j.name, inv_bind: j.inv_bind, parent: j.parent }).collect();
        let worlds = rig::joint_worlds(&joints, &posed);
        // on the ground the anchor follows the root over the floor; in the air the root is the anchor
        let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { root[1] } else { 0.0 };
        let place = Mat4::from_translation(f.pos + Vec3::Y * f.collision_y) * Mat4::from_rotation_y(f.yaw) * Mat4::from_translation(Vec3::new(-root[0], -lift, -root[2]));
        worlds.iter().map(|w| place * Mat4::from_cols_array(w)).collect()
    }
}

impl Fighter {
    fn new(side: usize) -> Self {
        Self {
            side,
            pos: Vec3::ZERO,
            yaw: 0.0,
            collision_y: 0.0,
            separation_remainder: Vec3::ZERO,
            vel: Vec3::ZERO,
            ex: 0.0,
            air: false,
            movement_target: None,
            target_flight: false,
            motion_entry_facing: 0.0,
            gmul: 1.0,
            launch: None,
            launch_min: 1.0,
            juggle: 0,
            combo: 0,
            combo_damage: 0,
            damage_taken: 0,
            hp: MAX_HP,
            wins: 0,
            mot: Mot { name: String::new(), f: 0.0, len: 1, looped: true, end: End::None, root_prev: [0.0; 3], mirror: false, blend: None },
            face: vf4::face::Face::new(side),
            gaze: gaze::Gaze::default(),
            secondary: vf4::secondary::State::default(),
            shown: None,
            stance: false,
            style: 0,
            drinks: 0,
            rotation_counter: 0,
            attack_result: 0,
            contact_age: 0,
            state: State::Stand,
            pad: 0,
            crouch: false,
            guarding: false,
            stun: 0,
            hit_done: false,
            struck: 0,
            throw_hit: false,
            back_turned: false,
            target: None,
            knock: 0,
            wall_hit: false,
            break_rebound: false,
            breaks: false,
            last_dmg: 0,
            out: false,
            recent: Vec::new(),
            down_t: 0,
            down_wait: None,
            down_after_landing: None,
            landed: false,
            jump_phase: None,
            jump_flags: 0,
            jump_attack: None,
            vm: Vm::default(),
            move_memory: Default::default(),
            motion_started: false,
            resistance_used_at: None,
            resistance_slow: None,
            alignment: Default::default(),
            pending_throw: None,
            request: None,
            locomotion: None,
            branch: None,
            cur: [Vec3::ZERO; 26],
            prev: [Vec3::ZERO; 26],
            acur: [Vec3::ZERO; 26],
            r: [0.0; 26],
            atk: 0,
            contact: 0,
            fresh: true,
            flash: 0,
            hp_trail: MAX_HP as f32,
            damage: None,
            recovery: None,
            slide: None,
            throw_damage: None,
            throw_extra_damage: 0,
            authored_down_count: false,
            escape_attempts: 0,
            escape_exit_turn: None,
            caught: None,
            deflected: None,
        }
    }

    fn facing_to(&self, o: Vec3) -> f32 {
        atan2f(-(o.x - self.pos.x), -(o.z - self.pos.z))
    }

    fn motion_exit_turn(&self, s: &Setup, i: usize) -> f32 {
        let angle = s.info(i, &self.mot.name).map_or(0, |m| m.exit_turn_at(self.mot.f as i32));
        -f32::from(angle) / 65536.0 * TAU * if self.mot.mirror { -1.0 } else { 1.0 }
    }
}

impl Fight {
    /// Pose to render this tick. Simulation, damage and input always use `f`.
    pub fn displayed(&self, side: usize) -> &Fighter {
        self.contact_pose[side].as_deref().unwrap_or(&self.f[side])
    }

    /// Broken panel at a world-space point on the breakable fence.
    pub fn fence_broken(&self, position: Vec3) -> bool {
        self.broken[fence_segment(position)]
    }

    pub fn new(s: &Setup) -> Self {
        let mut fight = Self {
            f: [Fighter::new(0), Fighter::new(1)],
            contact_pose: [None, None],
            phase: Phase::Ready,
            pt: 0,
            time: ROUND_TIME * FPS,
            round_time: ROUND_TIME * FPS,
            round: 1,
            winner: None,
            frame: 0,
            training: false,
            hs: 0,
            seed: 1,
            dir: Vec3::X,
            dir_push: Vec3::Z,
            dist: START_GAP,
            log: Vec::new(),
            contacts: Vec::new(),
            broken: [false; 24],
        };
        fight.reset_round(s);
        fight
    }

    /// Free Training starts immediately and records damage without depleting
    /// health (`rob_sub_energy` 0x1fc9b8). The original refreshes its 120-second
    /// clock each frame; it is hidden by the Training HUD.
    pub fn training(s: &Setup) -> Self {
        let mut fight = Self::new(s);
        fight.training = true;
        fight.phase = Phase::Fight;
        fight.time = 120 * FPS;
        fight
    }

    /// Match option, retained across rounds. Training owns its separate clock.
    pub fn set_round_seconds(&mut self, seconds: u32) -> anyhow::Result<()> {
        anyhow::ensure!((1..=120).contains(&seconds), "round time must be 1..120 seconds");
        self.round_time = seconds as i32 * FPS;
        if !self.training {
            self.time = self.round_time;
        }
        Ok(())
    }

    /// The seeded generator (the gallery's mulberry32): win poses.
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(0x6d2b_79f5);
        let mut t = self.seed;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f32 / 4_294_967_296.0
    }

    fn say(&mut self, line: String) {
        if self.log.len() >= 64 {
            self.log.remove(0);
        }
        self.log.push(line);
    }

    /// Start a motion; false when the fighter has none of that name.
    fn play(&mut self, s: &Setup, i: usize, name: &str, looped: bool, end: End, state: Option<State>) -> bool {
        let Some((m, _)) = s.motion(i, name) else { return false };
        let previous_facing = self.f[i].yaw + self.f[i].motion_exit_turn(s, i);
        // rob_exec_command 0x20bb68..0x20bc2c: reactions cancel temporary
        // stances. Persistent types 1/3 (e.g. Vanessa offense) retain theirs.
        if matches!(state, Some(State::Hitstun | State::Blockstun | State::Thrown | State::Falling | State::Down | State::Ko | State::Win)) && !matches!(s.style(i, self.f[i].style).reaction, 1 | 3) {
            self.f[i].style = 0;
        }
        let len = m.frames.max(1) as i32;
        let mirror = self.f[i].stance;
        // smd_init 0x1ffe58 / 0x2001a0: entry rotation, unlike the turn
        // applied when leaving a motion. PS2 yaw points toward +X at +90°;
        // our right-handed model transform points toward -X, so negate it.
        // Keep the previous pose in world space.
        // A paired throw's victim already has its final facing assigned by
        // throw_connect; applying the header turn again would undo alignment.
        let entry_turn = s
            .info(i, name)
            .filter(|m| m.flags & 0x40_0000 != 0 && state != Some(State::Thrown))
            .map_or(0.0, |m| -f32::from(m.entry_turn.unwrap_or(i16::MIN)) / 65536.0 * TAU * if mirror { -1.0 } else { 1.0 });
        // set_motion_main 0x200370: apply the OLD header's exit rotation
        // before loading the next motion, with the old motion's mirror sign.
        // Paired requests assign an explicit yaw and therefore override this.
        // An escape can become actionable before its animation ends: keep its
        // pending turn until a voluntary request, as before.
        let voluntary = state.is_some_and(|st| st.free() || matches!(st, State::Attack | State::Move | State::Throw));
        let exit_turn = if let Some(turn) = self.f[i].escape_exit_turn {
            if voluntary {
                turn
            } else {
                0.0
            }
        } else if matches!(state, Some(State::Thrown | State::Escape)) {
            0.0
        } else {
            self.f[i].motion_exit_turn(s, i)
        };
        let motion_turn = entry_turn + exit_turn;
        // where the blended root starts, F+0x98 less the anchor F+0x80 (F+0x20's low half is the motion's flags):
        // without flag 8 `trans_pos_ctrl` 0x1fea10 puts the anchor at the hips less the new root(0); with it the anchor
        // stays when the old motion had 0x10 (standing), else `set_motion_main` 0x2002b0 puts it on the hips (PCSX2:
        // the stance's walk keeps -1.0, the K's anchor jumps to hips + 0.069, the walk's stance starts on the hips)
        let flags = |n: &str| s.info(i, n).map(|m| m.flags);
        // set_motion_main 0x2002ec..0x200308 rebases a non-standing
        // motion on F+0x8c/94: the posed hips, including the character's
        // height adjustment rotated by node 0. The raw curve root alone
        // leaves a horizontal offset after pitched dashes and attacks.
        let rebase_hips = !self.f[i].air && flags(&self.f[i].mot.name).is_some_and(|flags| flags & 0x10 == 0);
        let hip_correction = if rebase_hips { (s.hips(i, &self.f[i]) - self.f[i].pos) * Vec3::new(1.0, 0.0, 1.0) } else { Vec3::ZERO };
        let root = m.root(0.0, mirror);
        // A walk entered from neutral rebases on its own first sample.
        // A running transition must keep the accumulated dash displacement.
        let walk_root =
            state == Some(State::Walk) && self.f[i].state != State::Stand && flags(name).is_some_and(|flags| flags & 8 == 0) && flags(&self.f[i].mot.name).is_some_and(|flags| flags & 0x10 != 0);
        let root0 = match (flags(name), flags(&self.f[i].mot.name)) {
            _ if walk_root => self.f[i].mot.root_prev,
            (Some(new), Some(old)) if new & 8 != 0 && old & 0x10 != 0 => self.f[i].mot.root_prev,
            (Some(new), _) if new & 8 != 0 => [0.0, root[1], 0.0],
            _ => root,
        };
        // the blend's frames (smooth_before_init 0x2aac10): 10 for a launched body (F+0x18 & 0x100), 5 for a motion with
        // flags 0x4000, 4 when it is the motion `rob_mk_old` (a task, every frame) kept last frame (F+0x570 +4), else 7
        // (PCSX2: Akira's walk into his stance moves the feet over 7 frames)
        let frames = if self.f[i].state == State::Falling {
            10.0
        } else if s.info(i, name).is_some_and(|m| m.flags & 0x4000 != 0) {
            5.0
        } else if self.f[i].mot.name == name {
            4.0
        } else {
            7.0
        };
        // (the anchor F+0x80 moves so that the new motion's first root is where the hips are: PCSX2, Akira's kick after
        // his stance, anchor = hips + its root's 0.069 back; the pose shown moved onto it)
        // (`mot_calc_init` 0x2acc70: no smoothing at all, F+0x392 & 3 cleared, for a motion whose flags (F+0x20 = F+0x310's
        // motion head flags, `play_motion` 0x1fec68) have 0x1_0200: Brad's K_UFYARA1 (0x201) moves at once in PCSX2
        // trace2; nor with F+0x392 & 2 / 0x80 from the motion's `smd_smooth` 0x1ff270 op) shortcut: smd_smooth's bits not
        // read; the converter's setup data would carry them
        // mot_calc_init 0x2accec also bypasses blending for reaction
        // requests 7/8. Blending these from the stance keeps an already-hit
        // fighter upright, changing both its visible reaction and collisions.
        let smooth = s.info(i, name).is_none_or(|m| m.flags & 0x1_0200 == 0) && !matches!(state, Some(State::Hitstun | State::Blockstun | State::Falling));
        let blend = self.f[i].shown.as_ref().filter(|_| smooth).map(|sh| {
            // Rebase the previous skeleton along with the motion anchor.
            // Keeping its old root here adds a second displacement during
            // the blend, moving follow-up grabs outside contact range.
            // mhara_save keeps a standing motion's horizontal hip offset.
            // When the next motion rebases its anchor, that saved offset
            // survives the entry blend (and turns with an entry rotation).
            let keep_standing_root = !walk_root && flags(&self.f[i].mot.name).is_some_and(|f| f & 0x10 != 0) && flags(name).is_some_and(|f| f & 8 == 0);
            let old_root = if keep_standing_root { [0.0; 3] } else { sh.1 };
            let step = Mat4::from_translation(Vec3::new(root0[0] - old_root[0], 0.0, root0[2] - old_root[2]));
            let mut blend = Blend { w: 0.0, frames, root0, from: Box::new(sh.0.map(|n| step * n)) };
            if rebase_hips {
                // mhara_save 0x2aab58..0x2aab78 clears only the saved
                // hips' horizontal translation. Limb frames retain their
                // saved offsets until their hierarchical blend completes.
                blend.from[1].w_axis.x = root0[0];
                blend.from[1].w_axis.z = root0[2];
            }
            blend.sync_root();
            blend
        });
        let damage =
            s.info(i, name).and_then(|m| m.attack.map(|a| m.by_distance.map_or(a.damage, |d| dist_damage(a.damage, d, self.dist)))).map(|damage| damage * (100 + i32::from(self.f[i].drinks)) / 100);
        let f = &mut self.f[i];
        f.pos += hip_correction;
        f.locomotion = None;
        f.damage = damage;
        f.vm.motion_started();
        if let Some(counter) = s.info(i, name).and_then(|m| m.rotation_counter) {
            f.rotation_counter = counter;
        }
        f.attack_result = 0;
        f.break_rebound = false;
        f.face.eye = 0;
        f.throw_damage = None;
        f.throw_extra_damage = 0;
        f.authored_down_count = false;
        f.escape_exit_turn = None;
        f.escape_attempts = u8::from(s.info(i, name).is_some_and(|m| m.throw_damage_frame.is_some()));
        f.recovery = None;
        f.down_wait = None;
        let root_prev = if walk_root && blend.is_some() {
            [0.0, root0[1], 0.0]
        } else if blend.is_some() {
            root0
        } else {
            root
        };
        f.mot = Mot { name: name.to_string(), f: 0.0, len, looped, end, root_prev, mirror, blend };
        f.motion_started = true;
        f.alignment.start(s.info(i, name), &s.common.basic, mirror, &s.common.limbs);
        f.resistance_used_at = None;
        f.motion_entry_facing = previous_facing;
        f.movement_target = None;
        f.target_flight = false;
        if motion_turn != 0.0 {
            f.yaw = wrap(f.yaw + motion_turn);
            if let Some(b) = &mut f.mot.blend {
                let r0 = Vec3::new(f.mot.root_prev[0], 0.0, f.mot.root_prev[2]);
                let about = Mat4::from_translation(r0) * Mat4::from_rotation_y(-motion_turn) * Mat4::from_translation(-r0);
                *b.from = b.from.map(|n| about * n);
                b.sync_root();
            }
        }
        if !f.air {
            f.gmul = 1.0;
        }
        f.hit_done = false;
        if let Some(st) = state {
            f.state = st;
            if !matches!(st, State::Move | State::Attack) {
                f.jump_phase = None;
                f.jump_attack = None;
            }
        }
        true
    }

    fn stance(&mut self, s: &Setup, i: usize) {
        let crouch = self.f[i].crouch;
        let name = if crouch { s.basic(i, self.f[i].style, 1) } else { s.basic(i, self.f[i].style, 0) }.map(str::to_string);
        if let Some(n) = name {
            self.play(s, i, &n, true, End::None, Some(if crouch { State::Crouch } else { State::Stand }));
        }
    }

    fn reset_round(&mut self, s: &Setup) {
        self.contact_pose = [None, None];
        self.broken = [false; 24];
        // (PCSX2, training: 1P at x -1, 2P at +1, z 0)
        let gap = START_GAP / 2.0;
        let y = s.stage.floor_y;
        self.f[0].pos = Vec3::new(-gap, y, 0.0);
        self.f[1].pos = Vec3::new(gap, y, 0.0);
        self.f[0].yaw = self.f[0].facing_to(self.f[1].pos);
        self.f[1].yaw = self.f[1].facing_to(self.f[0].pos);
        for i in 0..2 {
            let wins = self.f[i].wins;
            let drinks = self.f[i].drinks;
            let (pos, yaw) = (self.f[i].pos, self.f[i].yaw);
            // (Brad, id 15, in the other stance: rob_open 0x20f694)
            self.f[i] = Fighter { pos, yaw, wins, drinks, stance: s.fighters.get(i).is_some_and(|d| d.char_id == 15), ..Fighter::new(i) };
            self.stance(s, i);
        }
        self.dir = (self.f[1].pos - self.f[0].pos).normalize_or(Vec3::X);
        self.phase = Phase::Ready;
        self.pt = 0;
        self.time = self.round_time;
        self.winner = None;
    }

    /// Fighter `i` starts the motion `name` as a request of its own would (a scripted move, the tests); false when it
    /// has none of that name. A type-6 throw request starts its paired victim
    /// too, as the original's direct class-5 request does.
    pub fn start(&mut self, s: &Setup, i: usize, name: &str) -> bool {
        if self.f.get(i).is_none() {
            return false;
        }
        if let Some(info) = s.info(i, name).filter(|m| m.throw.is_some()) {
            self.f[i].vm.nage = 0x0500_0000 | info.id;
            self.throw_connect(s, i, 0);
            return self.f[i].mot.name == name;
        }
        let st = self.move_state(s, i, name);
        self.play(s, i, name, false, End::Recover, st)
    }

    /// Both fighters stood `gap` metres apart about the ring's centre (along x, as the round starts), facing each
    /// other, the fight on.
    pub fn place(&mut self, s: &Setup, gap: f32) {
        self.contact_pose = [None, None];
        let y = s.stage.floor_y;
        self.f[0].pos = Vec3::new(-gap / 2.0, y, 0.0);
        self.f[1].pos = Vec3::new(gap / 2.0, y, 0.0);
        for i in 0..2 {
            let o = self.f[1 - i].pos;
            self.f[i].yaw = self.f[i].facing_to(o);
            self.f[i].fresh = true;
        }
        self.dir = (self.f[1].pos - self.f[0].pos).normalize_or(Vec3::X);
        // (F+0x1e0 as rob_info would leave it: type 11's damage by distance reads it)
        self.dist = gap;
        self.phase = Phase::Fight;
        self.pt = 0;
    }

    /// Free Training position commands restart both fighters in stance,
    /// clearing attacks, flight, command buffers and damage counters together.
    pub fn reset_training_positions(&mut self, s: &Setup, positions: [Vec3; 2], yaws: [f32; 2]) {
        if !self.training {
            return;
        }
        let frame = self.frame;
        let drinks = self.f.each_ref().map(|f| f.drinks);
        *self = Self::training(s);
        self.frame = frame;
        for i in 0..2 {
            self.f[i].drinks = drinks[i];
            self.f[i].pos = positions[i];
            self.f[i].yaw = yaws[i];
            self.f[i].fresh = true;
        }
        self.dir = (positions[1] - positions[0]).normalize_or(Vec3::X);
        self.dist = (positions[1] - positions[0]).length();
    }

    /// rob_open places the model anchor, then initializes its first stance
    /// pose before the ordinary frame update. Training presets are anchors,
    /// whereas the native simulation stores the posed horizontal hips.
    pub fn initialize_training_pose(&mut self) {
        for f in &mut self.f {
            f.pos += turn(Vec3::new(f.mot.root_prev[0], 0.0, f.mot.root_prev[2]), f.yaw);
            f.mot.f = 1.0;
        }
    }

    /// Training's initial crouching robot starts in its resting posture,
    /// without a player's stand-to-crouch transition rotating the preset.
    pub fn set_training_crouch(&mut self, s: &Setup, i: usize) {
        if !self.training || i >= self.f.len() {
            return;
        }
        self.f[i].crouch = true;
        self.stance(s, i);
        self.f[i].fresh = true;
    }

    /// actReqRobDown: basic rows 43/44, held until the training task acts.
    pub fn set_training_down(&mut self, s: &Setup, i: usize, face_down: bool) -> bool {
        if !self.training || i >= self.f.len() {
            return false;
        }
        let Some(name) = s.basic(i, 0, if face_down { 44 } else { 43 }).map(str::to_string) else { return false };
        if !self.play(s, i, &name, true, End::None, Some(State::Down)) {
            return false;
        }
        self.f[i].down_t = 0;
        self.f[i].fresh = true;
        true
    }

    /// A passive command-training dummy stays down until the exercise
    /// resets it; it does not use the ordinary opponent's recovery timer.
    pub fn hold_training_down(&mut self, i: usize) {
        if self.training
            && let Some(f) = self.f.get_mut(i).filter(|f| f.state == State::Down)
        {
            f.down_t = 0;
        }
    }

    /// actExecRobKamae (0x1fbc20): Training starts at the selected
    /// special stance's own idle, with matching basic motions and CTRL.
    pub fn set_training_style(&mut self, s: &Setup, i: usize, style: usize, mirror: bool) -> bool {
        if self.f.get(i).is_none() || s.basic(i, style, 0).is_none() {
            return false;
        }
        self.f[i].style = style;
        if mirror {
            self.f[i].stance = !self.f[i].stance;
        }
        self.stance(s, i);
        true
    }

    fn view(&self, s: &Setup, i: usize) -> ctrl::View {
        let f = &self.f[i];
        let o = &self.f[1 - i];
        let info = s.info(i, &f.mot.name);
        let id = info.map_or(0, |m| m.id);
        let he = info.and_then(|m| m.hit_end).unwrap_or(0);
        let attacking = matches!(f.state, State::Attack | State::Throw);
        // rob_info_sub 0x20e3e8: paired motions normally take the input
        // facing from their animated root, not the header's base rotation.
        // Header entry turns can differ by 180 degrees from the visible body.
        let flags_a = info.map_or(0, |m| m.flags_a_at(f.mot.f as i32));
        let animated = flags_a & 0x8_0000 != 0 || (info.is_some_and(|m| m.flags & 0x30_0000 != 0) && flags_a & 0x4_0000 == 0);
        let local_forward = if animated {
            f.shown
                .as_ref()
                .map(|shown| shown.0[1].transform_vector3(Vec3::NEG_Z))
                .or_else(|| s.nodes(i, f, false).map(|(pose, _)| Mat4::from_cols_array(&pose.nodes[1]).transform_vector3(Vec3::NEG_Z)))
                .unwrap_or(Vec3::NEG_Z)
        } else {
            Vec3::NEG_Z
        };
        let input_yaw = if animated { f.yaw } else { f.yaw + f.motion_exit_turn(s, i) };
        let facing_left = turn(local_forward, input_yaw).dot(self.screen_right()) < 0.0;
        ctrl::View {
            motion_id: id,
            move_number: f.move_memory.numbers[0],
            stance: f.stance,
            motion_mirror: f.mot.mirror,
            style: f.style,
            drinks: f.drinks,
            rotation_counter: f.rotation_counter,
            frame: f.mot.f as i32,
            len: f.mot.len,
            stun: f.stun,
            crouch: f.crouch,
            side: i,
            facing_left,
            input_reversed: !facing_left != self.toward_right(i),
            side_reversed: facing_left != f.stance,
            opponent_side_reversed: facing_left != o.stance,
            ko: f.hp <= 0,
            female: matches!(s.fighters[i].char_id, 1 | 5 | 10 | 12),
            char_id: s.fighters[i].char_id as u32,
            attacking,
            active: (f.mot.f as i32) < he,
            airborne: f.air || matches!(f.state, State::Falling),
            jump_phase: f.jump_phase,
            landing_frames: self.landing_frames(s, i),
            throw_eligibility: self.standing_throw_eligibility(s, i),
            down: f.state == State::Down,
            ground_commands: info.is_some_and(|m| m.flags_at(f.mot.f as i32) & 0x800 != 0),
            face_down: info.is_some_and(|m| m.flags_at(f.mot.f as i32) & 0x80_0000 != 0),
            back_turned: f.back_turned,
            opponent_down: s.info(1 - i, &o.mot.name).is_some_and(|m| m.ground_target_at(o.mot.f as i32)),
            hit_start: info.and_then(|m| m.hit_start).unwrap_or(1),
            hit_end: info.and_then(|m| m.hit_end).unwrap_or(f.mot.len),
            recovery_end: info.and_then(|m| m.recovery_end).unwrap_or(f.mot.len),
            dist: (f.pos - o.pos).length(),
            walls: self.wall_probes(s, i),
            throw_hit: f.throw_hit,
            attack_result: f.attack_result,
            contact_age: f.contact_age,
            flags_a,
            // CTRL F+0x20 bit 10 is the authored knockdown flag, including
            // its falling animation. Waiting for State::Down incorrectly
            // selects the standing version of attacks during a knockdown.
            movement_flags: info.map_or(0, |m| m.flags_at(f.mot.f as i32) & 0x0080_0420),
            upright: matches!(f.state, State::Stand | State::Walk | State::Guard | State::Attack | State::Blockstun),
        }
    }

    /// Current directional wall measurements used by command and throw rules.
    pub fn wall_probes(&self, s: &Setup, i: usize) -> [ctrl::WallProbe; 4] {
        let f = &self.f[i];
        s.stage.wall_probes(s.hips(i, f), f.yaw + f.motion_exit_turn(s, i), &self.broken)
    }

    /// Evolution pp_target (0x1fd7c0). The converter retains all 32 bytes;
    /// targets are ordinary simulation movement, not demonstration warps.
    fn target_events(&mut self, s: &Setup, i: usize, info: &Move, previous: f32, origin: Vec3) {
        let frame = self.f[i].mot.f;
        for e in info.targets.iter().filter(|e| e.frame as f32 > previous && e.frame as f32 <= frame) {
            let f = &self.f[i];
            // pp_target executes before rob_info updates F+0xe for the
            // newly loaded header. Frame-one wall targets use the preceding
            // stance's facing, even when this motion exits with a half-turn.
            let yaw = if f.motion_started { f.motion_entry_facing } else { f.yaw + f.motion_exit_turn(s, i) };
            let wall = e.flags & 6 != 0;
            let destination = if wall {
                let ray = usize::from(e.flags & 2 == 0) * 2;
                let probe = s.stage.wall_probes(origin, yaw, &self.broken)[ray];
                if probe.distance >= 20.0 {
                    continue;
                }
                let distance = (probe.distance - e.distance_offset).max(e.min_distance).min(e.max_distance);
                // The retail backward-wall path still applies its offset
                // along F+0xe (0x1fd8c8), not the reversed probe heading.
                origin + forward(yaw) * distance
            } else if e.flags & 1 != 0 {
                let distance = (f.pos - self.f[1 - i].pos).length();
                let mut limit = distance - e.distance_offset;
                if limit < e.min_distance {
                    limit = e.min_distance;
                } else if distance > e.max_distance {
                    if e.flags & 0x20 != 0 {
                        continue;
                    }
                    limit -= distance - e.max_distance;
                }
                let other = &self.f[1 - i];
                let other_yaw = if e.flags & 0x10 != 0 { other.facing_to(f.pos) } else { other.yaw + other.motion_exit_turn(s, 1 - i) };
                let offset = turn(Vec3::new(e.offset_x, 0.0, -e.offset_z), other_yaw);
                // pp_target passes integer counters directly to mot_calc_hara,
                // whose input is seconds and which subtracts 1/30 s. Keep
                // that retail behavior: typical wall-jump targets sample
                // beyond the clip end, so this delta is zero.
                let root_delta = s.motion(i, &f.mot.name).map_or(Vec3::ZERO, |(m, _)| {
                    turn((Vec3::from(m.root(e.end_frame as f32 * 30.0 - 1.0, f.mot.mirror)) - Vec3::from(m.root(frame * 30.0 - 1.0, f.mot.mirror))) * Vec3::new(1.0, 0.0, 1.0), yaw)
                });
                let delta = (s.hips(1 - i, other) + offset - root_delta - origin) * Vec3::new(1.0, 0.0, 1.0);
                origin + delta.clamp_length_max(limit.max(0.0))
            } else {
                continue;
            };
            let f = &mut self.f[i];
            f.movement_target = Some((destination, e.end_frame, wall));
            if e.flags & 8 != 0 {
                let duration = (e.end_frame.max(info.air.map_or(0, |a| a.land_frame)) - frame as i32).max(1) as f32;
                f.vel = (destination - origin) / duration;
                f.vel.y = s.common.gravity * e.vertical_speed;
                if !f.air {
                    f.pos.y = origin.y;
                }
                f.air = true;
                f.target_flight = true;
                f.gmul = info.air.map_or(1.0, |a| a.gmul);
                f.ex = 0.0;
            }
        }
        if info.timeline.iter().any(|e| e.kind == "reset_speed" && e.frame as f32 > previous && e.frame as f32 <= frame) {
            self.f[i].vel.x = 0.0;
            self.f[i].vel.z = 0.0;
        }
    }

    /// calc_land_time (0x1fcb30): the flight left before the current
    /// motion's landing height, used by airborne command selection.
    fn landing_frames(&self, s: &Setup, i: usize) -> i32 {
        let f = &self.f[i];
        let Some(a) = s.info(i, &f.mot.name).and_then(|m| m.air) else { return 0 };
        if !f.air {
            return (a.land_frame - f.mot.f as i32 + 1).max(0);
        }
        let acc = s.common.gravity * f.gmul;
        if acc <= 0.0 {
            return 0;
        }
        let y = f.pos.y - s.stage.floor_y - a.land_h;
        let b = f.vel.y - acc / 2.0;
        let mut n = ((b + sqrtf((b * b + 2.0 * acc * y).max(0.0))) / acc).round().max(0.0);
        let predicted = f.pos.y + n * (f.vel.y - 0.5 * (n + 1.0) * acc);
        if (predicted - a.land_h).abs() >= 0.02 {
            n += 1.0;
        }
        n as i32
    }

    /// One 60 Hz step with both players' pads.
    pub fn step(&mut self, s: &Setup, pads: [Buttons; 2]) {
        self.step_driver(s, pads, false);
    }

    fn step_driver(&mut self, s: &Setup, pads: [Buttons; 2], external: bool) {
        self.contact_pose = [None, None];
        self.contacts.clear();
        self.frame += 1;
        let before = [0, 1].map(|i| self.f[i].mot.f);
        // The original reads the preceding frame's chest/neck matrices before
        // making this frame's motion pose. Sample both before updating either.
        let gaze_pose = [0, 1].map(|i| {
            let f = &self.f[i];
            let initial;
            let shown = if let Some(shown) = &f.shown {
                shown.as_ref()
            } else {
                initial = s.nodes(i, f, false).map(|(p, root)| (p.nodes.map(|m| Mat4::from_cols_array(&m)), root));
                let Some(shown) = initial.as_ref() else { return (Mat4::from_translation(f.pos), f.pos) };
                shown
            };
            let root = shown.1;
            let lift = if f.air || (f.landed && (f.jump_phase == Some(1) || f.target_flight)) { root[1] } else { 0.0 };
            let place = Mat4::from_translation(f.pos + Vec3::Y * f.collision_y) * Mat4::from_rotation_y(f.yaw) * Mat4::from_translation(Vec3::new(-root[0], -lift, -root[2]));
            (place * shown.0[3], (place * shown.0[5]).w_axis.truncate())
        });
        for f in &mut self.f {
            f.collision_y = 0.0;
            f.motion_started = false;
            f.contact_age = f.contact_age.saturating_add(1);
            f.vm.move_number = None;
        }
        let fighting = self.phase == Phase::Fight;
        for i in 0..if external { 1 } else { 2 } {
            // the screen's pad -> toward / away: 1P starts on the left, facing right
            let b = pads[i];
            let right = (self.f[1 - i].pos - self.f[i].pos).dot(self.screen_right()) > 0.0;
            let mut p = 0;
            for (on, bit) in [(b.g, pad::G), (b.p, pad::P), (b.k, pad::K), (b.up, pad::U), (b.down, pad::D)] {
                if on {
                    p |= bit;
                }
            }
            if b.right {
                p |= if right { pad::F } else { pad::B };
            }
            if b.left {
                p |= if right { pad::B } else { pad::F };
            }
            self.f[i].pad = p;
        }
        // command recognition (CTRL bytecode): a request starts on this frame
        for i in 0..if external { 1 } else { 2 } {
            if let Some(word) = self.f[i].deflected.take() {
                if word >> 24 == 5 {
                    self.f[i].vm.nage = word;
                    self.throw_connect(s, i, 0);
                } else if let Some(name) = s.name_of(i, word & 0x7fff).map(str::to_string) {
                    let reaction = word >> 24 == 7;
                    let state = if reaction { Some(State::Hitstun) } else { self.move_state(s, i, &name) };
                    if self.play(s, i, &name, false, End::Recover, state) && reaction {
                        let f = &mut self.f[i];
                        f.stun = f.mot.len;
                        f.crouch = s.info(i, &name).is_some_and(|m| m.flags & 0x2000 != 0);
                        f.vel = Vec3::ZERO;
                        f.ex = 0.0;
                        f.request = None;
                        f.vm = ctrl::Vm::default();
                    }
                }
            }
        }
        let mut command_ready = [false; 2];
        for i in 0..if external { 1 } else { 2 } {
            let (me, opp) = (self.view(s, i), self.view(s, 1 - i));
            if let Some((origin, word, mask)) = self.f[i].pending_throw.take()
                && self.f[i].mot.name == origin
                && self.standing_throw_eligibility(s, i) & mask != 0
            {
                self.f[i].vm.nage = word;
                self.throw_connect(s, i, 0);
                continue;
            }
            // (the frame after the catch, `rct_main` 0x1f4ac8: the forced reversal, else the stance's reversal script
            // on the catch's bits; its throw starts at once, `decide_en_command`)
            if let Some((bits, forced, half)) = self.f[i].caught.take() {
                let word = if forced != 0 { Some(forced) } else { self.f[i].vm.reversal(&s.scripts[i], bits, &me, &opp) };
                if let Some(w) = word {
                    self.f[i].vm.nage = w;
                    // (request flags 0x20: half the caught attack's damage to the throw)
                    self.throw_connect(s, i, if w & 0x20_0000 != 0 { half } else { 0 });
                }
                continue;
            }
            let f = &self.f[i];
            // Input on an escape's final recovery frame is recognized for
            // the following update (PCSX2: P at escape 41 starts jab at 42).
            let escape_ready = f.state == State::Escape && f.mot.f as i32 + 1 >= s.info(i, &f.mot.name).and_then(|m| m.recovery_end).unwrap_or(f.mot.len);
            // control() releases a completed hit/guard lock below. Recognize
            // the buffered command now so it can start on that same frame,
            // rather than inserting an extra idle frame after recovery.
            let reaction_ready = matches!(f.state, State::Hitstun | State::Blockstun) && f.stun == 0;
            let locked = !fighting || (!escape_ready && !reaction_ready && !matches!(f.state, State::Stand | State::Crouch | State::Walk | State::Guard | State::Move | State::Attack | State::Throw));
            let attack_ready = matches!(f.state, State::Attack | State::Throw)
                && !self.attack_ends_down(s, i)
                && f.recovery.or_else(|| s.info(i, &f.mot.name).and_then(|m| m.recovery_end)).is_some_and(|r| f.mot.f as i32 >= r);
            // rc_check_status (0x1f4ec0) uses motion flag 1 as the
            // command lock. A forward dash (flags 0x0c) accepts an attack
            // immediately: retail Goh's 66P demo plays one dash frame, then
            // starts 66P on the next frame. Treating every Move as busy lost
            // the button delayed by press combining.
            // Stance entries have the same authored recovery boundary as
            // attacks. Waiting for their idle animation loses the oldest
            // buffered input (Shun's forward roll from Sakadachi).
            let move_ready = f.state == State::Move && s.info(i, &f.mot.name).is_some_and(|m| m.flags & 1 == 0 || m.recovery_end.is_some_and(|r| f.mot.f as i32 >= r));
            let busy = !f.state.free() && !move_ready && !escape_ready && !reaction_ready && !attack_ready;
            command_ready[i] = !busy && !locked;
            let pad = f.pad;
            let mut vm = std::mem::take(&mut self.f[i].vm);
            let req = vm.frame(&s.scripts[i], pad, &me, &opp, busy, locked);
            if let Some(counter) = vm.rotation_write.take() {
                self.f[i].rotation_counter = counter;
            }
            self.f[i].vm = vm;
            if let Some(word) = req {
                // Direct class-5 continuations have already passed the CTRL
                // result/range checks. Preserve their alignment flags and
                // start both roles, not just the attacker's animation.
                if word >> 24 == 5 {
                    self.f[i].vm.nage = word;
                    self.throw_connect(s, i, 0);
                    continue;
                }
                let name = match ctrl::resolve(word) {
                    Some(Request::Basic(mut row)) => {
                        // act_rc_move_yoke_check: an evade without an incoming
                        // evadable strike uses the character's failed animation.
                        // Direction-dependent half-circular checks remain open.
                        if matches!(row, 26 | 27) {
                            let op = &self.f[1 - i];
                            let evadable = op.state == State::Attack
                                && !self.f[i].back_turned
                                && s.info(1 - i, &op.mot.name).is_some_and(|m| m.attack.is_some_and(|a| a.attr & 0x0a == 2) && op.mot.f < m.hit_end.unwrap_or(0) as f32);
                            if !evadable {
                                row = if row == 26 { 28 } else { 30 };
                            }
                        }
                        s.basic(i, self.f[i].style, row).map(|n| (n.to_string(), true))
                    }
                    Some(Request::Motion(id)) => s.name_of(i, id).filter(|n| s.motion(i, n).is_some()).map(|n| (n.to_string(), false)),
                    None => None,
                };
                if let Some(n) = name {
                    if word >> 24 == 3 {
                        let starting = self.f[i].jump_phase.is_none();
                        self.f[i].jump_phase.get_or_insert(0);
                        self.f[i].jump_flags = if starting { (word >> 16) as u8 } else { self.f[i].jump_flags | (word >> 16) as u8 };
                        if !n.1 {
                            let late = word & 0x08_0000 != 0;
                            let air = s.info(i, &n.0).and_then(|m| m.air);
                            if air.is_some_and(|a| a.takeoff == 0) || late {
                                self.f[i].jump_attack = Some((n.0, late));
                                if starting {
                                    let row = if word & 0x04_0000 != 0 { 40 } else { 39 };
                                    self.f[i].request = s.basic(i, self.f[i].style, row).map(|n| (n.to_string(), true, None));
                                }
                                continue;
                            }
                        }
                    } else {
                        self.f[i].jump_phase = None;
                        self.f[i].jump_attack = None;
                    }
                    self.f[i].request = Some((n.0, n.1, (word >> 24 == 2).then_some((word >> 16) as u8)));
                }
            }
        }
        if fighting {
            for i in 0..if external { 1 } else { 2 } {
                self.branch(s, i);
            }
        }
        let posture_threat = [0, 1].map(|i| {
            let other = &self.f[1 - i];
            let motion = s.info(1 - i, &other.mot.name)?;
            let attack = motion.attack?;
            // act_rc_guard / act_rc_kamae call 0x206b80 with the opponent's
            // previous-frame snapshot. Startup and active strikes hurry the
            // posture change; recovery and standing grabs do not.
            (motion.flags & 0x4000 != 0 && !matches!(attack.hit_level, 8 | 9) && other.mot.f < motion.hit_end? as f32).then(|| motion.hit_start.unwrap_or(0) - other.mot.f as i32)
        });
        for i in 0..if external { 1 } else { 2 } {
            let f = &mut self.f[i];
            f.vm.finish_branch_frame(command_ready[i], f.request.is_some());
            self.control(s, i, fighting);
            self.turn(s, i);
        }
        if self.hs > 0 {
            self.hs -= 1;
        }
        for i in 0..if external { 1 } else { 2 } {
            self.advance_pair(s, i);
        }
        for i in 0..if external { 1 } else { 2 } {
            self.tick(s, i, posture_threat[i]);
            self.floor_contact(s, i);
            if let Some(m) = s.info(i, &self.f[i].mot.name) {
                self.f[i].crouch = m.crouching_at(self.f[i].mot.f as i32, self.f[i].mot.len);
            }
        }
        if !external {
            for i in 0..2 {
                let opponent = &self.f[1 - i];
                let opponent_flags = s.info(1 - i, &opponent.mot.name).map_or(0, |m| m.flags_at(opponent.mot.f as i32));
                let difference = s.fighters[i].attack_height - s.fighters[1 - i].attack_height;
                let f = &mut self.f[i];
                f.alignment.update(s.info(i, &f.mot.name), f.mot.f, difference, opponent_flags);
            }
            for i in 0..2 {
                let f = &self.f[i];
                let info = s.info(i, &f.mot.name);
                let mut flags = info.map_or(0, |m| m.flags);
                if f.state.free() {
                    flags &= !1;
                }
                let immediate = flags & 0xa00 != 0 || matches!(f.state, State::Hitstun | State::Falling | State::Down | State::Thrown);
                let opponent_rule = s.info(1 - i, &self.f[1 - i].mot.name).and_then(|m| m.gaze_rule);
                let enabled =
                    flags & 0x1000_0401 == 0 && !f.air && info.is_none_or(|m| m.gaze_rule != Some(0) && m.flags_a_at(f.mot.f as i32) & 0x40 == 0) && !opponent_rule.is_some_and(|rule| rule != 0);
                self.f[i].gaze.update(gaze_pose[i].0, gaze_pose[1 - i].1, enabled, immediate);
            }
        }
        if fighting {
            for (i, previous) in before.into_iter().enumerate().take(if external { 1 } else { 2 }) {
                self.apply_drinks(s, i, previous);
            }
        }
        if fighting && !external {
            for (i, previous) in before.into_iter().enumerate() {
                self.check_timed_throw(s, i, previous);
            }
        }
        if external {
            self.remember_moves(s, before, 1);
            self.build(s, 0);
            self.step_secondary(s, 1);
            self.f[0].knock = (self.f[0].knock - 1).max(0);
            self.f[0].flash = (self.f[0].flash - 1).max(0);
            return;
        }
        self.resolve(s);
        self.remember_moves(s, before, 2);
        let d = Vec3::new(self.f[0].pos.x - self.f[1].pos.x, 0.0, self.f[0].pos.z - self.f[1].pos.z).length();
        if d > 0.05 {
            self.dist = d;
        }
        self.pt += 1;
        match self.phase {
            Phase::Ready => {
                if self.pt >= 100 {
                    self.phase = Phase::Fight;
                    self.pt = 0;
                }
            }
            Phase::Fight => {
                if self.training {
                    self.time = 120 * FPS;
                }
                if self.time > 0 {
                    self.time -= 1;
                }
                if self.time == 0 {
                    let w = match self.f[0].hp.cmp(&self.f[1].hp) {
                        std::cmp::Ordering::Greater => Some(0),
                        std::cmp::Ordering::Less => Some(1),
                        std::cmp::Ordering::Equal => None,
                    };
                    self.end_round(w, "time");
                }
            }
            Phase::Ko => {
                if self.pt == 150
                    && let Some(w) = self.winner
                {
                    let mut list: Vec<String> = s.cameras.winners.get(s.fighters[w].char_id).into_iter().flatten().take(3).filter_map(|p| s.name_of(w, p.motion).map(str::to_string)).collect();
                    if list.is_empty() {
                        list = s.fighters[w].bank.motions.iter().filter(|m| m.name.contains("_SYORI_") && !m.name.ends_with("_KAO")).map(|m| m.name.clone()).collect();
                    }
                    if !list.is_empty() {
                        let k = ((self.rand() * list.len() as f32) as usize).min(list.len() - 1);
                        let n = list[k].clone();
                        self.play(s, w, &n, false, End::None, Some(State::Win));
                    }
                }
                let pose_finished = self.winner.is_none_or(|w| self.f[w].state != State::Win || self.f[w].mot.f >= self.f[w].mot.len as f32);
                if self.pt >= 330 && pose_finished {
                    if self.f.iter().any(|f| f.wins >= WINS) {
                        self.phase = Phase::Over;
                        self.pt = 0;
                    } else {
                        self.round += 1;
                        self.reset_round(s);
                    }
                }
            }
            Phase::Over => {
                if self.pt == 420 {
                    for f in &mut self.f {
                        f.wins = 0;
                    }
                    self.round = 1;
                    self.reset_round(s);
                }
            }
        }
        for f in &mut self.f {
            if (f.hp as f32) > f.hp_trail {
                f.hp_trail = f.hp as f32;
            } else {
                f.hp_trail = (f.hp_trail - 1.2).max(f.hp as f32);
            }
            if f.flash > 0 {
                f.flash -= 1;
            }
        }
        self.step_secondary(s, 2);
    }

    fn step_secondary(&mut self, s: &Setup, count: usize) {
        for i in 0..count {
            if s.fighters[i].secondary.chains.is_empty() {
                continue;
            }
            let pose = s.pose_at(i, &self.f[i], false);
            if !pose.is_empty() {
                self.f[i].secondary.step(&s.fighters[i].secondary, &pose, s.stage.floor_y, self.frame);
            }
        }
    }

    fn remember_moves(&mut self, s: &Setup, before: [f32; 2], count: usize) {
        // ctrWazaNumMemory runs after motion selection, independently of hit
        // detection. A whiff still counts; a rejected request never does.
        for (i, previous_frame) in before.into_iter().enumerate().take(count) {
            let f = &mut self.f[i];
            let motion = s.info(i, &f.mot.name).map_or(0, |m| m.id as u16);
            if f.motion_started {
                f.move_memory.started(motion, f.vm.move_number.take(), &s.fighters[i].command_motions);
            } else if f.mot.f != previous_frame {
                f.move_memory.advanced(motion, f.mot.f as i32);
            }
        }
    }

    /// Whether fighter `i`'s opponent is to the right on the screen (its pad's forward is right then).
    pub fn toward_right(&self, i: usize) -> bool {
        (self.f[1 - i].pos - self.f[i].pos).dot(self.screen_right()) > 0.0
    }

    /// Which screen direction represents the fighter's stance-relative
    /// side input (rc_read_switch's 0x400 alias).
    pub fn relative_side_down(&self, s: &Setup, i: usize) -> bool {
        self.view(s, i).side_reversed
    }

    /// Command demos compare projected body positions (ltcControlCtrl
    /// 0x31ea54), which can cross while paired animation origins stay put.
    pub fn body_toward_right(&self, s: &Setup, i: usize) -> bool {
        (s.hips(1 - i, &self.f[1 - i]) - s.hips(i, &self.f[i])).dot(self.screen_right()) > 0.0
    }

    /// The fighters' distance apart (F+0x1e0, as rob_info leaves it).
    pub fn dist(&self) -> f32 {
        self.dist
    }

    /// The camera's right on the screen: 1P on the left (the line between them, eased).
    fn screen_right(&self) -> Vec3 {
        self.dir
    }

    /// game_judge: draw, K.O., excellent, time over, ring out.
    pub fn judge(&self) -> usize {
        if self.f.iter().any(|f| f.out) {
            4
        } else if self.winner.is_none() {
            0
        } else if self.f.iter().any(|f| f.hp == 0) {
            if self.winner.is_some_and(|w| self.f[w].hp == MAX_HP) {
                2
            } else {
                1
            }
        } else {
            3
        }
    }

    fn end_round(&mut self, winner: Option<usize>, why: &str) {
        if self.phase != Phase::Fight {
            return;
        }
        self.winner = winner;
        if let Some(w) = winner {
            self.f[w].wins += 1;
        }
        self.phase = Phase::Ko;
        self.pt = 0;
        self.say(format!("round {} ends ({why}): winner {winner:?}", self.round));
    }

    /// One frame of control from the fighter's pad (fighter-relative bits).
    fn control(&mut self, s: &Setup, i: usize, fighting: bool) {
        // stun timers count down every frame (V+0x12)
        {
            let f = &mut self.f[i];
            // the lock counts down to 0 and the frame after, the victim acts again (c + lock + 1, charlogic.md
            // 2.1.0); its reaction plays on to its end unless it does (PCSX2: Lau's K_UFYARA1 under Akira's jab, lock
            // 17 of its 29 frames)
            // (a knockdown's lock stays while the victim flies and lies, and is 0 when it rises: PCSX2, Akira's K 28)
            if f.stun > 0 && !matches!(f.state, State::Falling | State::Landed | State::Down) && (f.state != State::Thrown || f.authored_down_count) {
                f.stun -= 1;
            } else if f.stun == 0 && matches!(f.state, State::Hitstun | State::Blockstun) {
                if f.state == State::Blockstun && f.pad & pad::G != 0 {
                    f.state = State::Guard;
                } else {
                    f.state = if f.crouch { State::Crouch } else { State::Stand };
                    f.mot.end = End::Stance;
                }
            }
            // rob_info (0x2016c4): the combo ends when the standing victim's
            // stun reaches zero, even while its reaction animation continues.
            if f.stun == 0 && matches!(f.state, State::Hitstun | State::Blockstun) {
                f.combo = 0;
                f.combo_damage = 0;
            }
        }
        // an attack's recovery over (type 1 recovery_end), the attacker acts again; its motion plays on to its end
        // otherwise (charlogic.md 2.1.0)
        let ends_down = self.attack_ends_down(s, i);
        let f = &mut self.f[i];
        let rec = f.recovery.or_else(|| s.info(i, &f.mot.name).and_then(|m| m.recovery_end));
        let paired = s.info(i, &f.mot.name).is_some_and(|m| m.flags & 0x30_0000 != 0);
        if matches!(f.state, State::Attack | State::Throw) && !paired && rec.is_some_and(|r| f.mot.f as i32 >= r) {
            if ends_down {
                // Recovery releases the attack, but rct_sub_rise (0x1f37a0)
                // also waits for the animation-ended bit before class 9.
                // Jeffry's running kick recovers at 57 yet retains counter
                // 63; Wolf's lariat retains 77 before down-idle counter 1.
                if rec.is_some_and(|r| f.mot.f as i32 > r.max(f.mot.len)) {
                    let from = f.mot.name.clone();
                    self.down(s, i, &from);
                    // act_rc_rise 0x207d10..0x207d6c waits out the remaining
                    // down lock, then 40 frames before an automatic rise.
                    self.f[i].down_t = 0;
                    self.f[i].down_wait = Some(40);
                    return;
                }
            } else {
                f.state = if f.crouch { State::Crouch } else { State::Stand };
            }
        }
        self.down_tick(s, i);
        if !fighting {
            // Release a held walk when the round is judged. Otherwise the
            // looping root keeps carrying the winner out during the result.
            if self.phase == Phase::Ko && self.f[i].state.free() && matches!(self.f[i].state, State::Walk | State::Guard | State::Crouch) {
                self.stance(s, i);
            }
            return;
        }
        let f = &self.f[i];
        let p = f.pad;
        if let Some((name, late)) = &f.jump_attack
            && f.jump_phase == Some(1)
            && (!late || s.info(i, name).and_then(|m| m.air).is_some_and(|a| self.landing_frames(s, i) <= a.land_frame))
        {
            let name = name.clone();
            self.f[i].jump_attack = None;
            self.f[i].request = Some((name, false, None));
        }
        // While busy, the recognizer only returns requests accepted by the
        // current follow-up script (including its wait/window checks). Those
        // requests can cancel the current attack instead of waiting for idle.
        if let Some((name, basic, locomotion)) = (self.f[i].state != State::Escape).then(|| self.f[i].request.take()).flatten()
            && (self.f[i].state.free() || matches!(self.f[i].state, State::Attack | State::Move | State::Throw | State::Down))
        {
            let st = if basic { Some(State::Move) } else { self.move_state(s, i, &name) };
            if self.play(s, i, &name, false, End::Recover, st) {
                self.f[i].locomotion = locomotion;
                if basic || !(name.contains("_SY_") || name.contains("SYAGAMI")) || name.contains("_SY_TA") {
                    self.f[i].crouch = false;
                }
                self.f[i].throw_hit = false;
                return;
            }
        }
        let f = &self.f[i];
        // com_rc_move (0x20afe0) changes a held forward dash into the
        // authored run at hit_end, while still more than two metres away.
        // It does not wait for the dash's recovery or animation end.
        if f.state == State::Move {
            let reversed = self.view(s, i).input_reversed;
            let direction = if reversed { pad::B } else { pad::F };
            // P/K+G is combined by CTRL over two samples. Its first G must
            // not cancel the run before the running attack can be selected
            // (Sarah's running K+G retains run counter 11 in the original).
            let guard_only = p & pad::G != 0 && p & (pad::P | pad::K) == 0;
            let forward_only = p & (pad::F | pad::B | pad::U | pad::D) == direction && !guard_only;
            let running = s.basic(i, f.style, 38) == Some(f.mot.name.as_str());
            let dash = s.basic(i, f.style, 22) == Some(f.mot.name.as_str());
            let distance = (f.pos - self.f[1 - i].pos).length();
            if running {
                // com_rc_move 0x20ae58 stops the run on reaching its opponent.
                if !forward_only || (distance < 1.2 && !f.back_turned) {
                    self.stance(s, i);
                }
            } else if dash
                && forward_only
                && !f.back_turned
                && s.style(i, f.style).movement == 3
                && distance > 2.0
                && s.info(i, &f.mot.name).is_some_and(|m| f.mot.f as i32 + 1 >= m.hit_end.unwrap_or(f.mot.len))
                && let Some(name) = s.basic(i, f.style, 38).map(str::to_string)
            {
                self.play(s, i, &name, true, End::None, Some(State::Move));
                self.f[i].locomotion = Some(0x40);
                return;
            }
            // com_rc_move 0x20b030: a held direction becomes ordinary
            // walking at the dash's recovery boundary. With no direction
            // the remaining dash animation continues to its authored end.
            if dash && s.info(i, &self.f[i].mot.name).is_some_and(|m| self.f[i].mot.f as i32 + 1 >= m.recovery_end.unwrap_or(self.f[i].mot.len)) {
                self.f[i].state = State::Stand;
            }
        }
        let f = &self.f[i];
        if !f.state.free() {
            return;
        }
        let reversed = self.view(s, i).input_reversed;
        let (g, d, fw, bk) = (p & pad::G != 0, p & pad::D != 0, p & if reversed { pad::B } else { pad::F } != 0, p & if reversed { pad::F } else { pad::B } != 0);
        let style = s.style(i, self.f[i].style);
        let g = g && style.guard;
        let d = d && style.movement == 3;
        self.f[i].guarding = g;
        let state = self.f[i].state;
        let crouch = s.info(i, &self.f[i].mot.name).is_some_and(|m| m.flags & 0x2000 != 0);
        let go = |fight: &mut Fight, row: usize, looped: bool, end: End, st: State| -> bool {
            match s.basic(i, fight.f[i].style, row).map(str::to_string) {
                Some(n) => fight.play(s, i, &n, looped, end, Some(st)),
                None => false,
            }
        };
        if d {
            if !crouch {
                let reverse = s.basic(i, self.f[i].style, 3) == Some(self.f[i].mot.name.as_str());
                let progress = (self.f[i].mot.len as f32 - (self.f[i].mot.f + 1.0)).max(1.0) / self.f[i].mot.len.max(1) as f32;
                if !go(self, if g { 10 } else { 2 }, false, End::Recover, State::Crouch) {
                    self.stance(s, i);
                } else if reverse && !g {
                    self.f[i].mot.f = (progress * self.f[i].mot.len as f32 - 1.0).max(0.0);
                }
            } else if g && state != State::Guard {
                let entering_guard = s.basic(i, self.f[i].style, 10) == Some(self.f[i].mot.name.as_str()) && self.f[i].mot.f < self.f[i].mot.len as f32;
                if !entering_guard {
                    go(self, 7, true, End::None, State::Guard);
                }
            } else if !g && state == State::Guard {
                self.stance(s, i);
            }
            return;
        }
        if crouch {
            let reverse = s.basic(i, self.f[i].style, 2) == Some(self.f[i].mot.name.as_str());
            let progress = (self.f[i].mot.len as f32 - (self.f[i].mot.f + 1.0)).max(1.0) / self.f[i].mot.len.max(1) as f32;
            if !go(self, 3, false, End::Recover, State::Stand) {
                self.stance(s, i);
            } else if reverse {
                // act_rc_kamae (0x20b4d8): reverse a partial crouch with
                // the corresponding progress of the standing animation.
                // Retail advances the old motion before this decision; our
                // tick follows it, hence advance the source and defer the
                // destination's first tick here.
                self.f[i].mot.f = (progress * self.f[i].mot.len as f32 - 1.0).max(0.0);
            }
            return;
        }
        if s.basic(i, self.f[i].style, 3) == Some(self.f[i].mot.name.as_str()) && self.f[i].mot.f < self.f[i].mot.len as f32 {
            return;
        }
        if g {
            if state != State::Guard {
                if !go(self, 5, false, End::None, State::Guard) {
                    go(self, 4, true, End::None, State::Guard);
                }
            } else if s.basic(i, self.f[i].style, 5) == Some(self.f[i].mot.name.as_str()) && self.f[i].mot.f >= self.f[i].mot.len as f32 {
                go(self, 4, true, End::None, State::Guard);
            }
            return;
        }
        if state == State::Guard {
            self.stance(s, i);
            return;
        }
        if (fw || bk || p & pad::U != 0) && style.movement != 0 {
            // A direction is already active during the one-frame button
            // combining delay. Retail Kage's 8P+K enters walk-U before the
            // jump request, preserving that motion's root on takeoff.
            let up = p & pad::U != 0;
            let row = if fw {
                if up {
                    16
                } else {
                    14
                }
            } else if bk {
                if up {
                    21
                } else {
                    19
                }
            } else {
                18
            };
            if s.basic(i, self.f[i].style, row).is_some_and(|n| n != self.f[i].mot.name) {
                go(self, row, true, End::None, State::Walk);
            }
            return;
        }
        if state == State::Walk {
            self.stance(s, i);
        }
    }

    /// The motion's branch list (F+0x384, run every frame before the commands: docs/move_input.md 3.1): the first record
    /// whose window holds the frame and whose inputs pass runs its pc-list; a wait (op 16, `v << 16 | 0x210` on F+field)
    /// holds the request to its frame, which then plays at once in the motion's state. Another motion drops it.
    /// (PCSX2: Kage's 6P, P let go by its frame 15, goes on to KAG_NEW_HIJI_N after hit_end + 1)
    /// History-enabled records also inspect unprocessed inputs (at most 12
    /// frames back). Fragments with unsupported operations still do not fire.
    fn branch(&mut self, s: &Setup, i: usize) {
        let f = &self.f[i];
        if !matches!(f.state, State::Attack | State::Move | State::Throw | State::Thrown) || f.branch.as_ref().is_some_and(|b| b.0 != f.mot.name) {
            self.f[i].branch = None;
            return;
        }
        let fr = f.mot.f as i32 + 1;
        if f.branch.is_none() {
            let me = self.view(s, i);
            let opponent = s.info(1 - i, &self.f[1 - i].mot.name);
            let restricted = opponent.is_some_and(|m| m.state_flags_b & 0xc_1000 != 0);
            // rct_main 0x1f5b68: the side throw's required escape direction.
            let mut toward = if opponent.is_some_and(|m| m.state_flags_b & 0x8_0000 != 0) { pad::F } else { pad::B };
            if self.f[1 - i].mot.mirror && opponent.is_some_and(|m| matches!(m.id, 0xcdd | 0xcdf)) {
                toward ^= pad::F | pad::B;
            }
            let mut attempts = f.escape_attempts;
            let fire = |b: &vf4::data::Branch, input: &ctrl::BranchInput| {
                let mut at = 0;
                let mut follow = None;
                for &[w, a] in &b.ins {
                    match w & 0xff {
                        0x10 if w & 0xffff == 0x210 => at = at.max(me.field(a, 0) as i32 + (w >> 16) as u16 as i16 as i32),
                        // rctc_frame_limit: paired continuations can both
                        // wait for and expire at hit_end (Lion's side throw).
                        0x11 if w & 0xffff == 0x211 => {
                            let limit = me.field(a, 0) as i32 + (w >> 16) as u16 as i16 as i32;
                            if fr.max(at) > limit {
                                return None;
                            }
                        }
                        0x3f => {
                            // rctc_check_nuke 0x1ef6f0: a wrong directional
                            // attempt also spends the limited counter.
                            if restricted {
                                if attempts == 0 {
                                    return None;
                                }
                                attempts -= 1;
                            }
                        }
                        4 if input.branch_direction(w >> 16) => {}
                        0x45 if input.sticky_direction((w >> 8) & 0xff) => {}
                        op @ 27..=30 => {
                            let who = if op >= 29 { self.view(s, 1 - i) } else { me };
                            let set = who.field(a, 0) & (1 << ((w >> 8) & 31)) != 0;
                            if (op == 27 || op == 29) != set {
                                return None;
                            }
                        }
                        0x46 if input.held() & toward != 0 => {}
                        12 => follow = Some(BranchFollow::Save(a)),
                        0x47 => follow = Some(BranchFollow::Clear),
                        0x3e if me.char_id == (w >> 8) & 0xff => return Some((a, at, follow)),
                        0x3e => {}
                        2 => return Some((a, at, follow)),
                        0x2d => return Some((0x1200_0000u32.wrapping_add(a), at, follow)),
                        _ => return None,
                    }
                }
                None
            };
            let branches = s.info(i, &f.mot.name).map_or(&[][..], |m| m.branches.as_slice());
            let replays = branches.iter().any(|b| b.flags & 2 != 0);
            let mut fire = fire;
            let found = f.vm.branch_inputs().find_map(|(historical, input)| {
                branches
                    .iter()
                    .filter(|b| {
                        (!historical || b.flags & 2 != 0)
                            && input.branch_hold(b.hold, b.hold_frames, &s.common.input)
                            && (b.window.0..=b.window.1).contains(&fr)
                            && b.cond.iter().all(|&c| input.input(c, &s.common.input))
                            && b.direction_pattern.as_ref().is_none_or(|pattern| f.vm.branch_pattern(pattern, &input, &me))
                    })
                    .find_map(|b| fire(b, &input))
            });
            if replays {
                self.f[i].vm.consume_branch_history();
            }
            self.f[i].branch = found.map(|(w, at, clear)| (self.f[i].mot.name.clone(), w, at, clear));
            self.f[i].escape_attempts = attempts;
        }
        let Some((_, word, at, follow)) = self.f[i].branch.clone() else { return };
        if fr < at {
            return;
        }
        self.f[i].branch = None;
        match follow {
            Some(BranchFollow::Clear) => self.f[i].vm.cancel_follow(),
            Some(BranchFollow::Save(index)) => {
                let style = self.f[i].style;
                self.f[i].vm.save_branch_follow(&s.scripts[i], style, index);
            }
            None => {}
        }
        if word >> 24 == 0x10 {
            self.throw_escape(s, i, word);
            return;
        }
        if word >> 24 == 5 {
            self.f[i].vm.nage = word;
            self.throw_connect(s, i, 0);
            return;
        }
        let name = match ctrl::resolve(word) {
            Some(Request::Motion(id)) => s.name_of(i, id).filter(|n| s.motion(i, n).is_some()).map(str::to_string),
            Some(Request::Basic(row)) => s.basic(i, self.f[i].style, row).map(str::to_string),
            None => None,
        };
        if let Some(n) = name {
            let st = if s.info(i, &n).is_some_and(|m| m.flags & 0x4000 != 0) { State::Attack } else { self.f[i].state };
            self.play(s, i, &n, false, End::Recover, Some(st));
        }
    }

    /// An attack, a throw or a move, by the motion's record.
    fn move_state(&self, s: &Setup, i: usize, name: &str) -> Option<State> {
        let info = s.info(i, name);
        let lvl = info.and_then(|m| m.attack).map_or(-1, |a| a.hit_level);
        Some(if info.is_some_and(|m| m.attack.is_some() || m.throw.is_some()) {
            if (8..=10).contains(&lvl) {
                State::Throw
            } else {
                State::Attack
            }
        } else {
            State::Move
        })
    }

    /// Evolution rob_revise (0x200830): startup tracking, active-frame
    /// facing locks and recovery turns use the motion's authored windows.
    fn turn(&mut self, s: &Setup, i: usize) {
        let info = s.info(i, &self.f[i].mot.name);
        let authored_attack = info.is_some_and(|m| m.flags & 0x4000 != 0);
        let pivot = if authored_attack { s.hips(i, &self.f[i]) } else { self.f[i].pos };
        let o = if authored_attack { s.hips(1 - i, &self.f[1 - i]) } else { self.f[1 - i].pos };
        let opponent = s.info(1 - i, &self.f[1 - i].mot.name);
        let opponent_reacting = opponent.is_some_and(|m| m.flags & 0x600 != 0 || m.flags & 0x8001 == 0x8001);
        let f = &mut self.f[i];
        let (dx, dz) = (o.x - pivot.x, o.z - pivot.z);
        // Tracking attacks (attribute 8) continually acquire the opponent;
        // ordinary attacks retain their requested heading until recovery,
        // unless the opponent is already reacting (0x20091c..0x200a40).
        let track = !authored_attack
            || opponent_reacting
            || info.is_some_and(|m| m.attack.is_some_and(|a| a.attr & 8 != 0) || m.flags & 0x0400_0000 != 0 || f.mot.f + 1.0 >= m.hit_end.unwrap_or(f.mot.len) as f32);
        if (track || f.target.is_none()) && sqrtf(dx * dx + dz * dz) > 0.2 {
            f.target = Some(atan2f(-dx, -dz));
        }
        let Some(target) = f.target else { return };
        let mut diff = wrap(target - f.yaw - f.motion_exit_turn(s, i));
        let back = 0x4800 as f32 / 65536.0 * TAU;
        f.back_turned = wrap(target - f.yaw - f.motion_exit_turn(s, i)).abs() > back;
        // Evolution rob_revise 0x200c40: free motions carrying 0x1000
        // retain their facing. Ordinary idle motions have this flag.
        let recovered = info.is_some_and(|m| f.mot.f + 1.0 >= m.recovery_end.unwrap_or(f.mot.len) as f32);
        let revise = info.map_or(0, |m| m.revise_flags_at(f.mot.f as i32 + 1));
        // rob_revise skips locked headers carrying 0x80 (0x200ad8).
        // Wall flips are non-striking Move states, but still cannot track
        // the opponent until their authored recovery window opens.
        let hold_facing = (matches!(f.state, State::Stand | State::Crouch) && info.is_some_and(|m| m.flags & 0x1000 != 0))
            || (!recovered && info.is_some_and(|m| m.flags_at(f.mot.f as i32) & 0x80 != 0))
            || revise & 1 != 0;
        let rate = if f.air
            || (authored_attack && f.mot.f == 0.0)
            || hold_facing
            || f.escape_exit_turn.is_some()
            || matches!(f.state, State::Hitstun | State::Falling | State::Landed | State::Down | State::Thrown | State::Escape | State::Ko | State::Win)
        {
            0.0
        } else if revise & 0xe != 0 {
            // pp_revise selects rob_revise_sub rates 4, 6 or 7.
            let units = if revise & 2 != 0 {
                4368.0
            } else if revise & 4 != 0 {
                1820.0
            } else {
                728.0
            };
            units * 360.0 / 65536.0
        } else if matches!(f.state, State::Guard | State::Blockstun) {
            24.0
        } else if authored_attack || matches!(f.state, State::Attack | State::Throw) {
            // Evolution play_motion clears startup bit 2 at hit_start,
            // then rob_revise selects rate 8 at hit_end. Startup attacks
            // turn at rate 2; their active frames hold the base rotation.
            let frame = f.mot.f as i32 + 1;
            if let Some(m) = info.filter(|_| authored_attack) {
                if frame >= m.hit_end.unwrap_or(f.mot.len) {
                    364.0 * 360.0 / 65536.0
                } else if frame < m.hit_start.unwrap_or(1) {
                    1456.0 * 360.0 / 65536.0
                } else {
                    0.0
                }
            } else {
                0.0
            }
        } else if f.state == State::Move && recovered {
            2184.0 * 360.0 / 65536.0
        } else if matches!(f.state, State::Move | State::Rising) {
            8.0
        } else {
            12.0
        };
        if rate == 0.0 || diff.abs() <= 0x5b as f32 / 65536.0 * TAU {
            return;
        }
        if revise & 2 == 0 && diff.abs() > back {
            diff = wrap(diff - PI);
        }
        let step = rate * PI / 180.0;
        let delta = diff.clamp(-step, step);
        // rob_revise_sub (0x200780) rotates the motion anchor around
        // its hips. Rotating only the skeleton swings a root-offset attack
        // sideways, even when its authored translation is correct.
        if authored_attack {
            let offset = turn(f.pos - pivot, delta);
            f.pos.x = pivot.x + offset.x;
            f.pos.z = pivot.z + offset.z;
        }
        f.yaw += delta;
    }

    /// play_motion's automatic paired continuations. Resolve both roles
    /// before either is ticked so an expired clinch never drops its partner.
    fn advance_pair(&mut self, s: &Setup, i: usize) {
        let f = &self.f[i];
        if !matches!(f.state, State::Throw | State::Thrown) || f.mot.f <= f.mot.len as f32 {
            return;
        }
        let next = |seat: usize| {
            let next = s.info(seat, &self.f[seat].mot.name)?.next?;
            if !next.is_request() {
                return None;
            }
            let mut counter = self.f[seat].rotation_counter;
            let word = next.advance(&mut counter);
            let name = s.name_of(seat, word & 0x7fff).or_else(|| s.name_of(1 - seat, word & 0x7fff))?;
            Some((word, s.info(seat, name)?, counter))
        };
        let Some((word, target, counter)) = next(i) else { return };
        let other = 1 - i;
        let partner = next(other);
        if target.throw.is_some() && self.f[i].state == State::Throw {
            self.f[i].rotation_counter = counter;
            if let Some((_, _, counter)) = partner {
                self.f[other].rotation_counter = counter;
            }
            self.f[i].vm.nage = 0x0500_0000 | (word & 0xffff);
            self.throw_connect(s, i, 0);
        } else {
            // A released clinch reverses the roles: the receiver's authored
            // next motion names the former thrower's release animation.
            if let Some((partner, partner_info, other_counter)) = partner
                && self.f[other].state == State::Thrown
                && partner_info.throw == Some((target.id, 0))
            {
                self.f[i].rotation_counter = counter;
                self.f[other].rotation_counter = other_counter;
                self.throw_escape(s, other, 0x1000_0000 | (partner & 0xffff));
            }
        }
    }

    /// One game frame of the fighter: the motion's time (with the air's sync), root motion on the ground, velocity
    /// (0x18e188), timeline events, the motion's end.
    fn tick(&mut self, s: &Setup, i: usize, posture_threat: Option<i32>) {
        let opponent_damage_percent = i32::from(self.f[1 - i].drinks);
        // rob_action 0x201da8 / search_shift_data_adr 0x1fcd20: retain the
        // result until its setup-10 transition frame. A zero mask also
        // matches a zero result (Shun's transition into his lying stance).
        let f = &self.f[i];
        let result = f.attack_result;
        let next = s
            .info(i, &f.mot.name)
            .and_then(|m| m.hit_links.iter().find(|(mask, _, _)| if mask & 0x40 != 0 { result == 0x40 } else { mask & result != 0 || *mask == result }))
            // rob_coma_control advances the counter before this lookup.
            .filter(|(_, frame, _)| f.mot.f as i32 + 1 >= *frame)
            .and_then(|(_, _, id)| s.name_of(i, *id))
            .map(str::to_owned);
        if let Some(name) = next {
            if result != 4 {
                self.f[i].vm.cancel_follow();
            }
            let state = self.move_state(s, i, &name);
            self.play(s, i, &name, false, End::Recover, state);
        }
        // play_motion 0x1fef40: ordinary motions also have authored
        // continuations. Lau's first tiger-claw strike must enter its second
        // motion before its follow-up input window, rather than return idle.
        // Paired roles use advance_pair so both fighters change together.
        let f = &self.f[i];
        let next = (!f.mot.looped && f.mot.f >= f.mot.len as f32 && !matches!(f.state, State::Throw | State::Thrown))
            .then(|| s.info(i, &f.mot.name).and_then(|m| m.next))
            .flatten()
            .filter(|n| n.is_request());
        if let Some(next) = next {
            let mut counter = f.rotation_counter;
            let word = next.advance(&mut counter);
            let target = s.name_of(i, word & 0x7fff).filter(|name| s.info(i, name).is_some_and(|m| m.flags & 0x30_0000 == 0)).map(str::to_owned);
            if let Some(name) = target {
                let state = f.state;
                if self.play(s, i, &name, false, End::Recover, Some(state)) {
                    self.f[i].rotation_counter = counter;
                }
            }
        }
        // a motion that does not loop plays its frames 1..=len, then what follows starts (PCSX2: Akira's jab 1079
        // frames 1..32, his stance's frame 1 the next)
        let ends_down = self.attack_ends_down(s, i);
        let f = &mut self.f[i];
        let paired_next = matches!(f.state, State::Throw | State::Thrown) && s.info(i, &f.mot.name).and_then(|m| m.next).is_some_and(|n| n.is_request());
        if !ends_down && !paired_next && !f.mot.looped && f.mot.f >= f.mot.len as f32 && f.mot.end != End::None {
            let end = f.mot.end;
            f.mot.end = End::None;
            match end {
                End::Recover | End::Stance if matches!(f.state, State::Attack | State::Throw | State::Thrown | State::Escape | State::Move | State::Crouch | State::Stand) => {
                    // act_rc_nage_main 0x209468: recovery kind 3 also
                    // applies to the thrower (e.g. Shining Wizard).
                    if f.state == State::Throw && s.info(i, &f.mot.name).is_some_and(|m| m.flags2 & 0xbf00 == 0x300) {
                        let from = f.mot.name.clone();
                        self.down(s, i, &from);
                        self.f[i].stun = 1;
                        self.f[i].down_wait = Some(40);
                    } else {
                        // An attack can finish crouching through timeline bit 13.
                        // Neutral recovery then starts the rising animation, as
                        // Kage's held Juumonji running kick does after frame 94.
                        let rise = f.crouch && f.pad & pad::D == 0 && s.style(i, f.style).movement == 3;
                        let motion = rise.then(|| s.basic(i, f.style, 3)).flatten().map(str::to_owned);
                        if let Some(name) = motion {
                            self.play(s, i, &name, false, End::Recover, Some(State::Stand));
                        } else {
                            self.stance(s, i);
                        }
                    }
                }
                End::Fall if matches!(f.state, State::Falling | State::Ko | State::Landed | State::Thrown) => {
                    let n = self.f[i].mot.name.clone();
                    self.down(s, i, &n);
                }
                End::Stance if f.state == State::Rising => self.stance(s, i),
                _ => {}
            }
        }
        // A direct jump attack with no takeoff frames first plays the basic
        // preparation. act_rc_jump changes to the attack on takeoff itself,
        // before calculating its authored flight duration/gravity.
        let preparing_jump = self.f[i].jump_phase == Some(0) || [39, 40].iter().any(|&row| s.basic(i, self.f[i].style, row) == Some(self.f[i].mot.name.as_str()));
        let takeoff =
            preparing_jump && !self.f[i].air && s.info(i, &self.f[i].mot.name).and_then(|m| m.air).is_some_and(|a| self.f[i].mot.f < a.takeoff as f32 && self.f[i].mot.f + 1.0 >= a.takeoff as f32);
        if takeoff {
            let hips = s.hips(i, &self.f[i]).y;
            if self.f[i].jump_phase.is_none() {
                self.f[i].jump_flags = if s.basic(i, self.f[i].style, 40) == Some(self.f[i].mot.name.as_str()) { 4 } else { 0 };
            }
            if let Some((name, _)) = self.f[i].jump_attack.take_if(|(_, late)| !*late) {
                let state = self.move_state(s, i, &name);
                self.play(s, i, &name, false, End::Recover, state);
            }
            self.start_jump(s, i, hips);
        }
        let floor = if self.f[i].out { s.stage.out_floor_y } else { s.stage.floor_y };
        let target_landed = self.f[i].landed && self.f[i].target_flight;
        if target_landed {
            self.f[i].pos.y = floor;
            self.f[i].vel.y = 0.0;
        }
        if self.f[i].landed && self.f[i].jump_phase == Some(1) {
            let f = &mut self.f[i];
            f.pos.y = floor;
            f.vel = Vec3::ZERO;
            f.jump_phase = Some(2);
        }
        let info = s.info(i, &self.f[i].mot.name).cloned();
        let air = info.as_ref().and_then(|m| m.air);
        let retarget = (self.f[i].air && self.f[i].jump_phase == Some(1) && self.f[i].jump_flags & 0x10 != 0)
            .then(|| info.as_ref().and_then(|m| m.jump).zip(air))
            .flatten()
            .filter(|(jump, air)| jump.frames > air.takeoff)
            .map(|(jump, air)| self.jump_target_velocity(s, i, jump.offset, (jump.frames - air.takeoff) as f32));
        let jump = [39, 40].iter().position(|&row| s.basic(i, self.f[i].style, row) == Some(self.f[i].mot.name.as_str()));
        let Some((m, _)) = s.motion(i, &self.f[i].mot.name) else { return };
        let g = s.common.gravity;
        let target_origin = info.as_ref().filter(|m| !m.targets.is_empty()).map(|_| s.hips(i, &self.f[i]));
        let posture_change = (2..14).any(|row| s.basic(i, self.f[i].style, row) == Some(self.f[i].mot.name.as_str()));
        let f = &mut self.f[i];
        let mut step = 1.0;
        if let Some(frames) = posture_threat.filter(|_| posture_change && f.state.free() && !f.mot.looped && !f.air && !f.crouch) {
            let remaining = (f.mot.len - (f.mot.f as i32 + 1)).max(0);
            // 0x206c18 uses integer division, in addition to the normal
            // animation tick. Keep the pose's last frame before its idle.
            step += if frames > 0 { remaining / frames } else { remaining } as f32;
        }
        if let (true, Some(a)) = (std::mem::take(&mut f.landed), air) {
            f.mot.f = f.mot.f.max(a.land_frame as f32 - 1.0);
        }
        let jumping = f.jump_phase.is_some() || jump.is_some();
        let landing_control = jumping || f.target_flight;
        if let (true, Some(a)) = (f.air, air)
            && ((landing_control && f.mot.f + 1.0 > a.land_win as f32) || (!landing_control && f.mot.f > a.land_win as f32 && f.vel.y < 0.0))
        {
            // frames until the root reaches floor + landing height (0x191ad0)
            let acc = g * f.gmul;
            let y = f.pos.y - (floor + a.land_h);
            let b = f.vel.y - acc / 2.0;
            let mut n = if acc <= 0.0 { 99.0 } else { ((b + sqrtf((b * b + 2.0 * acc * y).max(0.0))) / acc).round().max(0.0) };
            let rem = if landing_control {
                // rob_get_land_coma (0x1fcb30) checks the rounded flight
                // prediction, then rob_coma_control compares the candidate
                // next animation frame, including during ascent.
                let predicted = f.pos.y + n * (f.vel.y - 0.5 * (n + 1.0) * acc);
                if (predicted - a.land_h).abs() >= 0.02 {
                    n += 1.0;
                }
                a.land_frame as f32 - (f.mot.f + 1.0).floor()
            } else {
                a.land_frame as f32 - f.mot.f
            };
            step = if rem < n {
                0.0
            } else if rem > n {
                1.5
            } else {
                1.0
            };
        }
        if let Some((frames, rate)) = f.resistance_slow.as_mut() {
            step *= *rate;
            *frames = frames.saturating_sub(1);
            if *frames == 0 {
                f.resistance_slow = None;
            }
        }
        let f0 = f.mot.f;
        f.mot.f += step;
        if let (Some(info), Some(origin)) = (&info, target_origin) {
            self.target_events(s, i, info, f0, origin);
        }
        let f = &mut self.f[i];
        if f.mot.f <= s.common.jump_retarget_last_frame as f32
            && let Some(v) = retarget
        {
            f.vel.x = v.x;
            f.vel.z = v.z;
        }
        let last = (m.frames.max(1) - 1) as f32;
        let mut t = f.mot.f;
        let mut wrapped = false;
        if f.mot.looped {
            // The counter is one-based; the sampled key below is counter-1.
            // Preserve the terminal frame before wrapping back to frame 1.
            let period = m.frames.max(1) as f32;
            if t > period {
                t = (t - 1.0) % period + 1.0;
                f.mot.f = t;
                wrapped = true;
            }
        } else {
            // Clamp the one-based counter before sampling counter - 1,
            // retaining the terminal root key just as nodes() does. Clamping
            // to `last` loses one frame of dash movement and displaces both
            // fighters during the ensuing stance/body-contact transition.
            t = t.min(last + 1.0);
        }
        // the blend after a motion change moves on (mot_calc_ctrl: F+0x3bc += 1 / F+0x3c4, then the pose), the root by it
        if let Some(b) = &mut f.mot.blend {
            b.w += 1.0 / b.frames;
        }
        if f.mot.blend.as_ref().is_some_and(|b| b.w >= 1.0) {
            f.mot.blend = None;
        }
        let mut now = m.root((t - 1.0).max(0.0), f.mot.mirror);
        let mut d = if let Some(b) = f.mot.blend.as_mut() {
            // (a loop wrapping inside the blend: its start where its end was)
            if wrapped {
                let (end, st) = (m.root(last, f.mot.mirror), m.root(0.0, f.mot.mirror));
                b.root0 = [0, 1, 2].map(|k| b.root0[k] + (end[k] - st[k]) * b.w / (1.0 - b.w));
            }
            now = [0, 1, 2].map(|k| b.root0[k] * (1.0 - b.w) + now[k] * b.w);
            [0, 1, 2].map(|k| now[k] - f.mot.root_prev[k])
        } else if wrapped {
            let end = m.root(last, f.mot.mirror);
            let st = m.root(0.0, f.mot.mirror);
            [0, 1, 2].map(|k| end[k] - f.mot.root_prev[k] + now[k] - st[k])
        } else {
            [0, 1, 2].map(|k| now[k] - f.mot.root_prev[k])
        };
        f.mot.root_prev = now;
        if target_landed {
            // rob_hara_free rebases on the authored landing root. The
            // landing frame changes pose without adding that skipped root
            // interval or consuming the retained horizontal velocity.
            d = [0.0; 3];
        }
        if !f.mot.looped && f.mot.f > (f.mot.len + 1) as f32 {
            d = [0.0; 3];
        }
        let dv = turn(Vec3::new(d[0], 0.0, d[2]), f.yaw);
        let taking_off = f.launch.is_some() && !f.air && air.is_some_and(|a| a.takeoff >= 0 && f.mot.f >= a.takeoff as f32);
        if !f.air && !taking_off {
            f.pos += dv;
            // smd_air writes F+0x214 even while grounded. rob_move adds
            // it to world Z until pp_target clears it on takeoff. Active
            // position targets replace this ordinary displacement.
            if !f.target_flight && !jumping && f.movement_target.is_none() {
                f.pos.z -= g * air.map_or(0.0, |a| a.gmul - 1.0);
            }
            if let Some((destination, end, _)) = f.movement_target {
                if f.mot.f <= end as f32 {
                    let origin = target_origin.unwrap_or(f.pos);
                    let delta = (destination - origin) / (end as f32 - f.mot.f + 1.0).max(1.0);
                    f.pos += delta * Vec3::new(1.0, 0.0, 1.0);
                } else {
                    f.movement_target = None;
                }
            }
        }
        if let Some((v, last, yaw)) = f.slide {
            if f.mot.f as i32 > last {
                f.slide = None;
            } else if f.mot.f >= 2.0 {
                let root = Vec3::from(f.mot.root_prev) * Vec3::new(1.0, 0.0, 1.0);
                f.pos += turn(root, yaw) - turn(root, f.yaw);
                f.yaw = yaw;
                f.pos += v;
            }
        }
        // a launch takes off on the reaction's take-off frame (0x195978 state 1)
        if let (Some(launch), false, Some(a)) = (f.launch, f.air, air)
            && a.takeoff >= 0
            && f.mot.f >= a.takeoff as f32
        {
            // the root becomes the anchor (the motion's own at the frame before: PCSX2, Brad's VFX_TD_NORMAL takes
            // off from its frame 0's 1.016); launched bodies start at least the lowest launch height up
            f.pos.y += m.root((f0 - 1.0).clamp(0.0, last), f.mot.mirror)[1];
            f.pos.y = f.pos.y.max(floor + f.launch_min);
            f.air = true;
            f.vel = launch;
            f.ex = 0.0;
            f.launch = None;
            f.gmul = a.gmul;
        }
        // velocity: Euler with gravity in the air, a slide decaying on the ground (0.4 a frame, 0.6 when down)
        // (it lands when the last frame left the root at or under floor + the landing height: PCSX2, Brad at 4.398 of
        // 4.4 lands the frame after, the motion's landing frame shown the frame after that)
        let jump_moved = f.air && jumping;
        if jump_moved {
            // smd_target's extra acceleration is applied before displacement
            // (rob_speed_get 0x200ce4), while ordinary gravity follows it.
            // calc_land_time uses only the ordinary gravity multiplier.
            let extra = g * info.as_ref().and_then(|m| m.jump).map_or(air.map_or(0.0, |a| a.gmul - 1.0), |j| j.gmul - 1.0);
            f.vel.y -= extra;
            f.pos += f.vel;
            // Retail rob_speed_get also adds F+0x214 to world-Z displacement
            // (0x200d40..0x200d54), without changing stored Z velocity.
            // Kage's targeted jump trace verifies this small sideways drift.
            f.pos.z -= extra;
            f.vel.y -= g * f.gmul;
        }
        let landing_y = f.pos.y + if jump_moved { f.vel.y } else { 0.0 };
        // A launched body can pass its authored root height before any of
        // its limbs reach the floor. Resolve the new pose after displacement.
        let test_body = f.state == State::Falling && !f.out && air.is_some() && !s.fighters[i].spheres.is_empty();
        if f.air && (test_body || (jumping && jump.is_none()) || f.target_flight || !(f.vel.y < 0.0 && landing_y <= floor + air.map_or(0.0, |a| a.land_h))) {
            if !jump_moved {
                f.pos += f.vel;
                f.vel.y -= g * f.gmul;
            }
        } else if f.air {
            f.air = false;
            if f.jump_phase.is_some() {
                f.jump_phase = Some(2);
            }
            f.pos.y = floor;
            f.vel.y = 0.0;
            f.landed = true;
            if f.state == State::Falling {
                f.state = State::Landed;
            }
            f.mot.root_prev = m.root((air.map_or(f.mot.f, |a| f.mot.f.max(a.land_frame as f32)) - 1.0).clamp(0.0, last), f.mot.mirror);
            if let Some(from) = f.down_after_landing.take() {
                self.down(s, i, &from);
                return;
            }
        } else if !target_landed && (f.vel.x != 0.0 || f.vel.z != 0.0 || f.ex != 0.0) {
            f.pos.x += f.vel.x + f.ex;
            f.pos.z += f.vel.z;
            let k = if matches!(f.state, State::Down | State::Landed | State::Rising) { 0.6 } else { 0.4 };
            f.vel.x *= k;
            f.vel.z *= k;
            f.ex *= k;
            if f.vel.x.abs() + f.vel.z.abs() + f.ex.abs() < 1e-5 {
                (f.vel.x, f.vel.z, f.ex) = (0.0, 0.0, 0.0);
            }
        }
        // timeline type 7 sets the lying flags (0xc00) where a knocked-down body lands: no more juggles
        if let Some(info) = &info {
            let (a, b) = (f0 as i32, f.mot.f as i32);
            if info.timeline.iter().any(|e| e.kind == "set_flags_c00" && e.frame > a && e.frame <= b) && f.state == State::Falling {
                f.state = State::Landed;
            }
            // (type 12, pp_set_down_cnt 0x1fe1d0: the lock F+0x12, how long the body lies: a throw's victim motion's 10)
            if let Some(e) = info.timeline.iter().find(|e| e.kind == "b12" && e.frame > a && e.frame <= b) {
                f.stun = e.id.max(0);
                f.authored_down_count = true;
            }
            // (type 6, pp_mirror 0x1fe510: the stance turns over)
            if info.timeline.iter().filter(|e| e.kind == "toggle_side" && e.frame > a && e.frame <= b).count() % 2 == 1 {
                f.stance = !f.stance;
            }
        }
        if let Some(info) = &info {
            for e in &info.timeline {
                let crossed = if wrapped { e.frame > f0 as i32 || e.frame <= f.mot.f as i32 } else { (e.frame > f0 as i32 || (f0 == 0.0 && e.frame == 0)) && e.frame <= f.mot.f as i32 };
                if crossed {
                    match e.kind.as_str() {
                        "style" if e.id >= 0 && (e.id as usize) < s.fighters[i].basic_styles.len() => f.style = e.id as usize,
                        "face" => f.face.event(e.id),
                        "eye" => f.face.eye = e.id as u8,
                        _ => {}
                    }
                }
            }
        }
        if f.out {
            if f0 < f.mot.len as f32 && f.mot.f >= f.mot.len as f32 && !f.air {
                f.pos.y = s.stage.out_floor_y;
            }
            if let Some(event) = info.as_ref().and_then(|m| m.timeline.iter().find(|e| e.kind == "fall" && e.id >= e.frame && f.mot.f >= e.frame as f32 && f.mot.f <= e.id as f32)) {
                f.pos.y += s.stage.fall_shift / (event.id - event.frame + 1) as f32;
            }
        }
        // act_rc_nage_main / act_rc_nagerare_main mark the finished paired
        // motion with len+1 before play_motion queues its continuation.
        if matches!(f.state, State::Throw | State::Thrown) && f.mot.f >= f.mot.len as f32 && info.as_ref().and_then(|m| m.next).is_some_and(|n| n.is_request() && n.request & 0x4000_0000 != 0) {
            f.mot.f = (f.mot.len + 1) as f32;
        }
        f.face.step(info.as_ref().is_none_or(|m| m.face_motion.is_none()));
        // Type 15, pp_ex_damage 0x1fdf50: the victim plays these events;
        // each hit uses the opponent's damage percentage (including drinks)
        // before truncation, independently of the queued base impact.
        let (a, b) = (f0 as i32, f.mot.f as i32);
        // Separate recovery windows; the animations continue after control
        // returns (PCSX2: escape 41, former thrower 47, animation end 48).
        if f.state == State::Escape && b >= info.as_ref().and_then(|m| m.recovery_end).unwrap_or(f.mot.len) {
            f.state = State::Stand;
        }
        let mut ex: i32 =
            s.info(i, &f.mot.name).map_or(0, |m| m.timeline.iter().filter(|e| e.kind == "ex_damage" && e.frame > a && e.frame <= b).map(|e| e.id.max(0) * (100 + opponent_damage_percent) / 100).sum());
        if f.state == State::Thrown {
            f.throw_extra_damage += ex;
        }
        // act_rc_nagerare_main: base damage waits for the victim's type-7
        // impact frame and for landing. Changing the motion cancels this debt.
        if !f.air
            && f.throw_damage.is_some_and(|(at, _)| b >= at)
            && let Some((_, damage)) = f.throw_damage.take()
        {
            // act_rc_nagerare_main 0x208dd0: the knockdown lock is
            // half the base impact plus prior scripted damage. Hold it
            // until the paired animation releases into the down state.
            if info.as_ref().is_some_and(|m| m.flags & 0x400 != 0) {
                f.stun = (damage + f.throw_extra_damage) / 2;
            }
            f.throw_extra_damage = 0;
            ex += damage;
        }
        if ex > 0 {
            f.combo += 1;
            f.combo_damage += ex;
            f.damage_taken = f.damage_taken.saturating_add(ex as u64);
            if !self.training {
                f.hp = (f.hp - ex).max(0);
            }
            if f.hp == 0 {
                self.end_round(Some(1 - i), "K.O.");
            }
        }
    }

    fn jump_target_velocity(&self, s: &Setup, i: usize, offset: [f32; 2], duration: f32) -> Vec3 {
        let f = &self.f[i];
        let toward = f.facing_to(self.f[1 - i].pos);
        let offset = turn(Vec3::new(offset[0] * if f.mot.mirror { -1.0 } else { 1.0 }, 0.0, -offset[1]), toward);
        let mut delta = s.hips(1 - i, &self.f[1 - i]) + offset - s.hips(i, f);
        delta.y = 0.0;
        let limit = s.common.jump_max_distance.get(s.fighters[i].char_id).copied().unwrap_or(0.0);
        delta.clamp_length_max(limit) / duration
    }

    fn start_jump(&mut self, s: &Setup, i: usize, hips: f32) {
        let Some(info) = s.info(i, &self.f[i].mot.name) else { return };
        let Some(air) = info.air else { return };
        let flags = self.f[i].jump_flags;
        let duration = info.jump.filter(|j| j.frames > 0).map(|j| j.frames as f32).or_else(|| s.common.jump_airtime.get(s.fighters[i].char_id).map(|frames| frames[usize::from(flags & 4 != 0)]));
        let Some(duration) = duration.filter(|&n| n > 0.0) else { return };
        let gmul = info.jump.map_or(air.gmul, |j| j.gmul);
        let mut velocity = if flags & 0x10 != 0 {
            self.jump_target_velocity(s, i, info.jump.map_or([0.0; 2], |j| j.offset), duration)
        } else {
            let direction = if flags & 1 != 0 {
                1.0
            } else if flags & 2 != 0 {
                -1.0
            } else {
                0.0
            };
            turn(Vec3::new(0.0, 0.0, -direction * if flags & 0x20 != 0 { 0.1 } else { 0.05 }), self.f[i].yaw)
        };
        velocity.y = 0.5 * duration * s.common.gravity * gmul + (s.stage.floor_y + air.land_h - hips) / duration;
        let f = &mut self.f[i];
        f.pos.y = hips;
        f.air = true;
        f.jump_phase = Some(1);
        f.gmul = air.gmul;
        f.vel = velocity;
        f.ex = 0.0;
    }

    /// rob collision (0x202858..0x202ee8): a descending jump lands only
    /// when an eligible body sphere touches the floor and the hips are no
    /// more than 0.1 m above the authored landing height. Keep this frame's
    /// airborne placement; act_rc_jump enters its grounded phase next frame.
    fn floor_contact(&mut self, s: &Setup, i: usize) {
        let f = &self.f[i];
        let falling = f.state == State::Falling && !f.target_flight && f.jump_phase.is_none();
        if !f.air || (!falling && f.jump_phase != Some(1) && !f.target_flight) || f.vel.y >= 0.0 || f.out {
            return;
        }
        // Ordinary jumps retain their separately verified flight/anchor
        // transition above. Attack poses need the authored body contacts.
        if [39, 40].iter().any(|&row| s.basic(i, f.style, row) == Some(f.mot.name.as_str())) {
            return;
        }
        let Some(air) = s.info(i, &f.mot.name).and_then(|m| m.air) else { return };
        if f.pos.y > s.stage.floor_y + air.land_h + 0.1 {
            return;
        }
        // A below-floor root also terminates an overshoot on a fast fall.
        if !(falling && f.pos.y <= s.stage.floor_y) && !self.body_touches_floor(s, i) {
            return;
        }
        if falling {
            self.contact_pose[i] = Some(Box::new(f.clone()));
        }
        let f = &mut self.f[i];
        f.air = false;
        f.landed = true;
        if falling {
            f.pos.y = s.stage.floor_y;
            f.vel.y = 0.0;
            f.state = State::Landed;
            if let Some((m, _)) = s.motion(i, &f.mot.name) {
                f.mot.root_prev = m.root((f.mot.f.max(air.land_frame as f32) - 1.0).max(0.0), f.mot.mirror);
            }
            if let Some(from) = f.down_after_landing.take() {
                self.down(s, i, &from);
            }
        }
    }

    fn body_touches_floor(&self, s: &Setup, i: usize) -> bool {
        let joints = s.pose(i, &self.f[i]);
        let data = &s.fighters[i];
        data.spheres.iter().take(26).enumerate().any(|(k, sphere)| {
            if 0x032c_a94fu32 & (1 << k) == 0 {
                return false;
            }
            let Some(at) = data.joints.iter().position(|j| j.name == sphere.joint).and_then(|j| joints.get(j)) else { return false };
            let y = at.transform_point3(Vec3::from(sphere.offset)).y;
            (y - s.stage.floor_y).abs() <= sphere.radius + 0.01
        })
    }

    fn airborne_body(&self, s: &Setup, i: usize) -> bool {
        let f = &self.f[i];
        // rob_coli_check 0x202ef8: authored hops use the airborne contact
        // flag when their body clears the floor, without ballistic motion
        // or moving their anchor off the floor (F+0x18 bit 8 remains clear).
        f.air || s.info(i, &f.mot.name).is_some_and(|m| m.flags & 0x40 != 0 && m.flags_at(f.mot.f as i32) & 0x800 == 0 && !self.body_touches_floor(s, i))
    }

    /// The body spheres this frame (0x119cd0 / 0x11a210): centres on their joints (y kept over the floor), radii,
    /// the live attack's mask.
    fn build(&mut self, s: &Setup, i: usize) {
        let joints = s.pose_at(i, &self.f[i], false);
        self.f[i].shown = s.nodes(i, &self.f[i], false).map(|(p, r)| Box::new((p.nodes.map(|n| Mat4::from_cols_array(&n)), r)));
        let d = &s.fighters[i];
        let info = s.info(i, &self.f[i].mot.name);
        let f = &mut self.f[i];
        let atk = info.and_then(|m| m.attack);
        let hit_end = info.and_then(|m| m.hit_end).unwrap_or(f.mot.len);
        let hit_start = info.and_then(|m| m.hit_start).unwrap_or(1);
        // rcc_init (0x205b3c) requires the motion header's strike flag
        // before assigning attack spheres. Timed grabs may contain an attack
        // descriptor without this flag; their limbs remain ordinary body
        // contacts, including separation before the grab connects.
        let live = atk.is_some() && info.is_some_and(|m| m.flags & 0x4000 != 0) && matches!(f.state, State::Attack | State::Throw) && (f.mot.f as i32) < hit_end;
        // (the other stance strikes with the other limb: the reaction through au_mirror_tbl 0x56dba0)
        let limb = |r: u8| s.common.limbs.get(r as usize).map_or(0, |l| if f.mot.mirror { s.common.limbs.get(l.1).map_or(0, |m| m.0) } else { l.0 });
        f.atk = if live { atk.map_or(0, |a| limb(a.reaction)) } else { 0 };
        let grow = info.and_then(|m| m.windows).map_or(1.2, |w| if w.grow != 0.0 { w.grow } else { 1.2 });
        // rcc_init_coli_ball enlarges a body for F+0x20 bit 0x800,
        // not for every knockdown (0x400). A reaction can still be standing
        // or airborne before its timeline sets the lying flags.
        let enlarged = info.is_some_and(|m| m.flags & 0x800 != 0 || m.timeline.iter().any(|e| e.kind == "set_flags_c00" && e.frame <= f.mot.f as i32));
        let ahead = if !f.air && f.atk != 0 && f.mot.f as i32 == hit_start { s.pose_at(i, f, true) } else { Vec::new() };
        f.prev = f.cur;
        for (k, sp) in d.spheres.iter().take(26).enumerate() {
            let centre = |joints: &[Mat4]| {
                let at = d.joints.iter().position(|j| j.name == sp.joint).and_then(|j| joints.get(j)).copied().unwrap_or(Mat4::from_translation(f.pos));
                let mut c = at.transform_point3(Vec3::from(sp.offset));
                if c.y < s.stage.floor_y {
                    c.y = s.stage.floor_y + 0.0001;
                }
                c
            };
            f.cur[k] = centre(&joints);
            f.acur[k] = if !ahead.is_empty() && f.atk & (1 << k) != 0 { centre(&ahead) } else { f.cur[k] };
            let mut r = sp.radius * if enlarged { 1.3 } else { 1.0 };
            if f.atk & (1 << k) != 0 && f.mot.f as i32 >= hit_start {
                r *= grow;
            }
            if k == 3 && f.crouch {
                r *= 1.2;
            }
            f.r[k] = r;
        }
        if f.fresh {
            f.prev = f.cur;
            f.fresh = false;
        }
    }

    /// Per-frame resolution in 0x11993c's order: spheres, swept contacts, body push and leash, walls, ring-out, then
    /// the hits found before any push.
    fn resolve(&mut self, s: &Setup) {
        for i in 0..2 {
            self.build(s, i);
        }
        // 0x11a8f0: the swept test of all 26 x 26 pairs; the closest approach for the push
        let (mut n, mut dmax) = (0, 0.0f32);
        self.f[0].contact = 0;
        self.f[1].contact = 0;
        let first_active = [0, 1].map(|seat| {
            let f = &self.f[seat];
            !f.air && s.info(seat, &f.mot.name).and_then(|m| m.hit_start).is_some_and(|start| f.mot.f as i32 == start)
        });
        for i in 0..26 {
            for j in 0..26 {
                let (a, b) = (&self.f[0], &self.f[1]);
                let rr = a.r[i] + b.r[j];
                // Sweep the displayed previous/current poses. The original
                // grounded first-active-frame fixtures still need the existing
                // counter-pose approximation at activation; continuing it later
                // makes Goh's blocked kick connect too early for its follow-up.
                let atk = (a.atk >> i) & 1 != 0 || (b.atk >> j) & 1 != 0;
                let endpoints = |seat: usize, f: &Fighter, k: usize| {
                    if first_active[seat] && (f.atk >> k) & 1 != 0 {
                        (f.cur[k], f.acur[k])
                    } else {
                        (f.prev[k], f.cur[k])
                    }
                };
                let struck = atk && sweep(endpoints(0, a, i), endpoints(1, b, j), rr).is_some();
                let touch = sweep((a.prev[i], a.cur[i]), (b.prev[j], b.cur[j]), rr);
                if struck {
                    self.f[0].contact |= 1 << i;
                    self.f[1].contact |= 1 << j;
                }
                let Some((d0, bb, aa)) = touch else { continue };
                n += 1;
                if atk {
                    continue;
                }
                let t = if aa == 0.0 { 0.0 } else { -bb / aa };
                let dd = d0.dot(d0);
                let d2 = if t <= 0.0 {
                    dd
                } else if t >= 1.0 {
                    dd + bb
                } else {
                    dd + bb * t
                };
                dmax = dmax.max(sqrtf(d2.max(0.0)));
            }
        }
        let hit = [0, 1].map(|i| self.contact_ok(s, i) && self.f[i].atk & self.f[i].contact != 0);
        for (f, h) in self.f.iter_mut().zip(hit) {
            f.struck = if h { 2 } else { (f.struck - 1).max(0) };
        }
        if !self.f.iter().any(|f| f.out) {
            let before = self.f.each_ref().map(|f| f.pos);
            self.push(s, n, dmax, self.dist);
            self.leash(s);
            // rob_coli_ctrl 0x205f70..0x206010 translates the current 26
            // spheres by the body/leash correction before wall tests. These
            // corrected centres also become the next frame's sweep origins.
            for (f, previous) in self.f.iter_mut().zip(before) {
                let correction = f.pos - previous + Vec3::Y * f.collision_y;
                for centre in &mut f.cur {
                    *centre += correction;
                }
            }
        }
        for i in 0..2 {
            self.walls(s, i);
        }
        if self.phase == Phase::Fight {
            for i in 0..2 {
                if self.ringout(s, i) {
                    self.end_round(Some(1 - i), "ring out");
                    return;
                }
            }
            // both attacks are tested before either applies; the bigger damage first (0x1442c8)
            let dmg = |i: usize| s.info(i, &self.f[i].mot.name).and_then(|m| m.attack).map_or(0, |a| a.damage);
            let mut order: Vec<usize> = (0..2).filter(|&i| hit[i]).collect();
            order.sort_by_key(|&i| -dmg(i));
            for i in order {
                if matches!(self.f[i].state, State::Attack | State::Throw) {
                    self.apply_hit(s, i);
                }
            }
        }
        // the screen's right: from 1P toward 2P, eased so cross-ups turn it slowly
        let axis = Vec3::new(self.f[1].pos.x - self.f[0].pos.x, 0.0, self.f[1].pos.z - self.f[0].pos.z);
        if axis.length() > 1e-3 {
            self.dir = (self.dir + (axis.normalize() - self.dir) * 0.06).normalize_or(self.dir);
        }
        for f in &mut self.f {
            if f.knock > 0 {
                f.knock -= 1;
            }
        }
    }

    /// The registration filter (0x143f90): a live attack and what the victim is doing.
    fn contact_ok(&self, s: &Setup, i: usize) -> bool {
        let (a, d) = (&self.f[i], &self.f[1 - i]);
        if a.hit_done || !matches!(a.state, State::Attack | State::Throw) {
            return false;
        }
        let Some(info) = s.info(i, &a.mot.name) else { return false };
        let Some(atk) = info.attack else { return false };
        // rcc_attack_hit_check (0x1faa48) requires the active-strike flag.
        // Some motions carry an attack descriptor solely for a timed grab;
        // treating those as sphere hits replaces their authored throw with
        // the character's default throw before pp_chk_nage can take effect.
        if info.flags_at(a.mot.f as i32) & 0x4000 == 0 {
            return false;
        }
        // (a catch motion's "attack", attr 4, only catches: `kaeshi`)
        if atk.attr & 4 != 0 {
            return false;
        }
        // rcc_attack_hit_check 0x1faa80..0x1fab0c. Successful evade motions
        // carry 0x04000000; ordinary linear strikes cannot register on them.
        // Circular/special attributes 0x08/0x20 bypass this filter.
        if atk.attr & 0x28 == 0 && s.info(1 - i, &d.mot.name).is_some_and(|m| m.flags & 0x0400_4000 == 0x0400_0000) {
            return false;
        }
        let hs = info.hit_start.unwrap_or(1);
        let he = info.hit_end.unwrap_or(hs + 1);
        let fr = a.mot.f as i32;
        // start inclusive, end exclusive
        if fr < hs || fr >= he {
            return false;
        }
        let lvl = atk.hit_level;
        let victim = s.info(1 - i, &d.mot.name);
        // Ground reversals remain prone during their catch window even
        // though they accept commands and use the active Attack state.
        let ground_target = matches!(d.state, State::Down | State::Rising | State::Landed) || victim.is_some_and(|m| m.ground_target_at(d.mot.f as i32));
        if ground_target {
            if lvl != 11 && lvl != 13 {
                return false;
            }
        } else if lvl == 11 || lvl == 13 {
            return false;
        }
        let victim_flags_a = victim.map_or(0, |m| m.flags_a_at(d.mot.f as i32));
        // rcc_attack_hit_check 0x1facf0 / 0x1fad48: Brad's authored
        // sway/duck windows reject highs even without the crouching flag.
        let avoids_high = victim.is_some_and(|m| m.flags_c_at(d.mot.f as i32) & 1 != 0);
        if lvl == 1 && (d.crouch || avoids_high) {
            return false;
        }
        if lvl == 7 && (avoids_high || (d.crouch && victim.is_none_or(|m| m.flags & 0x4000 == 0)) || victim.and_then(|m| m.attack).is_some_and(|a| a.hit_level == 5)) {
            return false;
        }
        // rcc_attack_hit_check 0x1fab10 / 0x1fac40: standing pull-in
        // receivers remain vulnerable to the thrower's strike follow-up.
        // Only knockdown receivers require the explicit vulnerability bit.
        let protected_throw = d.state == State::Thrown && victim.is_some_and(|m| m.flags & 0x20_0400 == 0x20_0400) && victim_flags_a & 0x800 == 0;
        if protected_throw || victim_flags_a & 8 != 0 || matches!(d.state, State::Escape | State::Ko) || d.out {
            return false;
        }
        if matches!(lvl, 8 | 9) && s.common.throws.is_some() {
            return self.standing_throw_request(s, i, lvl).is_some();
        }
        !((8..=10).contains(&lvl) && (d.crouch || d.state == State::Falling))
    }

    /// Ordinary standing/crouching grabs. Paired reversals and authored
    /// continuation requests call throw_connect directly instead.
    fn standing_throw_request(&self, s: &Setup, i: usize, level: i32) -> Option<u32> {
        let rules = s.common.throws.as_ref()?;
        let a = &self.f[i];
        let info = s.info(i, &a.mot.name)?;
        rules.select(self.standing_throw_eligibility(s, i), level, a.vm.nage_slot, a.vm.nage, &info.links, |row| s.basic(i, self.f[i].style, row).and_then(|n| s.info(i, n)).map(|m| m.id))
    }

    fn standing_throw_eligibility(&self, s: &Setup, i: usize) -> u32 {
        let Some(rules) = s.common.throws.as_ref() else { return 0 };
        let (a, v) = (&self.f[i], &self.f[1 - i]);
        if self.airborne_body(s, 1 - i) || matches!(v.state, State::Falling | State::Landed | State::Rising | State::Thrown | State::Escape | State::Ko) {
            return 0;
        }
        if self.airborne_body(s, i) {
            // Authored leaping grabs (Kage/Wolf) use the second character
            // reach and hip geometry. Ordinary jumps and aerial victims
            // have additional eligibility rules, handled separately.
            if v.state == State::Down || s.info(i, &a.mot.name).is_none_or(|m| m.flags & 0x80 != 0) {
                return 0;
            }
            let hips = [s.hips(0, &self.f[0]), s.hips(1, &self.f[1])];
            let delta = hips[1 - i] - hips[i];
            let angle = |j: usize| {
                let f = &self.f[j];
                let d = hips[1 - j] - hips[j];
                ((-(atan2f(-d.x, -d.z) - f.yaw - f.motion_exit_turn(s, j)) / TAU * 65536.0).round() as i32) as i16
            };
            return rules.leaping(s.fighters[i].char_id, delta.x.hypot(delta.z), delta.y, angle(i), angle(1 - i), v.crouch);
        }
        // rob_info_calc_nage_flag uses F+0xe, including timed turns,
        // rather than the animation's unchanged base heading at F+0xc.
        let angle = |j: usize| {
            let f = &self.f[j];
            ((-(f.facing_to(self.f[1 - j].pos) - f.yaw - f.motion_exit_turn(s, j)) / TAU * 65536.0).round() as i32) as i16
        };
        if v.state == State::Down {
            return vf4::throws::Rules::grounded((a.pos - v.pos).length(), angle(1 - i), s.info(1 - i, &v.mot.name).is_some_and(|m| m.flags & 0x80_0000 != 0));
        }
        let mut eligible = rules.standing(s.fighters[i].char_id, (a.pos - v.pos).length(), angle(i), angle(1 - i), v.crouch);
        if eligible == 1 {
            // 0x20dfb0: only a front standing grab adds wall slots.
            // These eligibility bits have strict distance limits and no
            // incidence test; the CTRL command adds its own angle check.
            let walls = self.wall_probes(s, i);
            if walls[0].distance < 2.4 {
                eligible |= 0x100_0000;
            }
            if walls[2].distance < 1.5 {
                eligible |= 0x200_0000;
            }
        }
        eligible
    }

    /// Evolution pp_drink/off: authored frame, result condition, and target.
    fn apply_drinks(&mut self, s: &Setup, i: usize, previous: f32) {
        let f = &self.f[i];
        let previous = if f.motion_started { 0.0 } else { previous };
        if f.mot.f == previous {
            return;
        }
        let Some(info) = s.info(i, &f.mot.name) else { return };
        let mut change = [0i32; 2];
        for e in &info.drinks {
            let crossed =
                if f.mot.f < previous { e.frame > previous as i32 || e.frame <= f.mot.f as i32 } else { (e.frame > previous as i32 || (previous == 0.0 && e.frame == 0)) && e.frame <= f.mot.f as i32 };
            let allowed = match e.condition {
                1 => f.attack_result & 1 != 0,
                2 => f.attack_result & 0x20 != 0,
                _ => true,
            };
            if crossed && allowed {
                change[if e.opponent { 1 - i } else { i }] += e.amount;
            }
        }
        for (f, delta) in self.f.iter_mut().zip(change) {
            f.drinks = (i32::from(f.drinks) + delta).clamp(0, 40) as u8;
        }
    }

    fn check_timed_throw(&mut self, s: &Setup, i: usize, previous: f32) {
        let (a, v) = (&self.f[i], &self.f[1 - i]);
        let Some(info) = s.info(i, &a.mot.name) else { return };
        // pp_chk_nage permits authored stagger windows (F+0x24 bit 15)
        // even while ordinary hit/guard recovery would reject a grab.
        let stagger_grab = s.info(1 - i, &v.mot.name).is_some_and(|m| m.flags_a_at(v.mot.f as i32) & 0x8000 != 0);
        if info.throw_checks.is_empty() || v.hp <= 0 || v.out || (matches!(v.state, State::Hitstun | State::Blockstun) && !stagger_grab) {
            return;
        }
        let eligible = self.standing_throw_eligibility(s, i);
        let start = if a.motion_started { 0.0 } else { previous };
        let reach = if self.airborne_body(s, i) {
            let delta = s.hips(i, a) - s.hips(1 - i, v);
            delta.x.hypot(delta.z)
        } else {
            (a.pos - v.pos).length()
        };
        let Some(event) = info.throw_checks.iter().find(|e| e.frame as f32 > start && e.frame as f32 <= a.mot.f && e.eligibility & eligible != 0 && reach <= e.reach) else {
            return;
        };
        let flags = match event.alignment {
            1 => 0x1_0000,
            2 => 0x81_0000,
            3 => 0x40_0000,
            _ => 0,
        };
        self.f[i].pending_throw = Some((a.mot.name.clone(), 0x0508_0000 | flags | event.motion, event.eligibility));
    }

    /// The reaction request (Evolution's rcc_search_hit_motion, 0x1f7dc0).
    fn reaction(&self, s: &Setup, v: usize, flags: u32, group: usize, crouch: bool, airborne: bool) -> Option<(String, u32)> {
        let tables = &s.common.reactions;
        let t = tables.get((flags & 0x7f) as usize).or(tables.first())?;
        // rcc_search_hit_motion uses the body's face-up/face-down flag
        // for a prone hit, rather than its facing angle toward the attacker.
        let col = if group == PRONE {
            usize::from(s.info(v, &self.f[v].mot.name).is_some_and(|m| m.flags & 0x80_0000 != 0)) * 2
        } else {
            // 0x1f80d0..0x1f80fc: the striker's current mirror and the
            // receiver's lead leg both reverse the reaction's side column.
            usize::from((flags & 0x100 != 0) ^ self.f[1 - v].mot.mirror ^ self.f[v].stance) + if self.f[v].back_turned { 2 } else { 0 }
        };
        // rcc_search_hit_motion returns a request, not only a motion ID.
        // Its class-8 flags select grounded and other knockdown paths.
        let request = t.get(group)?.get(col).copied()?;
        let id = request & 0xffff;
        let request_flags = request & 0x00ff_0000;
        let name = s.common.reaction_names.get(&id).map(String::as_str).or_else(|| s.name_of(v, id))?;
        // Match names because base VF4 and Evolution assign different IDs
        // (normal fall: 0x208 / 0x209). Flagged requests are already explicit.
        if request_flags == 0 {
            let face_down = s.info(v, &self.f[v].mot.name).is_some_and(|m| m.flags_at(self.f[v].mot.f as i32) & 0x80_0000 != 0);
            let height = s.hips(v, &self.f[v]).y - s.stage.floor_y;
            let variant = match name {
                "VFX_TD_NORMAL" => {
                    let low = if airborne { height <= s.common.low_air_height.get(s.fighters[v].char_id).copied().unwrap_or(0.8) } else { crouch };
                    Some(usize::from(low) + 2 * usize::from(face_down))
                }
                // rcc_search_hit_motion 0x1f81b4, constant at 0x3e87e8.
                "SY_HI_B_DOWN_UT" => Some(2 + usize::from(height <= 0.65)),
                "VFX_DD_NORMALDOWN" if face_down => return s.name_of(v, id + 1).map(|n| (n.to_string(), 0)),
                _ => None,
            };
            if let Some(index) = variant {
                return Some((s.common.normal_down[index].as_deref().unwrap_or(TD_SET[index]).into(), 0));
            }
        }
        Some((name.to_string(), request_flags))
    }

    /// The knockback velocity (0x147278): energy from the damage and the attack's class, speed from the victim's
    /// weight.
    fn knock(&self, s: &Setup, a: usize, v: usize, dmg: i32, elev: f32, e_mul: f32) -> Vec3 {
        let atk = s.info(a, &self.f[a].mot.name).and_then(|m| m.attack).unwrap_or_default();
        let k = &s.common.knock;
        let cls = k.get(if atk.class == 1 { 0 } else { atk.class }).or(k.first()).copied().unwrap_or_default();
        let e = sqrtf(dmg.max(0) as f32 / 30.0) * 30.0 * 0.0025 * cls.energy_mult * e_mul;
        let w = s.common.weights.get(s.fighters[v].char_id).map_or(70.0, |w| w.0);
        let speed = sqrtf(e / (w * 0.17 + 20.0));
        // (its angle negated in the other stance)
        let angle = if self.f[a].mot.mirror { -atk.angle } else { atk.angle };
        // Attack angles use the same PS2 yaw convention as the header's
        // entry/exit turns: negate them for the native model transform.
        let dir = turn(forward(self.f[a].yaw), -(angle as f32) / 65536.0 * TAU);
        let (h, vy) = (speed * cosf(elev), speed * sinf(elev));
        Vec3::new(dir.x * h, vy, dir.z * h)
    }

    /// The attacker's recovery end by its attack's result (0 guarded, 1 hit, 2 counter hit): the type 4 record's
    /// own when not -1, clamped below the motion's length (`smd_attack_sub` 0x1ff860: F+0x2d2, `set_mot_dat`'s frame
    /// count; PCSX2: Jacky's 6P guarded recovers on 38, past its recovery_end 36) and to the next frame at least.
    fn result_recovery(&mut self, a: usize, info: &Move, result: usize) {
        let Some(w) = info.windows else { return };
        // (a counter hit's -1 falls through to the hit's: rcc_attack_result_follow2's order)
        let v = if result == 2 && w.recovery[2] < 0 { w.recovery[1] } else { w.recovery.get(result).copied().unwrap_or(-1) };
        if v < 0 {
            return;
        }
        let f = &mut self.f[a];
        f.recovery = Some(v.min(f.mot.len - 1).max(f.mot.f as i32 + 1));
    }

    /// The outcome of a hit (0x144678).
    fn apply_hit(&mut self, s: &Setup, a: usize) {
        let v = 1 - a;
        let Some(info) = s.info(a, &self.f[a].mot.name).cloned() else { return };
        let Some(atk) = info.attack else { return };
        let (lvl, fl) = (atk.hit_level, atk.flags);
        let mut dmg = self.f[a].damage.unwrap_or(atk.damage);
        let base_dmg = dmg;
        self.f[a].hit_done = true;
        // high attacks whiff over a crouching fighter
        if (lvl == 0 || lvl == 1) && self.f[v].crouch {
            self.f[a].hit_done = false;
            return;
        }
        if (8..=10).contains(&lvl) {
            if matches!(lvl, 8 | 9) && s.common.throws.is_some() {
                let Some(request) = self.standing_throw_request(s, a, lvl) else {
                    self.f[a].hit_done = false;
                    return;
                };
                self.f[a].vm.nage = request;
            }
            self.f[a].throw_hit = true;
            // At grab contact the PS2 still shows both unpaired poses.
            // Only a successful catch replaces them on the following tick.
            let poses = self.f.each_ref().map(|f| Box::new(f.clone()));
            self.throw_connect(s, a, 0);
            if self.f[v].state == State::Thrown {
                let caught_motion = poses[v].mot.name.clone();
                self.contact_pose = poses.map(Some);
                // rcc_attack_hit_sub_nage (0x1f91b8/0x1f9254) stops
                // the receiver's current voice when a grab succeeds.
                // Paired continuations do not repeat this contact event.
                self.contacts.push(vf4::sound::Contact { actor: v, motion: caught_motion, kind: vf4::sound::ContactKind::Caught });
            }
            return;
        }
        if self.kaeshi(s, a, &info, dmg) {
            return;
        }
        if self.sabaki(s, a, &info) {
            return;
        }
        // (a standing guard the attack's 0x20_0000 goes through staggers: rcc_check_guard_ta 0x1f7740 -> rcc_yoroke, the
        // guard's lock; PCSX2, Kage's GA_HAPA on the guarding dummy locks 23)
        let vf = &self.f[v];
        let broke = fl & 0x20_0000 != 0 && !vf.crouch && !vf.back_turned && (matches!(vf.state, State::Guard | State::Blockstun) || (vf.state.free() && vf.guarding));
        if self.guard(s, a, &info, lvl, fl, dmg) {
            return;
        }
        self.f[a].attack_result = 1;
        // counter hit: the victim in an attack; full before its active frames end, minor after
        let mut counter = 0;
        if matches!(self.f[v].state, State::Attack | State::Throw) {
            let vhe = s.info(v, &self.f[v].mot.name).and_then(|m| m.hit_end).unwrap_or(i32::MAX);
            counter = if (self.f[v].mot.f as i32) < vhe { 2 } else { 1 };
            dmg += if counter == 2 { dmg / 2 } else { dmg / 4 };
        }
        self.f[a].vm.attack_connected(false, counter == 2);
        self.f[a].attack_result |= if counter == 2 { 2 } else { 0 };
        self.f[a].contact_age = 0;
        let airborne = self.f[v].air || self.f[v].state == State::Falling;
        let lying = matches!(self.f[v].state, State::Landed | State::Down);
        if airborne {
            // rcc_attack_hit_sub 0x1f9898: multiply then convert toward zero.
            // The original deals 9, rather than 10, for a 12-point air hit.
            dmg = (dmg as f32 * 0.8) as i32;
        }
        let ko = !self.training && self.f[v].hp <= dmg;
        // down (`rcc_attack_hit_sub` 0x1f9aa0, efc_type = type 3 @0xc): none when the flag staggers this counter
        // (0x4000_0000 full, 0x10_0000 minor), else 0x400, 0x1000 on a full counter, 0x800, or 30 damage without 0x8000
        // (PCSX2: Lau's, Shun's and Pai's K, 0x601 / 0x416, knock the standing dummy down; Jacky's, 0x8201, do not).
        // shortcut: efc_type2 (@0x10) and the victim's F+0x1d0 / F+0x20 0x100_0000 cases are not in the pack yet
        let staggers = (fl & 0x4000_0000 != 0 && counter == 2) || (fl & 0x10_0000 != 0 && counter == 1);
        // rcc_attack_hit_sub 0x1f9990: unstable stance types 2/3 fall
        // even to a strike that ordinarily leaves a standing hit reaction.
        let unstable_stance = matches!(s.style(v, self.f[v].style).reaction, 2 | 3);
        let kd = airborne || ko || unstable_stance || (!staggers && (fl & (0x400 | 0x800) != 0 || (fl & 0x1000 != 0 && counter == 2) || (dmg >= 30 && fl & 0x8000 == 0)));
        if self.resist(s, a, &info, dmg, kd, counter == 2) {
            self.result_recovery(a, &info, if counter == 2 { 2 } else { 1 });
            return;
        }
        self.f[v].resistance_slow = None;
        self.f[v].vm.interrupt_timed();
        let crouch = self.f[v].crouch;
        let c = usize::from(crouch);
        let group = if ko {
            if counter != 0 {
                KO2
            } else {
                KO
            }
        } else if lying {
            PRONE
        } else if airborne {
            AIR
        } else if kd {
            (if counter == 2 { DOWN_CH } else { DOWN }) + c
        } else if (fl & 0x80_0000 != 0 && !crouch) || (fl & 0x100_0000 != 0 && crouch) {
            CRUSH + c
        } else {
            (if counter == 2 { COUNTER } else { NORMAL }) + c
        };
        let (mut name, reaction_flags) = self.reaction(s, v, fl, group, crouch, airborne).map_or((None, 0), |(name, flags)| (Some(name), flags));
        // juggle scaling from the 4th hit (0x191c98)
        let vf = &mut self.f[v];
        vf.combo = if airborne { vf.combo.max(1) + 1 } else { 1 };
        if vf.combo >= 4 {
            dmg = (dmg as f32 * libm::powf(0.8, (vf.combo - 3) as f32)).round() as i32;
        }
        vf.combo_damage = if vf.combo == 1 { 0 } else { vf.combo_damage } + dmg;
        vf.damage_taken = vf.damage_taken.saturating_add(dmg.max(0) as u64);
        if !self.training {
            vf.hp = (vf.hp - dmg).max(0);
        }
        vf.flash = 10;
        vf.crouch = false;
        self.result_recovery(a, &info, if counter == 2 { 2 } else { 1 });
        // hit stun (`set_dc_HIT` 0x1f68b0): type 4's, else damage x 4 / 5 + 8, at least the recovery left after the
        // first active frame when u16 8 & 2 (F+0x2d8 - F+0x2d4). Its clamps to the attacker's recovery left (+6 / -2)
        // are off under the flag word 0x737f90's 0x2000_0000 (PCSX2: Shun's 2K locks 16 where they give 24).
        let w = info.windows.unwrap_or_default();
        let mut stun = if counter == 2 { w.counter } else { w.hit };
        if stun == 0 || atk.opt & 2 != 0 {
            stun = dmg * 4 / 5 + 8;
            if atk.opt & 2 != 0 {
                let rec_end = self.f[a].recovery.or(info.recovery_end).unwrap_or(self.f[a].mot.len);
                stun = stun.max(rec_end - info.hit_start.unwrap_or(0));
            }
        }
        let down = kd || ko;
        // (a stagger, rcc_attack_hit_sub 0x1f9e10 -> rcc_yoroke, takes set_dc_GUARD's lock: PCSX2, Shun's 4K 0x1c0802d
        // locks 24 on hit and counter hit)
        let crush = (fl & 0x80_0000 != 0 && !crouch) || (fl & 0x100_0000 != 0 && crouch);
        if !down && (crush || staggers || broke) {
            stun = self.guard_lock(a, &info, lvl, base_dmg);
        }
        if name.as_deref().is_none_or(|n| s.motion(v, n).is_none()) {
            let list: &[&str] = if down { &TD_SET } else { &["K_UFYARA1", "VFX_TA_CM_YARARE"] };
            name = list.iter().find(|n| s.motion(v, n).is_some()).map(|n| n.to_string());
        }
        let name = name.unwrap_or_default();
        self.contact_pose[v] = Some(Box::new(self.f[v].clone()));
        self.play(s, v, &name, false, End::Fall, Some(if down { State::Falling } else { State::Hitstun }));
        // (rcc_set_down sets the lock too: set_dc_HIT's)
        self.f[v].stun = stun;
        // hitstop counter (no freeze: it only gates throws, escapes and the CPU) (0x147160)
        self.hs = self.hs.max((stun + 3).min(34));
        // the reaction starts facing the attacker (+0x2a4)
        if !airborne {
            self.f[v].yaw = self.f[v].facing_to(self.f[a].pos) + if self.f[v].back_turned { PI } else { 0.0 };
        }
        // knockback / launch (0x1454f8, 0x1458b0, docs/physics.md 4.4)
        let raw = atk.damage;
        if down && reaction_flags & 0x3_0000 != 0 {
            // act_rc_down 0x2082bc / 0x208308: request bits 1/0 bypass
            // ballistic launch. The lariat's 0x010204 reaction falls through
            // its authored root animation, with its anchor on the floor.
            let vf = &mut self.f[v];
            vf.launch = None;
            vf.air = false;
            vf.vel = Vec3::ZERO;
            vf.ex = 0.0;
            vf.pos.y = s.stage.floor_y;
        } else if down {
            self.f[v].juggle = if airborne { self.f[v].juggle } else { 0 } + 1;
            let k = &s.common.knock;
            let c = k.get(if atk.class == 1 { 0 } else { atk.class }).or(k.first()).copied().unwrap_or_default();
            let (mut elev, mut e_mul, mut e0) = (c.angle_normal, c.launch_normal, None);
            if let Some(&(angle, energy)) = s.common.launch.get(&name) {
                (elev, e0) = (angle, Some(energy));
            } else if lying {
                (elev, e0) = (c.angle_down_hit, Some(c.down_hit_energy));
            } else if crouch {
                (elev, e_mul) = (c.angle_crouch, c.launch_crouch);
            } else if airborne {
                (elev, e_mul) = (c.angle_airborne, c.launch_airborne);
            } else if counter == 2 {
                (elev, e_mul) = (c.angle_counter, c.launch_counter);
            }
            let juggle = self.f[v].juggle;
            if !s.common.launch.contains_key(&name) && juggle >= 2 {
                let same = self.f[a].recent.iter().filter(|x| **x == self.f[a].mot.name).count() as i32;
                elev = (elev - 0x600 * same).max(-0x3e00);
            }
            if juggle > 3 {
                elev = (elev - 0x600 * (juggle - 1)).max(if elev < -0x3e00 { 0 } else { -0x3e00 });
            }
            elev = elev.min(0x3e00);
            let a_rad = elev as f32 / 65536.0 * TAU;
            let mut kv = match e0 {
                Some(e) => {
                    let w = s.common.weights.get(s.fighters[v].char_id).map_or(70.0, |w| w.0);
                    let sp = sqrtf(e / (w * 0.17 + 20.0));
                    let angle = if self.f[a].mot.mirror { -atk.angle } else { atk.angle };
                    let d2 = turn(forward(self.f[a].yaw), -(angle as f32) / 65536.0 * TAU);
                    Vec3::new(d2.x * sp * cosf(a_rad), sp * sinf(a_rad), d2.z * sp * cosf(a_rad))
                }
                None => self.knock(s, a, v, raw, a_rad, e_mul),
            };
            if let Some(vm) = s.info(v, &name).and_then(|m| m.air).map(|a| a.vmul).filter(|&m| m != 0.0) {
                kv.y *= vm;
            }
            let vf = &mut self.f[v];
            if vf.air {
                vf.vel = kv;
                vf.launch = None;
            } else {
                vf.launch = Some(kv);
                vf.vel = Vec3::ZERO;
            }
            vf.launch_min = s.common.weights.get(s.fighters[v].char_id).map_or(1.0, |w| w.1);
        } else {
            let kv = self.knock(s, a, v, raw, 0.0, 1.0);
            let vf = &mut self.f[v];
            vf.vel = Vec3::new(kv.x, 0.0, kv.z);
            // e.x = 2 vx: the original's extra world-X slide
            vf.ex = 2.0 * kv.x;
        }
        let mn = self.f[a].mot.name.clone();
        self.contacts.push(vf4::sound::Contact { actor: a, motion: mn.clone(), kind: vf4::sound::ContactKind::Hit { counter: counter == 2 } });
        self.f[a].recent.push(mn.clone());
        if self.f[a].recent.len() > 16 {
            self.f[a].recent.remove(0);
        }
        let vf = &mut self.f[v];
        vf.knock = 20;
        vf.wall_hit = false;
        vf.breaks = down && fl & 0x2000_0000 != 0;
        vf.last_dmg = dmg;
        let stun_now = vf.stun;
        let ch = if counter == 2 { "COUNTER " } else { "" };
        self.say(format!("{} {mn} {ch}hit {dmg} -> {} {name}{} stun {stun_now}", s.fighters[a].dir, s.fighters[v].dir, if down { " (down)" } else { "" }));
        if self.f[v].hp <= 0 {
            self.end_round(Some(a), "K.O.");
        }
    }

    /// rcc_resist_check (0x1f6de0): take the authored reduced damage while
    /// continuing the defender's motion, then enable its event-gated follow-up.
    fn resist(&mut self, s: &Setup, a: usize, attack: &Move, damage: i32, knockdown: bool, counter: bool) -> bool {
        let v = 1 - a;
        let vf = &self.f[v];
        let Some(info) = s.info(v, &vf.mot.name) else { return false };
        let Some(resistance) = info.resistance else { return false };
        let frame = vf.mot.f as i32;
        let rearmed = vf.resistance_used_at.is_none_or(|used| info.timeline.iter().any(|e| e.kind == "set_bit_2c" && e.id == 3 && e.frame > used && e.frame <= frame));
        if !rearmed || info.flags_c_at(frame) & 8 == 0 || damage >= resistance.damage_limit || (resistance.reject_knockdown && knockdown) {
            return false;
        }
        let level = match attack.attack.map_or(0, |a| a.hit_level) {
            3 | 5 | 6 | 11 | 12 => 0x0400_0000,
            2 | 4 | 13 => 0x0200_0000,
            _ => 0x0100_0000,
        };
        let class = attack.kaesare.map_or(0, |k| k.0);
        if if resistance.mask == 0 { level == 0x0400_0000 } else { resistance.mask & class == 0 || resistance.mask & level == 0 } {
            return false;
        }
        let reduced = if damage > resistance.damage_floor { (damage * resistance.damage_percent / 100).max(resistance.damage_floor) } else { damage };
        if reduced >= vf.hp {
            return false;
        }
        let vf = &mut self.f[v];
        vf.resistance_used_at = Some(frame);
        vf.damage_taken = vf.damage_taken.saturating_add(reduced.max(0) as u64);
        vf.combo = 1;
        vf.combo_damage = reduced;
        vf.last_dmg = reduced;
        vf.flash = 10;
        if !self.training {
            vf.hp -= reduced;
        }
        vf.vm.resistance_succeeded();
        self.f[a].resistance_slow = (resistance.slow_frames > 0).then_some((resistance.slow_frames, resistance.slow_rate));
        let motion = self.f[a].mot.name.clone();
        self.contacts.push(vf4::sound::Contact { actor: a, motion: motion.clone(), kind: vf4::sound::ContactKind::Hit { counter } });
        self.say(format!("{} {motion} resisted by {} for {reduced}", s.fighters[a].dir, s.fighters[v].dir));
        true
    }

    /// rcc_sabaki_check (0x1f7030): a deflection changes the incoming
    /// attack's animation without inflicting damage or inventing knockback.
    fn sabaki(&mut self, s: &Setup, a: usize, attack: &Move) -> bool {
        let v = 1 - a;
        let Some(info) = s.info(v, &self.f[v].mot.name) else { return false };
        let active = info.flags_a_at(self.f[v].mot.f as i32) & 0x80_0000 != 0;
        let class = attack.kaesare.map_or(0, |k| k.0);
        if !active || class == 0 {
            return false;
        }
        let level = match attack.attack.map_or(0, |k| k.hit_level) {
            3 | 5 | 6 | 11 | 12 => 0x0400_0000,
            2 | 4 | 13 => 0x0200_0000,
            _ => 0x0100_0000,
        };
        for deflection in &info.sabaki {
            if deflection.mask & class == 0 || deflection.mask & level == 0 {
                continue;
            }
            let side = (class & 0x8000_0000 != 0) ^ self.f[a].mot.mirror ^ (deflection.relative_side && self.f[v].mot.mirror);
            let id = deflection.reactions[usize::from(side)];
            if id != 0 {
                self.f[v].vm.deflection_succeeded();
                let paired = s.name_of(v, id & 0x7fff).and_then(|name| s.info(v, name)).is_some_and(|m| m.throw.is_some());
                if paired {
                    self.f[v].deflected = Some(0x0500_0000 + id);
                } else {
                    self.f[a].deflected = Some(0x0700_0000 + id);
                    if deflection.follow != 0 {
                        self.f[v].deflected = Some(deflection.follow);
                    }
                }
                self.say(format!("{} deflected by {}", s.fighters[a].dir, s.fighters[v].dir));
                self.contacts.push(vf4::sound::Contact { actor: v, motion: self.f[v].mot.name.clone(), kind: vf4::sound::ContactKind::Deflect });
                return true;
            }
            if deflection.follow != 0 {
                self.f[v].vm.deflection_succeeded();
                self.f[v].deflected = Some(deflection.follow);
                self.contacts.push(vf4::sound::Contact { actor: v, motion: self.f[v].mot.name.clone(), kind: vf4::sound::ContactKind::Deflect });
                return true;
            }
        }
        false
    }

    /// An active catch or automatic stance parry taking the attack (`rcc_check_guard_ta` 0x1f7514 ->
    /// `rcc_kaeshi_check` 0x1f72e0): the catch's mask (type 14, F+0x320) against the attack's level and class (type 13,
    /// F+0x31c): it keeps the bits for its reversal next frame; true when caught (no hit).
    fn kaeshi(&mut self, s: &Setup, a: usize, info: &Move, dmg: i32) -> bool {
        let v = 1 - a;
        let vf = &self.f[v];
        let Some(c) = s.info(v, &vf.mot.name) else { return false };
        let fr = vf.mot.f as i32;
        // With no setup-1 override, the original initializes the window to
        // 1..motion length. Aoi's Tenchi entry relies on that default.
        let active = c.attack.is_some_and(|k| k.attr & 4 != 0) && vf.state == State::Attack && fr >= c.hit_start.unwrap_or(1) && fr < c.hit_end.unwrap_or(vf.mot.len);
        // rcc_attack_hit_sub (0x1fa330) also checks setup-24 bit 0x400,
        // independently of an attack window: Jacky's neutral auto-parry
        // and Lei-Fei's one-legged stance use this path.
        if !active && c.flags_a_at(fr) & 0x400 == 0 {
            return false;
        }
        let mask = c.kaeseru.unwrap_or(0);
        let (class, forced) = info.kaesare.unwrap_or((0, 0));
        let lvl = info.attack.map_or(0, |k| k.hit_level);
        // (the facing against the line to the attacker, in the game's 0x10000 a turn)
        let off = (wrap(vf.yaw + vf.motion_exit_turn(s, v) - vf.facing_to(self.f[a].pos)) / TAU * 65536.0) as i32;
        let bits = if mask == 0x4000_0000 {
            Some((mask, vf.vm.kaeshi))
        } else {
            let level = match lvl {
                3 | 5 | 6 | 11 | 12 => 0x0400_0000,
                2 | 4 | 13 => 0x0200_0000,
                _ => 0x0100_0000,
            };
            let mut m = level | (mask & class);
            let ok = mask & level != 0
                && mask & class != 0
                && !(s.fighters[v].char_id == 9 && class & 4 != 0 && vf.hp < 21)
                && if mask & 0x0800_0000 != 0 {
                    m |= 0x0800_0000;
                    // rcc_kaeshi_check reads F+0x1d0 bit 0 (back-facing),
                    // not the crouching bit in F+0x18. Low reversals must
                    // still work while the defender is crouched.
                    vf.back_turned && (mask & 0xc00 == 0 || !(-0x57ff..0x5800).contains(&off))
                } else {
                    !vf.back_turned && (mask & 0xc00 == 0 || (-0x2800..=0x2800).contains(&off))
                };
            // (the attack's side bit, class bit 31, against the attacker's stance F+0x306 & 0x10: PCSX2, Akira takes
            // Brad's punches with the _MIR reversals)
            if (class & 0x8000_0000 != 0) != self.f[a].stance {
                m |= 0x8000_0000;
            }
            ok.then_some((m, forced))
        };
        let Some((bits, forced)) = bits else { return false };
        self.f[v].caught = Some((bits, forced, dmg >> 1));
        // rcc_kaeshi_check (0x1f74d8) calls cv_stop for the attacker.
        self.contacts.push(vf4::sound::Contact { actor: a, motion: self.f[a].mot.name.clone(), kind: vf4::sound::ContactKind::Caught });
        let line = format!("{} {} caught by {} {}", s.fighters[a].dir, self.f[a].mot.name, s.fighters[v].dir, self.f[v].mot.name);
        self.say(line);
        true
    }

    /// The guard lock (`set_dc_GUARD` 0x146fc0): type 4's, else by damage or the recovery left, in 10..=26.
    fn guard_lock(&self, a: usize, info: &Move, lvl: i32, dmg: i32) -> i32 {
        let atk = info.attack.unwrap_or_default();
        let stun = info.windows.map_or(0, |w| w.guard);
        if stun != 0 {
            return stun;
        }
        let stun = if atk.opt & 8 == 0 {
            (if dmg >= 15 { 10 } else { 6 }) + dmg * 2 / 3
        } else {
            let gt = GT.get(lvl as usize).copied().unwrap_or([0, 0]);
            (info.recovery_end.unwrap_or(0) - self.f[a].mot.f as i32) - gt[if atk.opt & 4 != 0 { 0 } else { 1 }]
        };
        stun.clamp(10, 26)
    }

    /// The guard decision (0x1460b0 / 0x146160 / 0x146348); true when the attack was blocked.
    fn guard(&mut self, s: &Setup, a: usize, info: &Move, lvl: i32, fl: u32, dmg: i32) -> bool {
        let v = 1 - a;
        let vf = &self.f[v];
        let guarding = (matches!(vf.state, State::Guard | State::Blockstun) || (vf.state.free() && vf.guarding)) && !vf.back_turned;
        if !guarding || fl & 0x1_0000 != 0 {
            return false;
        }
        let crouch = vf.crouch;
        let blocked =
            if !crouch { !(lvl == 3 || lvl == 5 || lvl == 12) && fl & 0x20_0000 == 0 } else { lvl == 3 || lvl == 5 || lvl == 12 || lvl == 6 || ((lvl == 2 || lvl == 4) && fl & 0x2_0000 != 0) };
        if !blocked {
            return false;
        }
        let stun = self.guard_lock(a, info, lvl, dmg);
        self.f[a].attack_result = 0x20;
        self.f[a].contact_age = 0;
        self.f[a].vm.attack_connected(true, false);
        self.contacts.push(vf4::sound::Contact { actor: a, motion: self.f[a].mot.name.clone(), kind: vf4::sound::ContactKind::Guard { crouch } });
        self.result_recovery(a, info, 0);
        if (lvl == 2 || lvl == 4) && crouch && fl & 0x2_0000 != 0 {
            self.f[v].damage_taken = self.f[v].damage_taken.saturating_add((dmg / 2).max(0) as u64);
            if !self.training {
                self.f[v].hp = (self.f[v].hp - dmg / 2).max(1);
            }
        }
        let name = self.reaction(s, v, fl, GUARD + usize::from(crouch), crouch, false).map(|(name, _)| name).filter(|n| s.motion(v, n).is_some()).unwrap_or_else(|| "GU_TA_00".into());
        self.contact_pose[v] = Some(Box::new(self.f[v].clone()));
        self.play(s, v, &name, false, End::None, Some(State::Blockstun));
        self.f[v].stun = stun;
        self.hs = self.hs.max((stun + 3).min(34));
        let gk = self.knock(s, a, v, dmg, 0.0, if fl & 0x2_0000 != 0 { 0.5 } else { 1.0 });
        self.f[v].vel = Vec3::new(gk.x, 0.0, gk.z);
        self.f[v].ex = 2.0 * gk.x;
        let line = format!("{} {} guarded by {} (stun {stun})", s.fighters[a].dir, self.f[a].mot.name, s.fighters[v].dir);
        self.say(line);
        true
    }

    /// A grab connected (`rcc_attack_hit_sub_nage` 0x1f9100): the thrower plays the throw its `rctc_nage_set` kept
    /// (F+0x1fc), the victim that throw's type 6 motion, both from the next frame on and from where their hips are
    /// (PCSX2 trace3: Akira's PG_NG_MIS_00 hits on its frame 8, then AKI_ASIBR_VF3_NA / AKI_ASIBR_VF2_YA frame 1 on
    /// both, each root where it was). Base damage lands at the victim's type-7
    /// impact frame; additional hits follow its ex_damage animation events.
    fn throw_connect(&mut self, s: &Setup, a: usize, extra: i32) {
        let v = 1 - a;
        let request = std::mem::take(&mut self.f[a].vm.nage);
        let ground_alignment = request & 0x81_0000 == 0x81_0000;
        let throw = match ctrl::resolve(request) {
            Some(Request::Motion(id)) => s.name_of(a, id).filter(|n| s.motion(a, n).is_some()).map(str::to_string),
            _ => None,
        };
        let Some((throw, (victim, mut damage))) = throw.and_then(|n| Some((n.clone(), s.info(a, &n)?.throw?))) else {
            self.f[a].hit_done = false;
            return;
        };
        damage = damage * (100 + i32::from(self.f[a].drinks)) / 100;
        let Some(name) = s.name_of(a, victim).or_else(|| s.name_of(v, victim)).filter(|n| s.motion(v, n).is_some()).map(str::to_string) else {
            self.f[a].hit_done = false;
            return;
        };
        // act_rc_nage_main 0x209278..0x209380: starting on frame two,
        // the thrower aligns its anchor and heading to the receiver. The
        // receiver first applies its own motion entry/exit rotations.
        // (the thrower's motion mirrored when the two stand in different stances: PCSX2, Akira's throw on the dummy
        // (in the other stance here) kneels left knee forward and drifts to the camera's side as ours then does)
        // shortcut: the rule is read off one trace, not the code; check a same-stance throw (Brad) in PCSX2
        let st = self.f[a].stance;
        let attacker_base_change = if ground_alignment { self.f[v].yaw - self.f[a].yaw } else { 0.0 };
        if ground_alignment {
            // decide_en_command 0x20c500/0x20c5b0: these paired requests
            // clear both mirror states and adopt the downed robot's base
            // heading. Each animation then applies its own entry rotation.
            self.f[a].stance = false;
            self.f[v].stance = false;
            self.f[a].yaw = self.f[v].yaw;
            self.f[a].escape_exit_turn = Some(0.0);
        } else {
            self.f[a].stance = st != self.f[v].stance;
        }
        self.f[a].vm.throw_started();
        self.play(s, a, &throw, false, End::Recover, Some(State::Throw));
        if ground_alignment {
            let root = self.f[a].mot.root_prev;
            if let Some(b) = &mut self.f[a].mot.blend {
                let r0 = Vec3::new(root[0], 0.0, root[2]);
                let about = Mat4::from_translation(r0) * Mat4::from_rotation_y(-attacker_base_change) * Mat4::from_translation(-r0);
                *b.from = b.from.map(|n| about * n);
                b.sync_root();
            }
        }
        if !ground_alignment {
            self.f[a].stance = st;
        }
        self.f[a].hit_done = true;
        self.f[v].crouch = false;
        let entry = s.info(v, &name).filter(|m| m.flags & 0x40_0000 != 0).map_or(0.0, |m| -f32::from(m.entry_turn.unwrap_or(i16::MIN)) / 65536.0 * TAU * if self.f[v].stance { -1.0 } else { 1.0 });
        // set_motion_main / smd_init rotate the receiver from its own base.
        // Copying the thrower's yaw here breaks off-axis pull-in sequences.
        let exit = if ground_alignment { 0.0 } else { self.f[v].motion_exit_turn(s, v) };
        let victim_yaw = wrap(self.f[v].yaw + exit + entry);
        let turned = self.f[v].yaw - victim_yaw;
        self.f[v].yaw = victim_yaw;
        // act_rc_nagerare_main (0x208ec0..0x208ff0): only the authored
        // knockdown bit enters the down state. Parry receivers recover
        // standing; treating every paired reaction as a fall made them
        // lie down after Jacky's zero-damage automatic catch.
        let end = if s.info(v, &name).is_some_and(|m| m.flags & 0x400 != 0) { End::Fall } else { End::Recover };
        self.play(s, v, &name, false, end, Some(State::Thrown));
        // (the pose it blends from keeps its old facing: turned about its hips)
        let root = self.f[v].mot.root_prev;
        if let Some(b) = &mut self.f[v].mot.blend {
            let r0 = Vec3::new(root[0], 0.0, root[2]);
            let about = Mat4::from_translation(r0) * Mat4::from_rotation_y(turned) * Mat4::from_translation(-r0);
            *b.from = b.from.map(|n| about * n);
            b.sync_root();
        }
        let anchor = |i: usize| self.f[i].pos - turn(Vec3::from(self.f[i].mot.root_prev) * Vec3::new(1.0, 0.0, 1.0), self.f[i].yaw);
        // act_rc_nage_main 0x209288: request flag 1 aligns immediately.
        // Otherwise an attack-window setup (smd_basic adds flag 2) eases
        // toward the shared anchor until hit_start.
        let to = s.info(a, &throw).map_or(1, |m| if request & 0x1_0000 != 0 || (m.flags & 2 == 0 && m.hit_start.is_none()) { 2 } else { m.hit_start.unwrap_or(1) });
        self.f[a].slide = (to > 1).then(|| ((anchor(v) - anchor(a)) / (to - 1) as f32, to, victim_yaw));
        if damage != 0 {
            damage += extra;
        }
        let impact = s.info(v, &name).and_then(|m| m.throw_damage_frame).unwrap_or(1);
        self.f[v].throw_damage = Some((impact, damage.max(0)));
        let line = format!("{} throw {throw} -> {} {name} {damage}", s.fighters[a].dir, s.fighters[v].dir);
        self.say(line);
    }

    /// Evolution's class-16 paired request (decide_en_command 0x20c668).
    /// Receivers use it to escape or counter-throw; throwers also use it
    /// for continuations. All cancel the old impact/alignment.
    fn throw_escape(&mut self, s: &Setup, i: usize, word: u32) {
        let continuing = self.f[i].state == State::Throw;
        if !continuing && self.f[i].state != State::Thrown {
            return;
        }
        let o = 1 - i;
        let Some(name) = s.name_of(i, word & 0x7fff).or_else(|| s.name_of(o, word & 0x7fff)).filter(|n| s.motion(i, n).is_some()).map(str::to_string) else { return };
        let Some((partner, damage)) = s.info(i, &name).and_then(|m| m.throw) else { return };
        // Class 16 jumps directly to 0x20c840, stripping the high bit
        // without the ordinary request's mirror toggle at 0x20c800.
        let partner = partner & 0x7fff;
        let Some(other) = s.name_of(o, partner).or_else(|| s.name_of(i, partner)).filter(|n| s.motion(o, n).is_some()).map(str::to_string) else { return };
        let paired_attack = continuing || damage != 0;
        self.f[o].yaw = self.f[i].yaw;
        self.f[i].stance = self.f[o].stance;
        for (j, motion) in [(i, name), (o, other)] {
            let end = if paired_attack && j == o && s.info(j, &motion).is_some_and(|m| m.flags & 0x400 != 0) { End::Fall } else { End::Recover };
            // Class 16 explicitly supplies the base heading. Suppress the
            // previous motion's exit rotation, just as for an escape.
            self.play(s, j, &motion, false, end, Some(State::Escape));
            let f = &mut self.f[j];
            if paired_attack {
                f.state = if j == i { State::Throw } else { State::Thrown };
                if j == o {
                    f.throw_damage = Some((s.info(j, &motion).and_then(|m| m.throw_damage_frame).unwrap_or(1), damage));
                }
            } else {
                f.escape_exit_turn =
                    Some(s.info(j, &motion).filter(|m| m.flags & 0x100 != 0).map_or(0.0, |m| -f32::from(m.exit_turn.unwrap_or(i16::MIN)) / 65536.0 * TAU * if f.mot.mirror { -1.0 } else { 1.0 }));
            }
            f.slide = None;
            f.branch = None;
            f.request = None;
            f.stun = 0;
            f.vel = Vec3::ZERO;
            f.ex = 0.0;
            f.crouch = false;
            f.hit_done = true;
        }
    }

    /// The original motion lock used by Command Training's demo timer
    /// (cmtrCpudemoDisp 0x328b88). A down idle is unlocked even while the
    /// fighter is waiting to rise; a hit reaction instead waits for stun.
    pub fn motion_locked(&self, s: &Setup, i: usize) -> bool {
        let f = &self.f[i];
        if matches!(f.state, State::Hitstun | State::Blockstun) {
            return f.stun > 0;
        }
        f.air || s.info(i, &f.mot.name).map_or(!f.state.free(), |m| m.flags_at(f.mot.f as i32) & 1 != 0 && (f.mot.f as i32) < f.recovery.or(m.recovery_end).unwrap_or(f.mot.len))
    }

    /// Recovery kind 3 ends on the floor; paired throw roles have their own
    /// continuation. This is authored motion data, not a move-name rule.
    fn attack_ends_down(&self, s: &Setup, i: usize) -> bool {
        let f = &self.f[i];
        matches!(f.state, State::Attack | State::Throw) && s.info(i, &f.mot.name).is_some_and(|m| m.flags2 & 0xbf00 == 0x300 && m.flags & 0x30_0000 == 0)
    }

    /// The knockdown chain: reaction, lying, rise [G timing: the game's rises are chosen by input or the CPU].
    fn down(&mut self, s: &Setup, i: usize, from: &str) {
        if self.f[i].air {
            self.f[i].down_after_landing = Some(from.to_string());
            return;
        }
        // A completed knockout already contains its authored resting pose.
        // Entering the recoverable down idle can point the head and feet the
        // opposite way (K_UFYARAKO -> VFX_DD_KAMAE), rotating a dead body around
        // its hips. Hold the terminal reaction until the round director cuts.
        if self.f[i].hp <= 0 && self.f[i].mot.name == from && self.f[i].mot.f >= self.f[i].mot.len as f32 {
            let f = &mut self.f[i];
            f.state = State::Down;
            f.down_t = 0;
            f.combo = 0;
            f.combo_damage = 0;
            f.mot.looped = false;
            f.mot.end = End::None;
            f.vel = Vec3::ZERO;
            f.ex = 0.0;
            f.launch = None;
            return;
        }
        let thrown = self.f[i].state == State::Thrown;
        let authored_down_count = self.f[i].authored_down_count;
        // The authored motion's face-down flag also covers throws whose
        // names contain no orientation suffix (Brad's clinch finisher).
        let face_down = s.info(i, from).map_or_else(|| from.contains("UTU") || from.ends_with("_UT"), |m| m.flags & 0x80_0000 != 0);
        // (PCSX2, training: Brad lies in VFX_DD_KAMAE after VFX_TD_NORMAL, 20 frames, then VFX_DT_SONOBA rises in
        // place: a fighter that presses nothing)
        let lie = if face_down { ["VFX_DD_KAMAE_R", "VFX_DD_NORMALDOWN_R"] } else { ["VFX_DD_KAMAE", "VFX_DD_NORMALDOWN"] };
        self.f[i].state = State::Down;
        self.f[i].combo = 0;
        self.f[i].combo_damage = 0;
        let motion = s.basic(i, self.f[i].style, if face_down { 44 } else { 43 }).or_else(|| lie.iter().find(|n| s.motion(i, n).is_some()).copied());
        if let Some(n) = motion {
            let before = s.lying_axis(i, &self.f[i]);
            self.play(s, i, n, true, End::None, Some(State::Down));
            // The down idle lies one way round from the fighter's heading (feet ahead). A reaction that landed the
            // other way round (head ahead: hit from behind, or turned by a foreign push) would swing the body 180°
            // about its hips in one frame. Turn the heading instead, so the body stays where it fell.
            if let (Some(before), Some(after)) = (before, s.lying_axis(i, &self.f[i]))
                && before.dot(after) < 0.0
            {
                self.f[i].yaw = wrap(self.f[i].yaw + PI);
            }
        }
        // Normal thrown recovery waits out its damage-derived lock, then
        // the 40-frame automatic rise delay (act_rc_rise 0x207d10).
        // pp_set_down_cnt explicitly replaces that schedule: Akira's P+G
        // supplies 10 on frame 70 and its receiver rises eight frames after
        // the pair ends. Non-throw knockdown timing remains a separate path.
        let stun = self.f[i].stun;
        if thrown && !authored_down_count {
            self.f[i].down_wait = Some(40);
        }
        self.f[i].down_t = if self.f[i].hp <= 0 {
            0
        } else if thrown && stun > 0 {
            stun + 2
        } else {
            20
        };
    }

    fn down_tick(&mut self, s: &Setup, i: usize) {
        let f = &mut self.f[i];
        if f.state != State::Down || f.hp <= 0 {
            return;
        }
        if let Some(wait) = f.down_wait.as_mut() {
            if f.stun > 0 {
                f.stun -= 1;
                return;
            }
            *wait = wait.saturating_sub(1);
            if *wait > 0 {
                return;
            }
        } else {
            if f.down_t <= 0 {
                return;
            }
            f.down_t -= 1;
            if f.down_t > 0 {
                return;
            }
        }
        if self.phase != Phase::Fight {
            return;
        }
        f.stun = 0;
        let face_down = f.mot.name.ends_with("_R");
        let rise = if face_down { ["VFX_DT_SONOBA_R", "VFX_DS_UTUBUSE_RISEF"] } else { ["VFX_DT_SONOBA", "VFX_DS_AOMUKE_RISEF"] };
        // (it rises facing the way it lies: PCSX2, Lau thrown by Akira rises backing away from him)
        match rise.iter().find(|n| s.motion(i, n).is_some()) {
            Some(n) => {
                self.play(s, i, n, false, End::Stance, Some(State::Rising));
            }
            None => self.stance(s, i),
        }
    }

    /// The body push (0x11a020 + 0x11a3f8): its direction frozen inside 1.2 m so the fighters do not swap sides.
    fn push(&mut self, s: &Setup, n: i32, d: f32, dist: f32) {
        let [base, lin, quad, pair, lock, _] = s.common.push;
        let (a, b) = (&self.f[0], &self.f[1]);
        // rcc_calc_oidashi_vec (0x205878): motions with flag-B bit 0
        // recompute separation even inside the usual lock distance. This
        // lets a wall flip pass over an opponent instead of pushing forever
        // along the side from which the jump began.
        let retarget = [0, 1].iter().any(|&i| {
            let f = &self.f[i];
            s.info(i, &f.mot.name).is_some_and(|m| m.flags_b_at(f.mot.f as i32) & 1 != 0 || m.flags_at(f.mot.f as i32) & 0x40820 != 0)
        });
        if retarget || dist > lock || a.mot.f as i32 == 1 || b.mot.f as i32 == 1 {
            // rcc_calc_oidashi_vec uses the actual hips, including their
            // height difference. Flattening before normalization exaggerates
            // horizontal separation when one fighter jumps above the other.
            let v = s.hips(0, a) + a.separation_remainder - s.hips(1, b) - b.separation_remainder;
            // (the direction from 1P to 2P's other way: kept until the next unlock)
            if v.length_squared() > 1e-8 {
                self.dir_push = v.normalize();
            }
        }
        if d <= 0.0 || matches!(a.state, State::Thrown | State::Escape) || matches!(b.state, State::Thrown | State::Escape) {
            return;
        }
        // (an airborne body, F+0x18 & 8, is pushed with the other: rcc_calc_rob_coli 0x205160; PCSX2, Brad launched off
        // Akira's K moves on faster, Akira stays)
        let flat = |f: &Fighter| f.state == State::Falling && !f.air;
        let lying = |f: &Fighter| matches!(f.state, State::Down | State::Landed | State::Rising);
        // (an attacker is pushed as much as its victim: PCSX2, Akira's jab on Brad moves both anchors F+0x80 apart;
        // but not on the frames its attack connects, F+0x20 & 0x4000, tested before the airborne and down states:
        // PCSX2, Akira's jab and K, his anchor still while Brad's moves)
        let who = if a.struck > 0 || b.struck > 0 {
            if a.struck == 0 {
                1
            } else if b.struck == 0 {
                2
            } else {
                3
            }
        } else if a.air || b.air {
            // 0x205160 precedes the grounded knockdown case: a jumping
            // attacker and a victim who has not taken off split the push.
            3
        } else if flat(a) || flat(b) {
            if flat(a) {
                if flat(b) {
                    3
                } else {
                    2
                }
            } else {
                1
            }
        } else if lying(a) || lying(b) {
            if !lying(a) {
                1
            } else if !lying(b) {
                2
            } else {
                3
            }
        } else {
            3
        };
        let mut k = base;
        // rcc_calc_rob_coli 0x2051ec..0x2052cc reads class-2 request
        // flags, not motion headers: run adds .3, dash adds .1. Retail
        // excludes sideways/backward dash directions for seat 0 only.
        for (seat, fighter) in self.f.iter().enumerate() {
            if let Some(flags) = fighter.locomotion {
                if flags & 0x40 != 0 {
                    k += 0.3;
                } else if flags & 0x20 != 0 && (seat == 1 || flags & 7 == 0) {
                    k += 0.1;
                }
            }
        }
        if dist < 1.0 {
            k += quad * (1.0 - dist) * (1.0 - dist) + lin * (1.0 - dist) + pair * n as f32;
        }
        let k = k.clamp(0.05, 1.0);
        let full = self.dir_push * if who == 3 { d * 0.5 } else { d };
        let mut p = full * k;
        // rcc_calc_rob_coli stores the unapplied part at collision+0x31c;
        // the next direction calculation includes it (0x2058c8).
        let remainder = (full - p) * Vec3::new(1.0, if a.air && b.air { 1.0 } else { 0.0 }, 1.0);
        // rcc_rob_move_matrix 0x2026d8 updates anchor/hips X and Z only.
        // Its temporary joint-matrix Y correction for two airborne bodies
        // must not change ballistic height or delay the landing frame.
        let joint_y = if a.air && b.air { p.y } else { 0.0 };
        p.y = 0.0;
        if who & 1 != 0 {
            self.f[0].pos += p;
            self.f[0].collision_y = joint_y;
            self.f[0].separation_remainder = remainder;
        }
        if who & 2 != 0 {
            self.f[1].pos -= p;
            self.f[1].collision_y = -joint_y;
            self.f[1].separation_remainder = -remainder;
        }
    }

    /// The leash (0x11ac50): fighters more than 8 m apart are pulled back together.
    fn leash(&mut self, s: &Setup) {
        let max = s.common.push[5];
        let d = Vec3::new(self.f[1].pos.x - self.f[0].pos.x, 0.0, self.f[1].pos.z - self.f[0].pos.z);
        let len = d.length();
        if max <= 0.0 || len < max {
            return;
        }
        let d = d * ((max - len) / len);
        self.f[0].pos -= d * 0.5;
        self.f[1].pos += d * 0.5;
    }

    /// Fences (0x11b5c4): the body spheres pushed back inside; a fighter knocked into one plays a wall hit [V/G].
    fn walls(&mut self, s: &Setup, i: usize) {
        if !s.stage.walled {
            return;
        }
        const WALL_SET: [usize; 16] = [0, 1, 2, 3, 7, 8, 12, 13, 15, 16, 18, 19, 21, 22, 24, 25];
        let f = &self.f[i];
        if f.out {
            return;
        }
        let (mut px, mut pz) = (0.0f32, 0.0f32);
        let mut main = None;
        let mut largest = 0.0;
        for wall in &s.stage.walls {
            if self.broken[wall.segment] {
                continue;
            }
            for k in WALL_SET {
                let push = wall.push(f.cur[k], f.prev[k], f.r[k]);
                if push.x.abs() > px.abs() {
                    px = push.x;
                }
                if push.z.abs() > pz.abs() {
                    pz = push.z;
                }
                if push.length_squared() > largest {
                    largest = push.length_squared();
                    main = Some(wall);
                }
            }
        }
        let Some(wall) = main else { return };
        let breaking = wall.breakable && f.breaks && f.knock > 0 && !f.wall_hit;
        if breaking {
            self.broken[wall.segment] = true;
            self.say(format!("{} breaks the fence", s.fighters[i].dir));
        }
        let f = &mut self.f[i];
        if f.movement_target.is_some_and(|(_, _, wall)| wall) {
            f.movement_target = None;
        }
        f.pos.x += px;
        f.pos.z += pz;
        for c in &mut f.cur {
            c.x += px;
            c.z += pz;
        }
        f.vel.x = 0.0;
        f.vel.z = 0.0;
        f.slide = None;
        f.launch = None;
        // a wall hit while knocked back: the reaction by the side of the body that hits [V tables, G side]
        if f.knock > 0 && !f.wall_hit {
            f.wall_hit = true;
            f.knock = 0;
            let n = Vec3::new(px, 0.0, pz).normalize_or_zero();
            let fw = forward(f.yaw);
            let right = Vec3::new(-fw.z, 0.0, fw.x);
            let (back, side) = (fw.dot(n), right.dot(n));
            let q = if back > 0.7 {
                0
            } else if back < -0.7 {
                2
            } else if side > 0.0 {
                3
            } else {
                1
            };
            let standing = matches!(f.state, State::Hitstun | State::Blockstun);
            let light = f.last_dmg < 21;
            let t = &s.common.collision["wall_hit_motions"];
            let tab = t.as_object().and_then(|o| o.iter().find(|(key, _)| key.starts_with(if standing { "standing" } else { "air/down" })).map(|(_, value)| value));
            let row = tab.map(|t| &t[format!("q{q}")]);
            let name = row.and_then(|r| r[if standing && !light { 1 } else { 0 }]["name"].as_str()).map(str::to_string);
            if let Some(n) = name.filter(|n| s.motion(i, n).is_some()) {
                let down = !standing;
                self.f[i].air = false;
                self.f[i].pos.y = s.stage.floor_y;
                self.f[i].vel = Vec3::ZERO;
                self.play(s, i, &n, false, if down { End::Fall } else { End::Stance }, Some(if down { State::Falling } else { State::Hitstun }));
                self.f[i].break_rebound = breaking;
                self.f[i].stun = if standing { self.f[i].mot.len } else { 0 };
                self.say(format!("{} wall hit {n}", s.fighters[i].dir));
            }
        }
    }

    /// Ring-out (0x11c3b0): a low body sphere outside the ring floor (open stages) [V/G].
    fn ringout(&mut self, s: &Setup, i: usize) -> bool {
        const PROBE_SET: [usize; 14] = [0, 1, 2, 3, 6, 8, 11, 13, 15, 18, 19, 21, 24, 25];
        let Some([x0, x1, z0, z1]) = s.stage.ring else { return false };
        let f = &self.f[i];
        if f.out || f.break_rebound {
            return false;
        }
        let hanging = PROBE_SET.iter().any(|&k| {
            let c = f.cur[k];
            (c.x < x0 || c.x > x1 || c.z < z0 || c.z > z1) && c.y <= s.stage.floor_y + f.r[k] + 0.01
        });
        if !hanging {
            return false;
        }
        let down = matches!(f.state, State::Falling | State::Landed | State::Down | State::Rising | State::Thrown);
        // facing the edge: the front entry, facing away: the back one
        let out = if f.pos.x.abs() > f.pos.z.abs() { Vec3::new(f.pos.x.signum(), 0.0, 0.0) } else { Vec3::new(0.0, 0.0, f.pos.z.signum()) };
        let facing = forward(f.yaw).dot(out) > 0.0;
        let name = s.stage.ringout.get(ringout_entry(down, f.mot.name.contains("UTU"), facing)).cloned();
        self.f[i].out = true;
        self.f[i].air = false;
        self.f[i].pos.y = s.stage.floor_y;
        self.f[i].launch = None;
        self.f[i].vel = Vec3::ZERO;
        self.f[i].slide = None;
        self.f[i].knock = 0;
        self.f[i].down_after_landing = None;
        if let Some(n) = name.filter(|n| s.motion(i, n).is_some()) {
            self.f[i].yaw = atan2f(-out.x, -out.z) + if facing { 0.0 } else { PI };
            self.play(s, i, &n, false, End::None, Some(State::Ko));
            if let Some(m) = s.info(i, &n).filter(|m| m.flags & 0x80 != 0) {
                let (horizontal, vertical) = m.ringout_speed.unwrap_or((0.03, 0.0));
                self.f[i].launch = Some(out * horizontal + Vec3::Y * vertical * s.common.gravity);
                self.f[i].launch_min = 0.0;
            }
        }
        self.say(format!("{} ring out", s.fighters[i].dir));
        true
    }

    /// The state hash of the fight (determinism tests, replays): every fighter's place, motion, frame and health.
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |bytes: &[u8]| {
            for b in bytes {
                h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        for f in &self.f {
            for v in [f.pos.x, f.pos.y, f.pos.z, f.yaw, f.mot.f] {
                add(&v.to_bits().to_le_bytes());
            }
            add(f.mot.name.as_bytes());
            add(&(f.style as u32).to_le_bytes());
            add(&[f.drinks]);
            add(&f.hp.to_le_bytes());
            add(&f.combo_damage.to_le_bytes());
            add(&f.damage_taken.to_le_bytes());
        }
        add(&self.time.to_le_bytes());
        add(&[u8::from(self.training)]);
        h
    }
}

#[cfg(test)]
mod tests {
    use super::{Stage, Wall, PI};
    use crate::virtua_fighter::vf4;
    use glam::Vec3;

    #[test]
    fn equal_motion_keeps_existing_contact_but_cannot_close_a_gap() {
        for delta in [Vec3::ZERO, Vec3::Y + Vec3::Z] {
            let held = (Vec3::ZERO, delta);
            let other = |x| (Vec3::X * x, Vec3::X * x + delta);
            assert!(super::sweep(held, other(0.1), 0.2).is_some());
            assert!(super::sweep(held, other(0.2), 0.2).is_some());
            assert!(super::sweep(held, other(0.201), 0.2).is_none());
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn body_separation_keeps_sweep_origins_on_the_visible_fighters() {
        let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
        let mut s = vf4::setup(std::path::Path::new(&root), ["AKI", "DUR"], "TRA1").unwrap();
        // Isolate translation from world-space head tracking, which is
        // sampled again by the renderer after collision resolution.
        for fighter in &mut s.fighters {
            for motion in fighter.moves.values_mut() {
                motion.gaze_rule = Some(0);
            }
        }
        let mut fight = super::Fight::training(&s);
        fight.place(&s, 0.4);
        let initial = fight.f.each_ref().map(|f| f.pos);
        for _ in 0..8 {
            fight.step(&s, [super::Buttons::default(); 2]);
            for (seat, f) in fight.f.iter().enumerate() {
                let pose = s.pose(seat, f);
                for (k, sphere) in s.fighters[seat].spheres.iter().enumerate() {
                    let joint = s.fighters[seat].joints.iter().position(|j| j.name == sphere.joint).unwrap();
                    let mut visible = pose[joint].transform_point3(Vec3::from(sphere.offset));
                    if visible.y < s.stage.floor_y {
                        visible.y = s.stage.floor_y + 0.0001;
                    }
                    assert!(f.cur[k].distance(visible) < 0.00001, "frame {} seat {seat} sphere {k}", fight.frame);
                }
            }
        }
        assert!(fight.f.iter().zip(initial).any(|(f, start)| f.pos.distance(start) > 0.01), "must exercise actual body separation");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn evolution_normal_falls_use_stance_height_and_body_orientation() {
        let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
        let mut s = vf4::setup(std::path::Path::new(&root), ["AKI", "DUR"], "TRA1").unwrap();
        // rcc_search_hit_motion 0x1f8118..0x1f8228, USA Evolution.
        // The old 0x208/0xca sentinels refer to different motions here.
        for (request, crouch, air, face_down, height, expected) in [
            (521, false, false, false, 1.0, "VFX_TD_NORMAL"),
            (521, true, false, false, 1.0, "VFX_SD_NORMAL"),
            (521, false, false, true, 1.0, "VFX_AIR_DOWN_UT"),
            (521, true, false, true, 1.0, "VFX_AD_NORMAL_R"),
            (521, false, true, false, 0.849, "VFX_SD_NORMAL"),
            (521, true, true, false, 0.851, "VFX_TD_NORMAL"),
            (521, false, true, true, 0.849, "VFX_AD_NORMAL_R"),
            (521, false, true, true, 0.851, "VFX_AIR_DOWN_UT"),
            (203, false, true, false, 0.649, "VFX_AD_NORMAL_R"),
            (203, false, true, false, 0.651, "VFX_AIR_DOWN_UT"),
            (319, false, false, false, 0.2, "VFX_DD_NORMALDOWN"),
            (319, false, false, true, 0.2, "VFX_DD_NORMALDOWN_R"),
            (520, true, false, false, 0.2, "VFX_TD_LL_NORMAL"),
            (0x10209, true, false, true, 0.2, "VFX_TD_NORMAL"),
        ] {
            let mut fight = super::Fight::training(&s);
            assert!(fight.set_training_down(&s, 1, face_down));
            fight.f[1].air = air;
            fight.f[1].pos.y += height - (s.hips(1, &fight.f[1]).y - s.stage.floor_y);
            s.common.reactions[0][super::DOWN] = [request; 4];
            let got = fight.reaction(&s, 1, 0, super::DOWN, crouch, air).unwrap();
            assert_eq!(got, (expected.into(), request & 0xff0000), "request {request:#x}, crouch={crouch}, air={air}, face_down={face_down}, height={height}");
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn brad_high_avoidance_uses_authored_windows_without_disabling_mids() {
        let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
        let mut s = vf4::setup(std::path::Path::new(&root), ["AKI", "MUE"], "TRA1").unwrap();
        let jab = s.fighters[0].names[&1079].clone();
        let mut fight = super::Fight::training(&s);
        assert!(fight.start(&s, 0, &jab));
        fight.f[0].mot.f = s.info(0, &jab).unwrap().hit_start.unwrap() as f32;
        for (id, first, end) in [(6101, 5, 14), (6144, 1, 7), (6200, 1, 7), (6201, 1, 7), (6203, 10, 15)] {
            let motion = s.fighters[1].names[&id].clone();
            assert!(fight.start(&s, 1, &motion));
            fight.f[1].crouch = false;
            for frame in [first - 1, first, end - 1, end] {
                fight.f[1].mot.f = frame as f32;
                for level in [1, 2, 7] {
                    s.fighters[0].moves.get_mut(&jab).unwrap().attack.as_mut().unwrap().hit_level = level;
                    let vulnerable = level == 2 || frame < first || frame >= end;
                    assert_eq!(fight.contact_ok(&s, 0), vulnerable, "motion {id}, frame {frame}, level {level}");
                }
            }
        }
    }

    #[test]
    fn wall_probes_follow_original_hip_rays_and_ignore_broken_panels() {
        let wall = Wall { normal: Vec3::NEG_X, d: -5.05, min: Vec3::new(5.05, 4.0, -5.05), max: Vec3::new(5.05, 7.1, 5.05), segment: 8, breakable: true };
        let stage = Stage { walls: vec![wall], ..Default::default() };
        // Live Jacky 133, frame 30182, Dural: F+0x8c and F+0xe.
        // Original backward ray distance 0.5592 m, angle approximately 0.
        let origin = Vec3::new(4.4908, 5.1064, -0.0345);
        let broken = [false; 24];
        let probes = stage.wall_probes(origin, PI / 2.0, &broken);
        assert!((probes[2].distance - 0.5592).abs() < 0.0001);
        assert_eq!(probes[2].angle, 0);
        assert_eq!(probes[0].distance, 20.0);
        // A 45-degree approach has a longer ray and cannot pass CTRL's
        // 22.5-degree wall command condition.
        let diagonal = stage.wall_probes(origin, PI / 4.0, &broken)[2];
        assert!((diagonal.distance - 0.7908).abs() < 0.0001);
        assert_eq!(diagonal.angle, 0x2000);
        assert_eq!(stage.wall_probes(origin + Vec3::Y * 3.0, PI / 2.0, &broken)[2].distance, 20.0);
        assert_eq!(stage.wall_probes(origin + Vec3::Z * 6.0, PI / 2.0, &broken)[2].distance, 20.0);
        let mut broken = broken;
        broken[8] = true;
        assert_eq!(stage.wall_probes(origin, PI / 2.0, &broken)[2].distance, 20.0);
    }

    /// PCSX2 vf4conv10 on ROME: the +x side's segment 8 is z -2..0, 9 is z 0..2; a gap there is not the next one.
    #[test]
    fn fence_segments_are_2_m() {
        let at = |x, z| super::fence_segment(glam::Vec3::new(x, 0.0, z));
        assert_ne!(at(5.85, -1.0), at(5.85, 1.0));
        assert_eq!(at(5.85, 0.5), at(5.85, 1.5));
        assert_ne!(at(5.85, 1.5), at(5.85, 2.5));
        assert_ne!(at(-5.85, 1.0), at(5.85, 1.0));
    }

    /// tests/evo_ps2_moves.json "ringouts": on NOH Aoi, facing away from the edge, standing -> entry 1, down -> entry 5.
    #[test]
    fn ringout_entries_are_the_ps2s() {
        assert_eq!(super::ringout_entry(false, false, false), 1);
        assert_eq!(super::ringout_entry(true, false, false), 5);
    }

    /// Akira's AKI_SY_PU_MOUKO (damage 35; 22 at 1.55 m, 30 at 0.9, 35 at 0.85) as PCSX2 dealt it by distance.
    #[test]
    fn damage_by_distance_is_the_ps2s() {
        for (d, dmg) in [(2.02, 22), (1.40, 23), (1.33, 24), (1.21, 26), (1.15, 26)] {
            assert_eq!(super::dist_damage(35, (22, 30, 1.55, 0.9, 0.85), d), dmg, "{d}");
        }
    }
}
