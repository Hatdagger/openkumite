//! TEKKEN FORCE in Tekken 4 (game mode 9, 0x2A9878): one stage of the four (arenas 12-15, the pack's
//! `t4/force/stage_NN.json`), its script run as the game's manager runs it (FM = *(gp-0x56C8), 0x25E790 its frame):
//! the player against the soldiers the script places ([`kumite_sim::t4::melee`]: actor 0 the player, 1 the stage's
//! boss, 2.. the soldiers' records), the timer, score and kills, the camera turning toward the script's look point.
//!
//! The main [`T4Fight`] shows the player and the boss, [`Force::pairs`] the soldiers two by two (each pair a fight of
//! the soldiers' models, rebuilt when a record takes another type).
//!
//! Co-op (OpenKumite's own, as Tekken 3's Force): 2P..4P join beside the lead ([`T4Fight::force_join`]), actors after
//! the records, drawn as more pairs; the camera and the triggers follow the first player standing, the stage is lost
//! once all are down.
//!
//! The stage's doors ([`Object`]): shut at the start, opened (event 5) and closed (event 6) by the script, each moving
//! over its motion's frames with its nodes and its walls (0x202158, 0x201D50).
//!
//! Items currently lie where they fall. Some barrier events and trigger conditions are still incomplete.

use super::*;
use crate::tekken;
use kumite_sim::detmath::DetMath;
use kumite_sim::t4::melee::Melee;
use kumite_sim::t4::Fighter;

/// The ending's soldiers' kneel, soldier list 0's move 806 (a 250-frame loop), then 807 (200 frames) and 808 (120) up
/// to their CPU (PCSX2 job t4force3).
const KNEEL: u32 = 806;
/// Their rise: frames from their placing (PCSX2 job t4force3: 4232 to 4283).
/// shortcut: measured once, not read from code (the CPU leaves the kneel; nothing in the ending's frame 0x263F90 does);
/// upgrade with the CPU's rule
const RISE: u16 = 4232;

/// The soldiers' records (FM+0xC, 13 of 0x20: the boss's place among them is its own here).
pub const RECORDS: usize = 12;
/// The items that may lie at once (FM+0x1C0's pool, 0x25E1D0); an event placing one more places none.
pub const ITEMS: usize = 10;
/// Co-op's leash: the most a living player strays from their middle (mm; 1P's camera pair is at most 3000 long).
const COOP_LEASH: f32 = 1500.0;
/// A soldier waits to be placed while another stands this near its point (mm, 0x25F298).
const CROWD: f32 = 800.0;
/// The timer's cap (frames, 0x25D750).
const TIME_CAP: u32 = 5999;
/// The camera's turn toward the look point at most this a frame (radians, FM+0x1DFC).
const TURN: f32 = 0.0698;
/// An item is picked up within this (mm², 0x25DB40).
const PICKUP: f32 = 476_100.0;
/// A record is freed this long after its soldier fell (frames).
const FREED: u16 = 180;
/// Where a record's body waits unplaced (mm; far from the stage and from each other).
const PARKED: f32 = 1.0e6;
/// SET GAME DIFFICULTY (0x197C18): MEDIUM, as VS against the CPU.
const DIFFICULTY: usize = 1;

/// A stage's script and places (`stage_NN.json`, src/force.rs of ok_tekken4_converter).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Stage {
    pub arena: usize,
    pub areas: Vec<Area>,
    pub points: Vec<Point>,
    pub start: Vec<List>,
    pub triggers: Vec<List>,
    #[serde(default)]
    pub objects: Vec<Object>,
    /// The doors' sound (SE 0x110C on stage 1, 0x110D on 3 and 4; none on 2).
    #[serde(default)]
    pub door_sound: Option<DoorSound>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DoorSound {
    pub file: String,
    pub volume: f32,
}

/// The ending after ALL STAGE CLEAR (`t4/force/ending.json`, ok_tekken4_converter's force.rs `ending`): the roll's
/// table (kind, text, colour, gap), its dedication, the CAST's lines and the scene's points.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Ending {
    pub credits: Vec<(u16, String, u16, u16)>,
    pub dedication: [String; 2],
    pub stages: Vec<String>,
    pub not_fought: String,
    pub no_move: String,
    pub starring: String,
    pub boss: Point,
    pub player: Point,
    pub soldiers: Vec<Point>,
    pub speed: f32,
}

/// A moving object (MHO's 0x80-byte objects, 0x20A730; src/force.rs `objects`): its id (events 5 / 6 name it), its
/// quads in the walls (`t4_quads` indices, placed shut), the nodes moving with it, its motions (opening, closing) and the
/// pivot a turn is about.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Object {
    pub id: i16,
    pub quads: Vec<usize>,
    pub nodes: Vec<u32>,
    pub open: Option<Motion>,
    pub close: Option<Motion>,
    pub pivot: [f32; 3],
}

/// A motion (0x311AB0's: mm, radians about x, y, z), over `frames`.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Motion {
    #[serde(rename = "move")]
    pub shift: [f32; 3],
    pub turn: [f32; 3],
    pub frames: i16,
}

/// An object as it stands (its record's +0x5C bit 0, +0x5D, its motion's +0x28, +0x2A): state 0 opening, 1 closing, 2
/// open, 3 shut, from its shut place moved by `shift` and turned `turn` about y round its pivot.
#[derive(Clone, Debug, Default)]
pub struct Door {
    pub state: u8,
    left: i16,
    pub shift: [f32; 3],
    pub turn: f32,
}

impl Door {
    /// Its place from its shut one (mm; for drawing its nodes).
    pub fn place(&self, o: &Object) -> glam::Mat4 {
        let p = Vec3::from(o.pivot);
        glam::Mat4::from_translation(p) * glam::Mat4::from_rotation_y(self.turn) * glam::Mat4::from_translation(Vec3::from(self.shift) - p)
    }

    /// Point `q` of its shut place where it stands now (the same as [`Door::place`], by `detmath`).
    fn at(&self, o: &Object, q: [f32; 3], w: f32) -> [f32; 3] {
        let (s, c) = self.turn.dsin_cos();
        let d = [q[0] + w * (self.shift[0] - o.pivot[0]), q[1] + w * self.shift[1], q[2] + w * (self.shift[2] - o.pivot[2])];
        [c * d[0] + s * d[2] + w * o.pivot[0], d[1], c * d[2] - s * d[0] + w * o.pivot[2]]
    }
}

/// A trigger area: the rectangle of half sizes `half` (x, z) about `at`, turned by `angle` (radians).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Area {
    pub id: u32,
    pub at: [f32; 3],
    pub half: [f32; 3],
    pub angle: f32,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Point {
    pub id: u16,
    pub at: [f32; 3],
    /// 0x10000 a turn.
    pub facing: u16,
}

/// A list node: its subs run while the player stands in area `area` (the start list's once).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct List {
    pub area: u16,
    pub subs: Vec<Sub>,
}

/// Events run when every condition `when` (kind, then u16 +4, +6, +8, +0xA) holds, `times` times (0: every frame).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Sub {
    pub times: u16,
    pub when: Vec<[u16; 5]>,
    pub events: Vec<Event>,
}

/// An event (0x44 bytes, 0x25F7B0's switch): its point, its u16 at +4, +6, +0xA .. +0x1C ([`Event::at`]), its name.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Event {
    pub kind: u16,
    pub point: u16,
    pub w: [u16; 12],
    pub name: String,
}

impl Event {
    /// The u16 at node offset `o` (+4, +6, +0xA .. +0x1C).
    pub fn at(&self, o: usize) -> u16 {
        let k = match o {
            4 => 0,
            6 => 1,
            o => (o.saturating_sub(0xA) / 2) + 2,
        };
        self.w.get(k).copied().unwrap_or(0)
    }
}

/// A soldier's record (FM+0xC, 0x20 bytes; 0x25D750 its frame).
#[derive(Clone, Debug)]
pub struct Enemy {
    /// Its spawn event (type +0xC, health +0x10, score +0x12, CPU level +0x18, delay +0x1A, time bonus +0x1C).
    pub event: Event,
    pub placed: bool,
    pub dead: bool,
    /// +0x14: frames since it was placed or fell.
    pub since: u16,
    /// +0x16: the score it gives, falling a point a frame to a tenth.
    pub score: u16,
    /// +0x18: frames since its spawn.
    pub counter: u16,
    /// Its body's +0x2E4: frames since placed (0x19A2C8, 0x1B0900).
    pub age: u16,
    /// The name of 1P's move that felled it (its +0x144, 0x25D750: 1P's +0x140 then), for the CAST.
    by: Option<String>,
}

/// An item on the floor (FM+0x1C0, 0x90 bytes each: 0x25DB40): kind 0-2 LIFE UP, 3 CHARGE, 4 BONUS.
#[derive(Clone, Debug)]
pub struct Item {
    pub kind: u16,
    pub amount: u16,
    pub at: [f32; 3],
    /// Frames left (0: for ever).
    pub left: u16,
    /// Frames on the floor: its turn (0x25DEC8: 0.05 rad a frame about y from none, 0x1D5D60).
    pub age: u16,
}

/// A popup: kind 0 a struck soldier's 10 points at `at` (FM+0x1B50's list, 20 at most with the time bonuses:
/// 0x25D158; rising 20 mm a frame, 30 frames, 0x25D1B8), 1 a TIME BONUS of `value` seconds on line 100 + 20 x (`row`
/// % 8) (0x25F6A8, 64 frames), 2 + k an item of kind k taken at `at` (0x25DB40 state 1: LIFE UP of `value`,
/// CHARGE, BONUS; rising 20 mm a frame, 60 frames).
#[derive(Clone, Debug)]
pub struct Popup {
    pub kind: u8,
    pub value: u16,
    pub at: [f32; 3],
    pub left: u16,
    pub row: u16,
}

#[derive(Clone)]
pub struct Force {
    pub stage: Arc<Stage>,
    /// The five soldier types' models and lists.
    kinds: Vec<(Arc<Character>, Arc<MoveList>)>,
    /// A type's model with another's list (type, list, the list on the model's skeleton and size), made at a placing.
    mixed: Vec<(usize, usize, Arc<MoveList>)>,
    /// The soldiers' bodies two by two (records 2k, 2k + 1) with a separate visibility flag per record.
    pub pairs: Vec<T4Fight>,
    pub melee: Melee,
    /// Each record's soldier (actor 2 + k).
    pub enemies: Vec<Option<Enemy>>,
    /// The free records (FM+0x1AC: taken from the front by 0x25D6C0, put back at the end by 0x25D638) and the taken,
    /// the last taken first (FM+0x1B0).
    free: std::collections::VecDeque<usize>,
    active: Vec<usize>,
    /// Each list node's subs' runs left (start list, trigger list).
    left: [Vec<Vec<u16>>; 2],
    pub flags: [u16; 5],
    pub kills: u32,
    since_kill: u32,
    pub frames: u32,
    /// Frames left (gp-0x6B0C).
    pub timer: u32,
    /// The timer written back to this each frame before its count (a side-by-side run against a PCSX2 cheat holding it).
    pub hold_timer: Option<u32>,
    pub score: u32,
    /// The floor under the lead at its level (mm): the fight camera's 0.
    ground: f32,
    /// The CHAIN (gp-0x536c) and its frames left (gp-0x5368 / FM+0x1DE0, 0x80 at each link); its line's slide
    /// (FM+0x1DE4: 240 at the start, in and out 20 a frame) and white flash (FM+0x1DE6: 0x80 at each link, 8 off a
    /// frame once in), 0x25D1B8.
    pub chain: u32,
    pub chain_left: u32,
    pub chain_x: i16,
    pub chain_flash: i16,
    pub look: [f32; 3],
    yaw: f32,
    /// 1P's foe +0x68 (0x1B3938): an actor, none the phantom (FM+0x7E0) standing at `ghost`; the foe it is to take
    /// (gp-0x5374) and the one it goes round a wall toward (gp-0x5370).
    foe: Option<usize>,
    pending: Option<Option<usize>>,
    detour: Option<usize>,
    ghost: [f32; 3],
    /// The points 0x25CE80 picks from (FM+0x1B5C's first and count: the scripts' kind 1 events' points, each once).
    path: Vec<[f32; 3]>,
    /// Where the last soldier fell (FM+0x1760).
    fell: [f32; 3],
    pub items: Vec<Item>,
    /// The items picked up by kind (FM+0x1DC6), tallied at the stage's clear (0x2648E8).
    pub taken: [u32; 5],
    /// The boss placed (FM+0x1758).
    pub boss: bool,
    /// The boss's song on (FM+0x1E00): stage 4's (index 15) once its boss's move +0x14 is 0x9FFD (0x261510 plays
    /// ARENA, 0x223838(0xC)).
    pub song: bool,
    /// The stage's fog off (gp-0x5714, event 14; 0 at the stage's start, 0x25EB40): 0x2534D0 takes 255 at its far end.
    pub fog_off: bool,
    /// Frames the name line stays off (FM+0x1DB4: event 22 sets it, 0 for ever (-1), 23 clears it; one off a frame,
    /// 0x260DB0; 0x261A78 draws none while set). shortcut: 0x19F398 also reads it for 1P's pad (t4forcere's to port)
    pub hold: i32,
    /// The boss's move last frame (its entrance camera starts with a move).
    boss_move: u32,
    /// The boss's +0x2E4: 0 at its placing (0x19A3E0 -> 0x199FA0), one more a frame (0x1B0900, a halfword).
    boss_age: u16,
    /// The stage's end: cleared or lost.
    pub over: Option<bool>,
    pub popups: Vec<Popup>,
    /// The TIME BONUS popups shown (FM+0x1B58: their next line; 0 once the last is gone).
    bonuses: u16,
    /// The players' actors: 1P's 0, then 2P..4P's as they join (OpenKumite's own co-op, after the records).
    pub players: Vec<usize>,
    /// Each [`Stage::objects`]' state, the closes waiting (FM+0x1DE8: id, frames + 1; four at most) and the walls with
    /// every door shut.
    pub doors: Vec<Door>,
    closing: Vec<(i16, u16)>,
    shut: Arc<[kumite_sim::t4::Wall]>,
    /// The ending's scene ([`T4Fight::force_ending`]): the boss the lead, nothing over.
    pub ending: bool,
    /// The ending's soldiers' frames from their placing to their rise.
    rise: Vec<u16>,
    /// The drawn camera ([`Follow`]).
    follow: Follow,
    group: Option<GroupView>,
    /// FOV sampled with this frame's eye and target, before advancing the key.
    entrance_fov: Option<f32>,
    /// The CAST's lines of the stage (0x263938, 180 frames after each fell): its name and the move that felled it.
    pub cast: Vec<(String, Option<String>)>,
    /// The move that felled the boss (0x263B88: its +0x144).
    pub boss_by: Option<String>,
    /// 1P's move and the COMMAND LIST name it took (+0x140, 0x1B26B0), while in it.
    said: Option<(u32, String)>,
}

/// Co-op only. Keep the last simulation step's framing so the render rate
/// cannot change how quickly the camera moves or zooms.
#[derive(Clone, Copy)]
struct GroupView {
    eye: Vec3,
    aim: Vec3,
    fov: f32,
}

/// TEKKEN FORCE's drawn camera (stages and ending): the camera manager 0x2CB280 in mode 2 (0x21EFC0 -> 0x21C938, its slot +0x270) with
/// row 0 of 0x1CCC0B0 (PCSX2 job t4force3 #5: 3250 behind the lead from its foe, 1560 up; the look-at 2000 ahead,
/// 1000 up; turned 35 to 40 degrees off that line; eased 0.05 / 0.03 a frame; 46.5 degrees across).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Follow {
    eye: [f32; 3],
    at: [f32; 3],
    /// The foe followed (+0x54), the one held (+0x58) and the frames it stays held (+0x5C).
    foe: Option<usize>,
    held: usize,
    hold: u32,
    /// The followed point eased (0x1CCC090) and the last direction (0x1CCC0A0).
    point: [f32; 3],
    dir: [f32; 2],
}

/// [`Follow`]'s field of view (row +0x14, degrees across).
pub const FOLLOW_FOV: f32 = 46.5;

impl Follow {
    /// A frame of 0x21C938: `a` the lead's point, `foe` its foe (`phantom`: the game's phantom foe FM+0x7E0, 0x25CBE0),
    /// `body` an actor's point and whether it has health, `floor` the floor's height under a point.
    fn step(&mut self, a: [f32; 3], foe: usize, phantom: bool, body: impl Fn(usize) -> ([f32; 3], bool), floor: impl Fn([f32; 3]) -> f32) {
        let first = self.foe.is_none();
        // (a new foe: the one held stays 15 frames (row +0x40) while the last has health, none for the phantom)
        if let Some(was) = self.foe.filter(|&f| f != foe) {
            self.hold = if !phantom && body(was).1 { 15 } else { 0 };
        }
        self.foe = Some(foe);
        if self.hold > 0 && !first {
            self.hold -= 1;
        } else {
            self.held = foe;
        }
        let t = body(self.held).0;
        // (the point eased toward the last by row +0x38 (2) %, +0x3C (30) for the phantom)
        let k = if phantom { 30.0 } else { 2.0 } * 0.01;
        if !first {
            for i in [0, 2] {
                self.point[i] = t[i] + (self.point[i] - t[i]) * k;
            }
        } else {
            self.point = t;
        }
        let (dx, dz) = (a[0] - self.point[0], a[2] - self.point[2]);
        let n2 = dx * dx + dz * dz;
        if n2 >= 300_000.0 || self.dir == [0.0; 2] {
            let n = n2.sqrt().max(1.0);
            self.dir = [dx / n, dz / n];
        }
        let d = self.dir;
        let mut eye = [a[0] + d[0] * 3250.0, 0.0, a[2] + d[1] * 3250.0];
        let at = [a[0] - d[0] * 2000.0, 0.0, a[2] - d[1] * 2000.0];
        // (the game's heights kept over its 0, ours always: its floors over it)
        eye[1] = floor(a) + 1560.0;
        let at = [at[0], floor(at) + 1000.0, at[2]];
        // (turned about the look-at: the last frame's view kept while it is 35 to 40 degrees (row +0xC, +0x10) off
        // this one's line, else turned to the nearer bound)
        let (ex, ez) = (eye[0] - at[0], eye[2] - at[2]);
        let far = (ex * ex + ez * ez).sqrt();
        let (vx, vz) = if first { (ex, ez) } else { (self.eye[0] - self.at[0], self.eye[2] - self.at[2]) };
        let off = wrap(vz.datan2(vx) - ez.datan2(ex)).to_degrees();
        let turn = if off < -40.0 {
            -40.0 - off
        } else if off > -35.0 {
            -35.0 - off
        } else {
            0.0
        };
        let r = vz.datan2(vx) + turn.to_radians();
        eye = [at[0] + r.dcos() * far, eye[1], at[2] + r.dsin() * far];
        if first {
            (self.eye, self.at) = (eye, at);
            return;
        }
        // (0x21E4E8: the look-at 0.05 of the way, the eye about it by its length 0.05 and its angles 0.03 of the
        // way in 65536ths of a turn, cut toward 0)
        let polar = |e: [f32; 3], t: [f32; 3]| {
            let v = [e[0] - t[0], e[1] - t[1], e[2] - t[2]];
            let flat = (v[0] * v[0] + v[2] * v[2]).sqrt();
            let turn = |r: f32| (r * 65536.0 / std::f32::consts::TAU) as i32;
            ((flat * flat + v[1] * v[1]).sqrt(), turn(v[0].datan2(v[2])), turn(v[1].datan2(flat)))
        };
        let (ln, yn, pn) = polar(eye, at);
        let (lo, yo, po) = polar(self.eye, self.at);
        let step = |n: i32, o: i32| o + (((n - o + 0x8000).rem_euclid(0x10000) - 0x8000) as f32 * 0.03) as i32;
        let (len, yaw, pitch) = (ln * 0.05 + lo * 0.95, step(yn, yo), step(pn, po));
        let r = |u: i32| u as f32 * std::f32::consts::TAU / 65536.0;
        let at = std::array::from_fn(|i| at[i] * 0.05 + self.at[i] * 0.95);
        let flat = len * r(pitch).dcos();
        self.eye = [at[0] + flat * r(yaw).dsin(), at[1] + len * r(pitch).dsin(), at[2] + flat * r(yaw).dcos()];
        self.at = at;
    }
}

/// `r` into -pi..pi.
fn wrap(r: f32) -> f32 {
    let t = std::f32::consts::TAU;
    r - t * ((r + std::f32::consts::PI) / t).floor()
}

/// Is `p` (x, z) in area `a`?
fn inside(a: &Area, p: [f32; 2]) -> bool {
    let (dx, dz) = (p[0] - a.at[0], p[1] - a.at[2]);
    let (s, c) = (a.angle.dsin(), a.angle.dcos());
    let (x, z) = (dx * c - dz * s, dx * s + dz * c);
    x.abs() <= a.half[0] && z.abs() <= a.half[2]
}

/// x² + z² (products and sums: the same bits on every platform, as `powi` is not).
fn flat2(x: f32, z: f32) -> f32 {
    x * x + z * z
}

/// `v` against `w` by operator `op` (0 ==, 1 and 3 >=, 2 and 4 <, 5 !=; 0x25ED30's).
fn holds(op: u16, v: i64, w: i64) -> bool {
    match op {
        0 => v == w,
        1 | 3 => v >= w,
        2 | 4 => v < w,
        5 => v != w,
        _ => false,
    }
}

impl Force {
    /// Stage `arena`'s script and the soldiers from the game root `root`.
    pub fn load(root: &Path, arena: usize) -> Result<(Stage, Vec<(Arc<Character>, Arc<MoveList>)>)> {
        let stage: Stage = kumite_sim::data::load(&root.join(format!("t4/force/stage_{arena:02}.json")))?;
        let mut kinds = vec![];
        for k in 0..5 {
            let ch = Character::load(&root.join(format!("t4/force/soldier_{k}.glb")))?;
            let mut list = MoveList::load(&root.join(format!("t4/force/soldier_{k}.json"))).with_context(|| format!("Tekken 4's soldier {k}"))?;
            let mut ch = ch;
            ch.vertices.iter_mut().for_each(|v| v.normal = v.normal.map(|n| n * tekken::UNITS));
            list.skeleton = ch.t4_skeleton();
            // (the soldiers' character, +0x40, is 20 [V PCSX2 s1_start: slots 12..14], past the CPU's hook table 0x30D8D0
            // (no +0xB0 hook, no 0x1D2CE0 draw) and its per-character flags)
            list.character = 20;
            list.force_bodies();
            // the air moves land by game bone 49 (0xD7 49), a helper under game bone 13 past the soldiers' 21 bones;
            // without it a launched soldier lies out the launch's 255-frame hold
            // shortcut: Kazuya's helper place (fighters 00), until the soldiers' own is read in PCSX2
            let one = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            list.skeleton.resize(48, (None, [0.0; 3], one));
            list.skeleton.push((Some(12), [100.1, 0.1, -50.1], one));
            kinds.push((Arc::new(ch), Arc::new(list)));
        }
        Ok((stage, kinds))
    }

    fn point(&self, id: u16) -> Option<&Point> {
        self.stage.points.iter().find(|p| p.id == id)
    }

    /// Actor `a`'s place (x, z).
    fn at(&self, a: usize) -> [f32; 2] {
        self.melee.actors.get(a).map_or([0.0; 2], |f| [f.hips[0], f.hips[2]])
    }

    /// The boss close-up and the ending have no target bar or floating name.
    pub fn hud_target(&self) -> Option<usize> {
        if self.ending || self.entrance_fov.is_some() {
            return None;
        }
        self.melee.target.get(self.lead()).copied().filter(|&t| t != 1 || self.boss)
    }

    /// The first player standing (1P while up): the camera's and the triggers' (1P's alone in the game).
    pub fn lead(&self) -> usize {
        if self.ending {
            return 1;
        }
        self.players.iter().copied().find(|&a| self.melee.actors.get(a).is_some_and(|f| f.health > 0)).unwrap_or(0)
    }

    /// Object `id` asked to open (0) or close (1) (+0x5D; 0x201B48's table: a shut one opens, an open one closes).
    /// A TIME BONUS popup of `secs` (0x25F6A8: 20 at most with the points').
    fn bonus(&mut self, secs: u16) {
        if self.popups.iter().filter(|p| p.kind < 2).count() < 20 {
            self.popups.push(Popup { kind: 1, value: secs, at: [0.0; 3], left: 64, row: self.bonuses });
            self.bonuses += 1;
        }
    }

    /// Door `id` opening (`to` 0, from shut) or closing (1, from open): whether it started.
    fn door_to(&mut self, id: i16, to: u8) -> bool {
        let Some(k) = self.stage.objects.iter().position(|o| o.id == id) else { return false };
        let (Some(o), Some(d)) = (self.stage.objects.get(k), self.doors.get_mut(k)) else { return false };
        let (from, motion) = if to == 0 { (3, o.open) } else { (2, o.close) };
        let go = d.state == from;
        if go {
            (d.state, d.left) = (to, motion.map_or(0, |m| m.frames));
        }
        go
    }

    /// Type `kind`'s model's list: type `moves`'s moves on its skeleton and size.
    fn list(&mut self, kind: usize, moves: usize) -> Option<Arc<MoveList>> {
        let (own, other) = (&self.kinds.get(kind)?.1, &self.kinds.get(moves)?.1);
        if kind == moves {
            return Some(own.clone());
        }
        if let Some((.., l)) = self.mixed.iter().find(|m| (m.0, m.1) == (kind, moves)) {
            return Some(l.clone());
        }
        let mut l = (**other).clone();
        (l.skeleton, l.scale) = (own.skeleton.clone(), own.scale);
        let l = Arc::new(l);
        self.mixed.push((kind, moves, l.clone()));
        Some(l)
    }

    fn living(&self) -> usize {
        self.enemies.iter().flatten().filter(|e| e.placed && !e.dead).count()
    }
}

impl T4Fight {
    /// TEKKEN FORCE: this fight's P1 the player, its P2 the stage's boss (waiting), on `stage` with the soldiers `kinds`
    /// ([`Force::load`]); the start list run.
    pub fn force(&mut self, stage: Stage, kinds: Vec<(Arc<Character>, Arc<MoveList>)>) {
        self.lists.iter_mut().for_each(|l| Arc::make_mut(l).force_bodies());
        let first = kinds.first().cloned();
        let Some((c, l)) = first else { return };
        let pairs: Vec<T4Fight> = (0..RECORDS / 2).map(|_| self.force_pair([c.clone(), c.clone()], [l.clone(), l.clone()])).collect();
        let mut fight = self.start_fight();
        let [p, mut boss] = std::mem::take(&mut fight.p);
        boss.shift([PARKED - boss.root[0], PARKED - boss.root[1]]);
        boss.health = 0;
        // (its face never set up (+0xEB4 0.0 at the stage's first frame [V PCSX2 s1_start]): no blinks till its move's first entry)
        boss.face.frame = 0.0;
        let mut actors = vec![p, boss];
        for k in 0..RECORDS {
            let mut s = Fighter::new(&l, [PARKED + 3000.0 * (k + 1) as f32, PARKED], 0, false);
            s.health = 0;
            actors.push(s);
        }
        let mut team = vec![0; actors.len()];
        team.iter_mut().skip(1).for_each(|t| *t = 1);
        let rand = fight.rand.clone();
        let mut melee = Melee::new(fight, actors, team);
        (melee.fight.rand, melee.free) = (rand, true);
        let left = [&stage.start, &stage.triggers].map(|ls| ls.iter().map(|n| n.subs.iter().map(|s| if s.times == 0 { u16::MAX } else { s.times }).collect()).collect());
        let doors = vec![Door { state: 3, ..Door::default() }; stage.objects.len()];
        let mut f = Force {
            stage: Arc::new(stage),
            kinds,
            mixed: Vec::new(),
            pairs,
            melee,
            enemies: vec![None; RECORDS],
            free: (0..RECORDS).collect(),
            active: Vec::new(),
            left,
            flags: [0; 5],
            kills: 0,
            since_kill: 0,
            frames: 0,
            timer: 0,
            hold_timer: None,
            score: 0,
            chain: 0,
            ground: 0.0,
            chain_left: 0,
            chain_x: 240,
            chain_flash: 0,
            look: [0.0; 3],
            yaw: 0.0,
            foe: None,
            pending: None,
            detour: None,
            ghost: [0.0; 3],
            path: vec![],
            fell: [0.0; 3],
            items: vec![],
            taken: [0; 5],
            boss: false,
            song: false,
            fog_off: false,
            hold: 0,
            boss_move: 0,
            boss_age: 0,
            over: None,
            popups: vec![],
            bonuses: 0,
            players: vec![0],
            doors,
            closing: vec![],
            shut: self.walls.clone(),
            ending: false,
            rise: vec![],
            follow: Follow::default(),
            group: None,
            entrance_fov: None,
            cast: vec![],
            boss_by: None,
            said: None,
        };
        self.door_walls(&mut f);
        // (every soldier's CPU at the stage's start, the boss's level (0x1C3800 -> 0x1C30E8); a placed one takes only
        // its level's parameters, 0x1D3CD0, the rest kept from the record's soldier before)
        let level = self.boss_level(&f);
        for a in 2..2 + RECORDS {
            // (its record restarted with 80 (0x199FA0 -> 0x19A1B8), the CPU's +0x38 from it; 0x25D9E0 then clears it)
            f.melee.actors[a].health = 80;
            self.force_cpu(&mut f, a, level);
            f.melee.actors[a].health = 0;
        }
        self.script(&mut f, 0);
        let mut ids: Vec<u16> = vec![];
        for e in f.stage.start.iter().chain(&f.stage.triggers).flat_map(|n| &n.subs).flat_map(|s| &s.events).filter(|e| e.kind == 1) {
            if !ids.contains(&e.point) {
                ids.push(e.point);
            }
        }
        // (0x25CE80 walks the points table itself from the first one, as many as the list has)
        let first = ids.first().and_then(|&id| f.stage.points.iter().position(|p| p.id == id)).unwrap_or(0);
        f.path = f.stage.points.iter().skip(first).take(ids.len()).map(|p| p.at).collect();
        f.ghost = f.look;
        // (and the start frame's pass of the records, the fight not stepping [V PCSX2 s1_start: the waiting soldiers'
        // counters +0x18 at 1 on the stage's first frame])
        self.force_records(&mut f);
        f.enemies.iter_mut().flatten().for_each(|e| e.age = e.age.saturating_add(1));
        let p = f.at(0);
        f.yaw = (f.look[0] - p[0]).datan2(f.look[2] - p[1]);
        // (the camera started on the player and the point ahead, as a round's start)
        self.force_camera(&mut f);
        let l = self.lists[0].clone();
        let under = eye_floor(self.floor.as_deref(), &f.melee.fight);
        f.melee.fight.end_event();
        f.melee.fight.restart_camera([&l, &l], under);
        self.hidden = [false, true];
        self.phase = Phase::Fight;
        self.force = Some(Box::new(f));
    }

    /// The ending's scene after ALL STAGE CLEAR (0x260970, on the last stage's arena; PCSX2 job t4force3): the players
    /// hidden and out of the fight, the boss at its point at full health facing six soldiers (types 3 or 4, 0.7 to 0.3;
    /// soldier list 0, 100 health, CPU level 7) kneeling ([`KNEEL`]) till each rises ([`RISE`]) and fights it; no
    /// script, never over.
    pub fn force_ending(&mut self, e: &Ending) {
        let Some(mut f) = self.force.take() else { return };
        let n = f.melee.actors.len();
        for a in (2..n).filter(|a| !f.players.contains(a)) {
            let s = &mut f.melee.actors[a];
            s.health = 0;
            // (its CPU kept from the stage's start: `put` sets its level)
            s.shift([PARKED - s.root[0], PARKED + 3000.0 * a as f32 - s.root[1]]);
        }
        for p in f.pairs.iter_mut() {
            p.hidden = [true; 2];
        }
        f.enemies = vec![None; RECORDS];
        (f.items, f.popups) = (vec![], vec![]);
        for &a in &f.players {
            let p = &mut f.melee.actors[a];
            p.health = 0;
            p.shift([PARKED - p.root[0], PARKED - p.root[1]]);
            f.melee.cpu[a] = None;
        }
        self.hidden = [true, false];
        let b = &mut f.melee.actors[1];
        b.shift([e.boss.at[0] - b.root[0], e.boss.at[2] - b.root[1]]);
        (b.facing, b.health) = (e.boss.facing, self.max_health);
        (f.boss, f.ending, f.over) = (true, true, None);
        // (the camera the fight's on the boss and the hidden player at its point (FM+0x1754 at 0x2DD1A0): PCSX2 job
        // t4force3, the look-at their middle)
        f.look = e.player.at;
        // (the soldiers on 1P's side: the boss their foe)
        f.melee.team.iter_mut().enumerate().for_each(|(a, t)| *t = usize::from(a == 1));
        self.force_cpu(&mut f, 1, Level { mode: 9, difficulty: 2, stage: 0 });
        for (k, p) in e.soldiers.iter().enumerate().take(RECORDS) {
            let rand = &mut f.melee.fight.rand;
            let kind = if rand.below(10) < 7 { 3 } else { 4 };
            let mut w = [0; 12];
            // (+0xC its type, +0x10 its health, +0x16 rand % 5, +0x18 its CPU level)
            (w[3], w[5], w[8], w[9]) = (kind, 100, rand.below(5) as u16, 7);
            f.enemies[k] = Some(Enemy { event: Event { kind: 2, point: p.id, w, name: String::new() }, placed: false, dead: false, since: 0, score: 0, counter: 0, age: 0, by: None });
            self.put(&mut f, k, p.at, p.facing);
            // shortcut: the kneel's first frame and the rise's spread drawn here (PCSX2: 45, 64, 0, 54 and 51 frames);
            // upgrade with the code that starts the kneel
            let (from, late) = (f.melee.fight.rand.below(70) as u32, f.melee.fight.rand.below(52) as u16);
            let l = Self::force_list(&f, self, 2 + k);
            let s = &mut f.melee.actors[2 + k];
            s.play(&l, KNEEL);
            s.at_frame(from);
            f.rise.push(RISE + late);
        }
        // (the camera started again on the boss and the player's point: PCSX2 job t4force3, its +0x48 from 0 at the
        // ending's start; ours its first 61 frames at once, the screen black for 420)
        self.force_camera(&mut f);
        let l = Self::force_list(&f, self, 1);
        let under = eye_floor(self.floor.as_deref(), &f.melee.fight);
        f.melee.fight.end_event();
        f.melee.fight.restart_camera([&l, &l], under);
        // (0x21C938 started again on the first frame: the ending's state 2 runs another camera)
        f.follow = Follow::default();
        self.force = Some(f);
    }

    /// A co-op player joins beside the lead at full health. Load the selected costume before changing the seats.
    pub fn force_join(&mut self, id: usize, button: u8, cpu: bool) -> Result<()> {
        let (c, mut l, costume) = Self::load_fighter(&self.root, id, button, None)?;
        let (swing, cloth) = RoundData::load(&self.root, id).attachments(id, costume);
        let mut f = self.force.take().context("no active Tekken Force stage")?;
        Arc::make_mut(&mut l).force_bodies();
        let a = f.melee.actors.len();
        let (pair, side) = ((a - 2) / 2, (a - 2) % 2);
        if side == 0 {
            let mut p = self.force_pair([c.clone(), c.clone()], [l.clone(), l.clone()]);
            p.hidden = [false, true];
            f.pairs.push(p);
        } else {
            // Rebuilding the pair for 3P must not restart 2P's moving attachments.
            let pf = &mut f.pairs[pair];
            let mut both = self.force_pair([pf.characters[0].clone(), c], [pf.lists[0].clone(), l.clone()]);
            both.fight.p[0] = std::mem::take(&mut pf.fight.p[0]);
            both.swing[0] = std::mem::take(&mut pf.swing[0]);
            both.cloth[0] = pf.cloth[0].take();
            both.costume[0] = pf.costume[0];
            both.hidden = [false; 2];
            *pf = both;
        }
        let p = &mut f.pairs[pair];
        (p.swing[side], p.cloth[side], p.costume[side]) = (swing, cloth, costume as u8);
        // (1 m to the lead's side a player already in: 1P's right, then left, then behind)
        let lead = &f.melee.actors[f.lead()];
        let (s, c) = (f32::from(lead.facing) * std::f32::consts::TAU / 65536.0).dsin_cos();
        let off = [[1000.0, 0.0], [-1000.0, 0.0], [0.0, -1000.0]][(f.players.len() - 1).min(2)];
        let at = [lead.root[0] + off[0] * c + off[1] * s, lead.root[1] - off[0] * s + off[1] * c];
        let mut p = Fighter::new(&l, at, lead.facing, false);
        p.walls_of(lead);
        (p.health, p.max_health) = (self.max_health, self.max_health);
        f.pairs[pair].fight.p[side] = p.clone();
        let m = &mut f.melee;
        m.actors.push(p);
        // (its first foe the boss's record: none facing itself, or the melee stands still; the nearest from the next step)
        m.team.push(0);
        m.target.push(1);
        m.cpu.push(None);
        m.taken.push(0);
        f.players.push(a);
        self.force = Some(f);
        if cpu {
            self.force_seat(self.force.as_ref().map_or(0, |f| f.players.len() - 1));
        }
        Ok(())
    }

    /// The stage's boss placed at once (`--boss`, a test's: its script's event 3, the players 2.5 m before it with the
    /// timer full, the soldiers before it skipped).
    pub fn force_boss(&mut self) {
        let Some(mut f) = self.force.take() else { return };
        let stage = f.stage.clone();
        if let Some(e) = stage.start.iter().chain(&stage.triggers).flat_map(|n| &n.subs).flat_map(|s| &s.events).find(|e| e.kind == 3) {
            self.event(&mut f, e);
            let b = &f.melee.actors[1];
            let (root, facing) = (b.root, b.facing);
            // (toward its facing, else the first eighth turn round with floor at its own level 1.5 and 2.5 m out)
            let level = |x: f32, z: f32| self.floor.as_ref().map_or(0.0, |fl| fl.under(Vec3::new(x, 0.0, z), 1.0e9));
            let own = level(root[0], root[1]);
            let facing = (0..8u16)
                .map(|k| facing.wrapping_add(k * 0x2000))
                .find(|&t| {
                    let (s, c) = (f32::from(t) * std::f32::consts::TAU / 65536.0).dsin_cos();
                    [1500.0, 2500.0].iter().all(|d| (level(root[0] + d * s, root[1] + d * c) - own).abs() < 300.0)
                })
                .unwrap_or(facing);
            let (s, c) = (f32::from(facing) * std::f32::consts::TAU / 65536.0).dsin_cos();
            for (k, a) in f.players.clone().into_iter().enumerate() {
                let side = 1000.0 * k as f32 - 500.0 * (f.players.len() - 1) as f32;
                let at = [root[0] + 2500.0 * s + side * c, root[1] + 2500.0 * c - side * s];
                let p = &mut f.melee.actors[a];
                p.shift([at[0] - p.root[0], at[1] - p.root[1]]);
                p.facing = facing.wrapping_add(0x8000);
            }
            let p = f.at(f.lead());
            f.look = [root[0], 0.0, root[1]];
            f.yaw = (f.look[0] - p[0]).datan2(f.look[2] - p[1]);
            f.timer = TIME_CAP;
            // The first draw may precede the first step. Reset the old view before
            // sampling the boss room so the eye and aim never both sit at zero.
            f.group = None;
            f.follow = Follow::default();
            self.force_camera(&mut f);
            self.show_force(&mut f);
            // (the camera started there, as the stage's start)
            let l = self.lists[0].clone();
            let under = eye_floor(self.floor.as_deref(), &f.melee.fight);
            f.melee.fight.end_event();
            f.melee.fight.restart_camera([&l, &l], under);
        }
        self.force = Some(f);
    }

    /// Player `j` (0 1P) played by the CPU (an AI seat, `--ai`).
    pub fn force_seat(&mut self, j: usize) {
        let Some(mut f) = self.force.take() else { return };
        if let Some(&a) = f.players.get(j) {
            // (OpenKumite's own: the arcade's parameters, not the soldiers')
            self.force_cpu(&mut f, a, Level { mode: 2, difficulty: 3, stage: 0 });
        }
        self.force = Some(f);
    }

    /// A pair of soldier bodies: their models and lists, the main fight's arena, sounds and rules.
    fn force_pair(&self, c: [Arc<Character>; 2], l: [Arc<MoveList>; 2]) -> T4Fight {
        let mut p = T4Fight::new(c, l, self.floor.clone(), self.ground.clone());
        (p.ui, p.se, p.cpu_data, p.camera_events, p.root) = (self.ui.clone(), self.se.clone(), self.cpu_data.clone(), self.camera_events.clone(), self.root.clone());
        p.set_walls(self.walls.clone());
        // These pairs display actors in the current arena. Reinitializing a stage
        // here would run 1,048,576 wind steps per source during a soldier spawn.
        p.stage = self.stage;
        p.fight.camera_events = self.camera_events.clone();
        p.wind = self.wind.clone();
        (p.phase, p.solo, p.hidden) = (Phase::Fight, false, [true; 2]);
        p
    }

    /// Runs list `which`'s (0 the start's, 1 the triggers') subs whose conditions hold (the triggers' while the player
    /// stands in their area).
    fn script(&mut self, f: &mut Force, which: usize) {
        let stage = f.stage.clone();
        let lists = if which == 0 { &stage.start } else { &stage.triggers };
        let p = f.at(f.lead());
        for (i, node) in lists.iter().enumerate() {
            if which == 1 && !stage.areas.iter().any(|a| a.id == u32::from(node.area) && inside(a, p)) {
                continue;
            }
            for (j, sub) in node.subs.iter().enumerate() {
                let left = f.left[which].get(i).and_then(|r| r.get(j)).copied().unwrap_or(0);
                if left == 0 || !sub.when.iter().all(|c| self.condition(f, c)) {
                    continue;
                }
                if left != u16::MAX
                    && let Some(l) = f.left[which].get_mut(i).and_then(|r| r.get_mut(j))
                {
                    *l -= 1;
                }
                for e in &sub.events {
                    self.event(f, e);
                }
            }
        }
    }

    /// A condition (0x25ECF8 .. 0x25F168).
    fn condition(&self, f: &mut Force, c: &[u16; 5]) -> bool {
        let [kind, a, b, cc, d] = *c;
        match kind {
            // alive at most +4, frames since the last kill at least +6
            1 => f.living() <= usize::from(a) && f.since_kill >= u32::from(b),
            2 => holds(a, i64::from(f.kills), i64::from(b)),
            // the soldier of spawn id +6: +4 0 just felled by the player, 1 fallen (its place kept), 2 placed; then its
            // frames since spawn against +8 by +0xA
            3 => {
                let Some((k, ok, counter)) = f.enemies.iter().enumerate().find_map(|(k, e)| {
                    let e = e.as_ref().filter(|e| e.event.at(0xA) == b)?;
                    let ok = match a {
                        0 => e.dead && e.since < 2 && e.score != 0,
                        1 => e.dead,
                        2 => e.placed,
                        _ => false,
                    };
                    Some((k, ok, e.counter))
                }) else {
                    return false;
                };
                if ok && a == 1 {
                    f.fell = self.force_hips(&f.melee.actors[2 + k]);
                }
                ok && holds(d, i64::from(counter), i64::from(cc))
            }
            4 => holds(a, i64::from(f.timer), i64::from(b)),
            6 => holds(b, i64::from(f.flags[usize::from(a) % 5]), i64::from(cc)),
            _ => false,
        }
    }

    /// An event (0x25F7B0).
    fn event(&mut self, f: &mut Force, e: &Event) {
        let point = f.point(e.point).cloned();
        match e.kind {
            1 => {
                if let Some(p) = point {
                    f.look = p.at;
                }
            }
            2 => {
                // (0x25F98C: none free, the last taken that lies dead is freed for it)
                if f.free.is_empty()
                    && let Some(k) = f.active.iter().copied().find(|&k| f.enemies[k].as_ref().is_some_and(|e| e.placed) && f.melee.actors[2 + k].health <= 0)
                {
                    Self::free_record(f, k);
                }
                if let Some(k) = point.as_ref().and_then(|_| f.free.pop_front()) {
                    f.active.insert(0, k);
                    f.enemies[k] = Some(Enemy { event: e.clone(), placed: false, dead: false, since: 0, score: 0, counter: 0, age: 0, by: None });
                    if e.at(0x1A) == 0 {
                        self.place(f, k);
                    }
                }
            }
            3 => {
                if let Some(p) = point {
                    let b = &mut f.melee.actors[1];
                    b.shift([p.at[0] - b.root[0], p.at[2] - b.root[1]]);
                    (b.facing, b.health, b.max_health) = (p.facing, self.max_health, self.max_health);
                    (f.boss, f.boss_age) = (true, 0);
                    self.hidden[1] = false;
                    let level = self.boss_level(f);
                    self.force_cpu(f, 1, level);
                    // (0x25FB84 -> 0x19A3E0 as a soldier's placing: in shortcut 0, its intro, which waits by the mode)
                    let (m, l) = (&mut f.melee, self.lists[1].clone());
                    (m.actors[1].force, m.actors[1].cpu) = (true, true);
                    m.actors[1].place_in(&l, &mut m.fight.rand);
                }
            }
            4 => {
                let at = if e.at(0xA) == 0 { point.map(|p| p.at) } else { Some(f.fell) };
                if let (Some(at), true) = (at, f.items.len() < ITEMS) {
                    f.items.push(Item { kind: e.at(0xC), amount: e.at(0xE), at, left: e.at(0x10), age: 0 });
                }
            }
            9 => {
                if let Some(p) = point {
                    let a = &mut f.melee.actors[0];
                    a.shift([p.at[0] - a.root[0], p.at[2] - a.root[1]]);
                    a.facing = p.facing;
                }
            }
            10 => {
                let s = u32::from(e.at(4)) * 60;
                f.timer = if e.at(6) == 1 { (f.timer + s).min(TIME_CAP) } else { s.min(TIME_CAP) };
                if e.at(6) == 1 {
                    f.bonus(e.at(4));
                }
            }
            15 | 19 => {
                for (k, en) in f.enemies.iter_mut().enumerate() {
                    if let Some(en) = en.as_mut().filter(|en| en.placed && (e.kind == 19 || en.event.at(0xA) == e.at(4))) {
                        f.melee.actors[2 + k].health = 0;
                        en.score = 0;
                        en.event.w[11] = 0;
                    }
                }
            }
            14 => f.fog_off = true,
            22 => f.hold = if e.at(4) == 0 { -1 } else { i32::from(e.at(4)) },
            23 => f.hold = 0,
            16 => f.flags[usize::from(e.at(4)) % 5] = e.at(6),
            // (object +4 asked to open, or to close: at once, or +6 frames on (FM+0x1DE8's four))
            5 | 6 => {
                let id = e.at(4) as i16;
                match (e.kind, e.at(6)) {
                    (6, wait @ 1..) if f.closing.len() < 4 => f.closing.push((id, wait + 1)),
                    (6, 1..) => {}
                    (kind, _) => {
                        if f.door_to(id, (kind - 5) as u8) {
                            self.door_sound(f);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Record `k`'s soldier onto its point (0x25F298), unless another stands within [`CROWD`] of it.
    fn place(&mut self, f: &mut Force, k: usize) {
        let Some(e) = f.enemies[k].clone() else { return };
        let Some(p) = f.point(e.event.point).cloned() else { return };
        let near = (0..f.melee.actors.len()).filter(|&a| a != 2 + k && (f.players.contains(&a) || f.melee.standing(a))).any(|a| {
            let q = f.at(a);
            flat2(q[0] - p.at[0], q[1] - p.at[2]) < CROWD * CROWD
        });
        if !near {
            self.put(f, k, p.at, p.facing);
        }
    }

    /// Record `k`'s soldier placed at `at` facing `facing` (0x25F298's placing).
    fn put(&mut self, f: &mut Force, k: usize, at: [f32; 3], facing: u16) {
        let Some(e) = f.enemies[k].clone() else { return };
        // (the model and size by the type +0xC (0x25BC38), the moves list by +0xE: 0x1BA0A8's slot (+0xE + 3) % 8, the
        // soldiers' lists from slot 3 [V PCSX2: stage 1's Force Trainees, type 0 and list 4, play soldier_4's list])
        let last = f.kinds.len().saturating_sub(1);
        let (kind, moves) = (usize::from(e.event.at(0xC)).min(last), usize::from(e.event.at(0xE)).min(last));
        let Some(ch) = f.kinds.get(kind).map(|k| k.0.clone()) else { return };
        let Some(l) = f.list(kind, moves) else { return };
        // (the pair's body takes this type: built again when it had another)
        let (pair, side) = (k / 2, k % 2);
        if let Some(pf) = f.pairs.get(pair)
            && (!Arc::ptr_eq(&pf.lists[side], &l) || !Arc::ptr_eq(&pf.characters[side], &ch))
        {
            let mut c = pf.characters.clone();
            let mut ls = pf.lists.clone();
            (c[side], ls[side]) = (ch, l.clone());
            let hidden = pf.hidden;
            f.pairs[pair] = self.force_pair(c, ls);
            f.pairs[pair].hidden = hidden;
        }
        let mut s = Fighter::new(&l, [at[0], at[2]], facing, false);
        // (the stage's walls hold soldiers in as the players: none, a launch threw them out of the corridors)
        s.walls_of(&f.melee.actors[0]);
        // (its health and full health the spawn's, 0x25F638)
        (s.health, s.max_health) = (i32::from(e.event.at(0x10)), i32::from(e.event.at(0x10)));
        // (in shortcut 0, whose entries pick the entrance by the spawn's +0x16 [V PCSX2: stage 1's trainees enter in 692])
        s.spawn = e.event.at(0x16);
        s.place_in(&l, &mut f.melee.fight.rand);
        f.melee.actors[2 + k] = s;
        if let Some(en) = f.enemies[k].as_mut() {
            (en.placed, en.since, en.score, en.age) = (true, 0, en.event.at(0x12), 0);
        }
        f.pairs[pair].hidden[side] = false;
        // (the CPU level +0x18 with the difficulty's adjustment, 0..7: 0x25F5BC)
        let level = (i32::from(e.event.at(0x18)) + [-2, 0, 1, 2, 3][DIFFICULTY]).clamp(0, 7) as usize;
        if let Some(c) = f.melee.cpu[2 + k].as_mut() {
            c.level(level, DIFFICULTY);
        }
    }

    /// The level and stage of the boss's parameters by the Force stage (0x1C30E8: 0x30CEA0, 0x30CEF0).
    fn boss_level(&self, f: &Force) -> Level {
        let at = |t: usize| self.cpu_data.force_levels.get(t).and_then(|t| t.get(DIFFICULTY)).and_then(|t| t.get(f.stage.arena.saturating_sub(12).min(3))).map_or(0, |&v| v as usize);
        Level { mode: 9, difficulty: at(0), stage: at(1) }
    }

    /// Actor `a`'s CPU at `level` against the player.
    fn force_cpu(&self, f: &mut Force, a: usize, level: Level) {
        let mut cpu = Cpu { data: self.cpu_data.clone(), ..Default::default() };
        let o = f.melee.facing(a);
        let (la, lo) = (Self::force_list(f, self, a), Self::force_list(f, self, o));
        let m = &mut f.melee;
        cpu.start(&mut m.fight.rand, [&m.actors[a], &m.actors[o]], [&la, &lo], level);
        // (the game's slot: actor 2 + k in slot 14 - k)
        if level.mode == 9 {
            cpu.seat(if a < 2 { a } else { 16usize.saturating_sub(a) });
        }
        m.cpu[a] = Some(cpu);
        m.cpu_mode = level.mode;
    }

    /// 1P's foe +0x68 (0x1B4410 -> 0x1B3938, after the records and the script, before the CPUs): a soldier (or the
    /// boss) it turns to, else the phantom (FM+0x7E0) at the look point (FM+0x7B0) or on the way round a wall to one.
    /// shortcut: +0x6CE's turns (0x1B3640), 1P's pending throw entries (+0x334 classes 0x1800 / 0x1C00) and game state
    /// 0xE are left out (a throw under way stands for them); upgrade if a diff shows them
    fn choose_foe(&self, f: &mut Force) {
        let m = &f.melee;
        let me = &m.actors[0];
        let l = Self::force_list(f, self, 0);
        let busy = m.links.iter().any(|&(a, b)| a == 0 || b == 0);
        let flag = l.word(me.mv, 10).unwrap_or(0) & 0x80000 != 0;
        let enemy = |a: usize| f.enemies.get(a.wrapping_sub(2)).and_then(Option::as_ref);
        // (kept: placed, +0x27E < 60, the frames it has lain fallen)
        let held = |a: usize| if a == 1 { f.boss } else { enemy(a).is_some_and(|e| e.placed && !(e.dead && f.melee.actors[a].lain >= 60)) };
        let open = |a: usize| Self::open(f, a);
        let order: Vec<usize> = std::iter::once(1).chain((2..2 + RECORDS).rev()).collect();
        let d2 = |a: [f32; 3], b: [f32; 3]| flat2(a[0] - b[0], a[2] - b[2]);
        let mut choice: Option<Option<usize>> = None;
        let checks = match f.foe {
            None => true,
            Some(a) => !held(a) && !busy,
        };
        let any = checks && f.pending.is_none() && f.detour.is_none() && !flag && order.iter().any(|&a| open(a));
        if any {
            choice = Some(Self::pick(f));
        } else if let Some(a) = f.foe
            && !held(a)
            && !busy
            && !flag
            && f.pending.is_none()
        {
            choice = Some(None);
            f.ghost = f.look;
        }
        let away = |to: [f32; 3]| (2000.0 * 2000.0..5000.0 * 5000.0).contains(&d2(me.hips, to)) && me.blocked(to);
        if let Some(c) = choice.filter(|_| !f.boss || m.actors[1].health > 0) {
            f.pending = Some(c);
            match c {
                Some(a) if away(m.actors[a].hips) => {
                    (f.detour, f.foe, f.pending) = (Some(a), None, None);
                    f.ghost = self.round_to(f, m.actors[a].hips);
                }
                _ if me.settled(&l) => (f.foe, f.pending, f.detour) = (c, None, None),
                _ => {}
            }
        }
        let m = &f.melee;
        let me = &m.actors[0];
        if let Some(t) = f.detour {
            let to = m.actors[t].hips;
            if me.blocked(to) {
                f.ghost = self.round_to(f, to);
            } else {
                if f.pending.is_none() {
                    f.pending = Some(Some(t));
                }
                f.detour = None;
            }
        } else if let Some(a) = f.foe {
            if away(m.actors[a].hips) {
                (f.detour, f.foe) = (Some(a), None);
                f.ghost = self.round_to(f, f.ghost);
            }
        } else if !order.iter().any(|&a| Self::open(f, a)) {
            // (0x1B3060 none standing: 0x1B3198 the phantom at the look point)
            f.ghost = f.look;
        }
        // (the pending one, 1P's at its next move switch, 0x1B3F90: itself if fallen under 60 frames, else 0x1B3380's;
        // the phantom as slot 1)
        let lain = |a: usize| f.enemies.get(a.wrapping_sub(2)).and_then(Option::as_ref).is_some_and(|e| e.dead && f.melee.actors[a].lain < 60);
        f.melee.foe_at_switch = f.pending.map(|c| c.filter(|&a| lain(a)).or_else(|| Self::pick(f)).unwrap_or(1));
    }

    /// Actor `a` open to be 1P's foe: placed, standing, and not one just placed 1 m over 1P within 1500 mm.
    fn open(f: &Force, a: usize) -> bool {
        let s = &f.melee.actors[a];
        let enemy = f.enemies.get(a.wrapping_sub(2)).and_then(Option::as_ref);
        let (placed, young) = if a == 1 { (f.boss, f.boss_age < 60) } else { (enemy.is_some_and(|e| e.placed), enemy.is_some_and(|e| e.age < 60)) };
        placed && s.health > 0 && !(young && s.hips[1] - f.melee.actors[0].hips[1] >= 1000.0 && s.dist < 1500.0)
    }

    /// 1P's next foe (0x1B3380): the one within 2000 mm nearest the way to its foe, under 90 degrees off it; else
    /// 0x1B31D8 the nearest, else the boss.
    fn pick(f: &Force) -> Option<usize> {
        let (m, foe) = (&f.melee, f.foe);
        let me = m.actors[0].hips;
        let order = std::iter::once(1).chain((2..2 + RECORDS).rev()).filter(|&a| Self::open(f, a) && foe != Some(a));
        let angle = |p: [f32; 3]| (((p[0] - me[0]) as i32 as f32).datan2((p[2] - me[2]) as i32 as f32) * 10430.378) as i32 as i16;
        let base = angle(foe.map_or(f.ghost, |a| m.actors[a].hips));
        let mut best = (0xFFFF_u16, None);
        for a in order.clone().filter(|&a| m.actors[a].dist <= 2000.0) {
            let d = angle(m.actors[a].hips).wrapping_sub(base);
            let d = if d < 0 { !d } else { d } as u16;
            if d < 0x3FFF && d < best.0 {
                best = (d, Some(a));
            }
        }
        // (0x25CBB0 before the boss: *(FM+0x7A4 + 4), the phantom)
        let near = || order.fold((f32::MAX, None), |b, a| if m.actors[a].dist < b.0 { (m.actors[a].dist, Some(a)) } else { b }).1;
        best.1.or_else(near).or(if f.boss { Some(1) } else { None })
    }

    /// The phantom's place on the way from 1P to `to` round a wall (0x1B2E18): of the first five `path` points within
    /// twice the way's length of its middle (0x25CE80), the one nearest `to` that 1P sees and stands over 1500 mm
    /// from; else `to`.
    fn round_to(&self, f: &Force, to: [f32; 3]) -> [f32; 3] {
        let me = &f.melee.actors[0];
        let d2 = |a: [f32; 3], b: [f32; 3]| flat2(a[0] - b[0], a[2] - b[2]);
        let mid = [(me.hips[0] + to[0]) / 2.0, (me.hips[1] + to[1]) / 2.0, (me.hips[2] + to[2]) / 2.0];
        let r = 2.0 * d2(me.hips, to).sqrt();
        let near: Vec<[f32; 3]> = f.path.iter().copied().filter(|&p| d2(p, mid) < r * r).take(5).collect();
        near.into_iter().filter(|&p| !me.blocked(p) && d2(me.hips, p) > 1500.0 * 1500.0).fold((f32::MAX, to), |b, p| if d2(to, p) < b.0 { (d2(to, p), p) } else { b }).1
    }

    /// Actor `a`'s list.
    fn force_list(f: &Force, main: &T4Fight, a: usize) -> Arc<MoveList> {
        match a {
            0 | 1 => main.lists[a].clone(),
            a => f.pairs.get((a - 2) / 2).map_or(main.lists[1].clone(), |p| p.lists[(a - 2) % 2].clone()),
        }
    }

    /// Actor `a`'s hips in the stage's space (the rules' heights are over the floor under them, 0x189D18).
    pub fn force_hips(&self, a: &Fighter) -> [f32; 3] {
        let h = a.hips;
        [h[0], h[1] + self.floor.as_ref().and_then(|fl| fl.top(Vec3::new(h[0], 0.0, h[2]))).unwrap_or(0.0), h[2]]
    }

    /// TEKKEN FORCE's frame (0x260DB0, then 0x1B4410): the players' pads (1P's first, then each joined one's), the melee, the soldiers'
    /// records, the script, the items, the timer and the camera.
    pub fn step_force(&mut self, pads: &[Pad]) {
        let Some(mut f) = self.force.take() else { return };
        self.sounds.clear();
        let n = f.melee.actors.len();
        let playing = f.over.is_none();
        if playing {
            // (the records and the script before the CPU and the fight: a soldier placed this frame thinks and steps in it
            // [V PCSX2 r3_idle: the placing's rand draws (0x1B1118, 0x19A060) come before the CPUs' in a frame])
            self.force_records(&mut f);
            if !f.ending {
                self.script(&mut f, 1);
            }
            // (+0x2E4 counts before the CPUs read it [V PCSX2 r3_idle: soldier slot 13 at 89 on a frame's snapshot is
            // past the 90-frame gate in the frame])
            f.enemies.iter_mut().flatten().for_each(|e| e.age = e.age.saturating_add(1));
            f.boss_age = f.boss_age.wrapping_add(1);
            self.choose_foe(&mut f);
            let lists: Vec<Arc<MoveList>> = (0..n).map(|a| Self::force_list(&f, self, a)).collect();
            let own: Vec<&MoveList> = lists.iter().map(|l| &**l).collect();
            // (one playing its foe's list after a throw (+0xB8): that list lent, as TAG BRAWL's, so its own moves take it
            // home and it turns to its next foe again)
            // shortcut: built from the frame's start, so a throw's first frame plays the own list; upgrade if a
            // throw's start shows it
            let borrowed: Vec<Option<MoveList>> = (0..n)
                .map(|i| {
                    let j = f.melee.facing(i);
                    (f.melee.actors[i].borrowed && lists[i].character != lists[j].character).then(|| lists[j].lent(lists[i].clone()))
                })
                .collect();
            let lent = |i: usize, _j: usize| -> &MoveList { borrowed.get(i).and_then(Option::as_ref).unwrap_or(own[i]) };
            let pads: Vec<Pad> = (0..n).map(|a| f.players.iter().position(|&p| p == a).and_then(|j| pads.get(j).copied()).unwrap_or_default()).collect();
            // (what TEKKEN FORCE's CPU reads: the soldier nearest its foe (0x1B40B8: none when that one is down for good);
            // the players' foes (0x1B41F8) the step adds as the CPUs run)
            let records = 2..2 + RECORDS;
            let nearest = records.clone().min_by(|&a, &b| f.melee.actors[a].dist.total_cmp(&f.melee.actors[b].dist)).filter(|&a| f.melee.standing(a));
            for a in 1..2 + RECORDS {
                let age = if a == 1 { u32::from(f.boss_age) } else { f.enemies.get(a.wrapping_sub(2)).and_then(Option::as_ref).filter(|e| e.placed && !e.dead).map_or(u32::MAX, |e| u32::from(e.age)) };
                let seen = kumite_sim::t4::cpu::ForceSeat { soldier: a >= 2, targeted: nearest == Some(a), faced: f.melee.facing(f.melee.facing(a)) == a, age, difficulty: DIFFICULTY as u32 };
                if let Some(c) = f.melee.cpu[a].as_mut() {
                    c.force = Some(seen);
                }
            }
            f.melee.cpu_control = true;
            // (1P turns to its foe +0x68; before the boss record 1 stands 4 m ahead of 1P's facing +0xE, full of health,
            // out of the push-out [V PCSX2 r3_idle: 264 throughout; 3959-4072 mm off, within 1 degree; st1_mash +0x19B
            // 0]: 1P's attack aim reads its drop)
            // shortcut: record 1's own walks (+0x14 0x3C7C, 0x8548, 0x9CA8) are not played, it is set there each frame;
            // upgrade when what drives it is read.
            f.melee.unpushed = (!f.boss).then_some(1);
            if !f.boss {
                let (me, full) = (f.melee.actors[0].hips, self.max_health);
                let (sn, cs) = (f32::from(f.melee.actors[0].facing as i16) * std::f32::consts::TAU / 65536.0).dsin_cos();
                let to = [me[0] + 4000.0 * sn, 0.0, me[2] + 4000.0 * cs];
                let b = &mut f.melee.actors[1];
                b.shift([to[0] - b.hips[0], to[2] - b.hips[2]]);
                (b.health, b.max_health) = (full, full);
            }
            f.melee.target[0] = f.foe.unwrap_or(1);
            // (+0x27E past 59, 0x1C0CF8; a freed record's body stays down, out of the push-out [V PCSX2 mash 432: a2])
            let lain = |(k, e): (usize, &Option<Enemy>)| e.as_ref().is_none_or(|e| e.dead && f.melee.actors[2 + k].lain >= 60);
            f.melee.down = [false, false].into_iter().chain(f.enemies.iter().enumerate().map(lain)).collect();
            // (co-op, OpenKumite's own: no living player strays further than [`COOP_LEASH`] from their middle, so the
            // camera keeps them all as near as 1P's pair, inside the corridors; before the step, so its push-out parts them)
            let up: Vec<usize> = f.players.iter().copied().filter(|&a| f.melee.actors[a].health > 0).collect();
            if up.len() > 1 {
                let n = up.len() as f32;
                let mid = up.iter().fold([0.0; 2], |m, &a| [m[0] + f.melee.actors[a].hips[0] / n, m[1] + f.melee.actors[a].hips[2] / n]);
                for &a in &up {
                    let h = f.melee.actors[a].hips;
                    let d = [h[0] - mid[0], h[2] - mid[1]];
                    let len = flat2(d[0], d[1]).sqrt();
                    if len > COOP_LEASH {
                        let k = (len - COOP_LEASH) / len;
                        f.melee.actors[a].shift([-d[0] * k, -d[1] * k]);
                    }
                }
            }
            let at_switch = f.melee.foe_at_switch;
            // (the ending's soldiers kneel, rise and only then fight, the boss idle till one does)
            let mut idle = vec![];
            if f.ending {
                for (k, &rise) in f.rise.iter().enumerate() {
                    if f.enemies[k].as_ref().is_some_and(|e| e.placed && !e.dead && e.counter == rise) {
                        f.melee.actors[2 + k].play(&lists[2 + k], KNEEL + 1);
                    }
                }
                let kneels = |a: usize| (KNEEL..=KNEEL + 2).contains(&f.melee.actors[a].mv);
                let all = (0..f.rise.len()).all(|k| kneels(2 + k));
                idle = (1..2 + f.rise.len()).filter(|&a| if a == 1 { all } else { kneels(a) }).collect();
            }
            let cpus: Vec<_> = idle.iter().map(|&a| f.melee.cpu[a].take()).collect();
            f.melee.step(&own, &lent, &pads);
            idle.iter().zip(cpus).for_each(|(&a, c)| f.melee.cpu[a] = c);
            // (1P's move's name, kept while 1P stays in that move)
            let p = &f.melee.actors[0];
            if let Some(&row) = p.named.last() {
                f.said = lists[0].rows.get(row).map(|r| (p.mv, r.name.clone()));
            } else if f.said.as_ref().is_some_and(|s| s.0 != p.mv) {
                f.said = None;
            }
            f.song |= f.boss && !f.ending && self.stage == 15 && lists[1].word(f.melee.actors[1].mv, 5).is_some_and(|w| w & 0xFFFF == 0x9FFD);
            // (the boss's entrance: a move with camera k (command 0x80B3 0x4000 | k at its first frame) runs the camera
            // slot in mode 8 (0x21BDF8) over k's keys at the boss's place: stage 4's Heihachi's move 1020 camera 6, 200
            // frames, PCSX2 job t4force3 #13)
            let b = &f.melee.actors[1];
            if f.boss && !f.ending && b.mv != f.boss_move {
                let k = lists[1].commands(b.mv).iter().find(|c| c[1] == 0x80B3 && c[2] & 0x4000 != 0).map(|c| usize::from(c[2] & 0x3FFF));
                if let Some(k) = k {
                    let g = self.floor.as_deref().map_or(0.0, |fl| b.floor_at(fl, Vec3::new(b.root[0], 0.0, b.root[1])));
                    self.shot = Some((1, k, Vec3::new(b.root[0], g, b.root[1]) / tekken::UNITS, b.facing, 0));
                }
            }
            f.boss_move = f.melee.actors[1].mv;
            if let (Some(t), None) = (at_switch, f.melee.foe_at_switch) {
                (f.foe, f.pending) = ((f.boss || t != 1).then_some(t), None);
            }
            self.force_items(&mut f);
            self.force_doors(&mut f);
            f.timer = f.hold_timer.unwrap_or(f.timer).saturating_sub(1);
            if f.hold > 0 {
                f.hold -= 1;
            }
            (f.frames, f.since_kill) = (f.frames + 1, f.since_kill + 1);
            // (co-op: over once every player is down, each down until the stage's end; the ending's never)
            if f.ending {
                // (the ending's scene runs till its roll ends)
            } else if f.players.iter().all(|&a| f.melee.actors[a].health <= 0) || f.timer == 0 {
                f.over = Some(false);
            } else if f.boss && f.melee.actors[1].health <= 0 {
                f.over = Some(true);
                f.boss_by = f.said.as_ref().map(|s| s.1.clone());
            }
        }
        self.force_camera(&mut f);
        self.show_force(&mut f);
        if playing {
            // The stage clock and wind belong to the main pair. Soldiers have no costume physics.
            // Keep the final pose frozen while the results are displayed.
            self.step_chains();
            for &a in f.players.iter().skip(1) {
                let (pair, side) = ((a - 2) / 2, (a - 2) % 2);
                let p = &mut f.pairs[pair];
                if !p.hidden[side] {
                    let [x, z] = f.melee.actors[a].anchor;
                    p.step_attachments(side, self.wind.at(x, z, 1.0), false);
                }
            }
        }
        // (each shown body's shadow, a flat blob 100 mm over the floor under its hips living a frame (effect 0x38):
        // 1P's and record 1's (0x261A14 / 0x261A28 -> 0x261F50), each soldier's in its draw (0x25C93C, its floor at
        // least 0); no model shadows in TEKKEN FORCE [V PCSX2 stills s10: none under any body])
        let blobs: Vec<Vec3> = (0..f.melee.actors.len())
            .filter(|&a| self.force_body_shown(&f.pairs, a))
            .map(|a| {
                let h = f.melee.actors[a].hips;
                let floor = if a < 2 { self.floor_y(a) } else { f.pairs[(a - 2) / 2].floor_y((a - 2) % 2).max(0.0) };
                Vec3::new(h[0], floor + 100.0, h[2])
            })
            .collect();
        // (the hit effects of every body (0x1A4728 / 0x1A4774 in the hit pass, all records'): an ATTACK spark shows its
        // hitter's own effect, the player's or the boss's, the soldiers' none)
        let by = |m: &Melee, v: usize| m.hits.iter().find(|h| h.1 == v && h.0 < 2).map(|h| h.0);
        for (a, side) in [(0, 0), (1, 1)] {
            let hitter = by(&f.melee, a);
            self.fight.p[side].sparks.retain(|s| s.kind != kumite_sim::t4::Spark::ATTACK || hitter == Some(1 - side));
        }
        for (i, p) in f.pairs.iter().enumerate() {
            for side in 0..2 {
                let a = 2 + 2 * i + side;
                if p.hidden[side] || a >= f.melee.actors.len() {
                    continue;
                }
                let (y, scale) = (p.floor_y(side), p.lists[side].scale / 100.0);
                for s in &p.fight.p[side].sparks {
                    self.spark(s, y, scale, by(&f.melee, a));
                }
            }
        }
        // (last frame's aged out first: a life of 1 shows the frame it is spawned)
        self.step_effects();
        for at in blobs {
            self.effects.spawn(0x38, at, [0; 3], 0.0);
        }
        self.move_sounds();
        for p in f.pairs.iter_mut().filter(|p| p.hidden != [true; 2]) {
            p.move_sounds();
            self.sounds.append(&mut p.sounds);
        }
        self.force = Some(f);
    }

    /// Record `k` freed (0x25D638): its body stays where it fell.
    fn free_record(f: &mut Force, k: usize) {
        f.enemies[k] = None;
        f.active.retain(|&a| a != k);
        f.free.push_back(k);
        if let Some(p) = f.pairs.get_mut(k / 2) {
            p.hidden[k % 2] = true;
        }
    }

    /// The soldiers' records (0x25D750): the unplaced waiting their delay, the fallen counted (score, kills, the time
    /// bonus), the score falling, the long fallen freed.
    fn force_records(&mut self, f: &mut Force) {
        for k in 0..RECORDS {
            let Some(e) = f.enemies[k].as_mut() else { continue };
            e.counter = e.counter.saturating_add(1);
            if !e.placed {
                if e.counter >= e.event.at(0x1A) {
                    self.place(f, k);
                }
                continue;
            }
            if e.dead {
                e.since = e.since.saturating_add(1);
                if e.since > FREED {
                    // (0x263938: its name and 1P's move that felled it in the CAST, 361 at most a stage)
                    if f.cast.len() < 361 {
                        f.cast.push((e.event.name.clone(), e.by.clone()));
                    }
                    // (0x25D638 only moves the entry to the free list: the body stays where it fell, the CPUs' nearest
                    // 0x1B40B8 still sorts it [V PCSX2 mash 380-450])
                    Self::free_record(f, k);
                }
                continue;
            }
            e.since = e.since.saturating_add(1);
            if f.melee.actors[2 + k].health <= 0 {
                (e.dead, e.since, e.by) = (true, 0, f.said.as_ref().map(|s| s.1.clone()));
                f.kills += 1;
                f.since_kill = 0;
                f.fell = self.force_hips(&f.melee.actors[2 + k]);
                f.score = (f.score + u32::from(e.score)).min(999_999);
                let bonus = u32::from(e.event.at(0x1C));
                if bonus > 0 {
                    f.timer = (f.timer + bonus * 60).min(TIME_CAP);
                    f.bonus(bonus as u16);
                }
            } else if e.event.at(0x14) == 1 && e.score > (e.event.at(0x12) / 10).max(1) {
                e.score -= 1;
            }
        }
        // (each placed soldier's and the boss' hit frames (+0x257): 10 points, 0x2616A0 / 0x25D750. +0x257 is cleared
        // every frame (0x1A6DD8 -> 0x1A6398) and set by a hit that lands unguarded (slot +0x2B, 0x1A48F8 -> 0x1A4D90),
        // so a guarded hit, a grab and a throw's damage (0x1A4880, no slot) score nothing. A hit by the one move of kind
        // 0x0A (+0x170) links the CHAIN on contact, guarded or not, 0x1A5E20 -> 0x1B42B8: its nth link n x 100 points,
        // 1000 from the tenth (0x25D590), lost 0x80 frames after the last (0x1B4410))
        let hit: Vec<(usize, bool)> = (1..2 + RECORDS)
            .filter(|&a| if a == 1 { f.boss } else { f.enemies.get(a - 2).is_some_and(|e| e.as_ref().is_some_and(|e| e.placed)) })
            .filter(|&a| f.melee.actors.get(a).is_some_and(Fighter::struck_now))
            .map(|a| (a, f.melee.hits.iter().any(|h| h.1 == a && !h.3)))
            .collect();
        // (the popups' frame and the CHAIN line's, 0x25D1B8)
        let last = f.bonuses;
        f.popups.retain_mut(|p| {
            p.left -= 1;
            if p.kind != 1 {
                p.at[1] += 20.0;
            } else if p.left == 0 && p.row + 1 >= last {
                f.bonuses = 0;
            }
            p.left > 0
        });
        if f.chain_left > 0 {
            f.chain_left -= 1;
            if f.chain_left < 12 {
                f.chain_x -= 20;
            } else {
                f.chain_x += 20;
                if f.chain_x > 0 {
                    f.chain_x = 0;
                    f.chain_flash = (f.chain_flash - 8).max(0);
                }
            }
            if f.chain_left == 0 {
                f.chain = 0;
            }
        }
        for (a, clean) in hit {
            if clean {
                f.score += 10;
                if f.popups.iter().filter(|p| p.kind < 2).count() < 20 {
                    let at = self.force_hips(&f.melee.actors[a]);
                    f.popups.push(Popup { kind: 0, value: 10, at, left: 30, row: 0 });
                }
            }
            let by = f.melee.facing(a);
            if Self::force_list(f, self, by).word(f.melee.actors[by].mv, 2).is_some_and(|w| w >> 8 & 0xFF == 0x0A) {
                f.chain += 1;
                (f.chain_left, f.chain_flash) = (0x80, 0x80);
                f.score += if f.chain < 10 { f.chain * 100 } else { 1000 };
            }
        }
        f.score = f.score.min(999_999);
    }

    /// The items (0x25DB40, 0x25DEC8): the player's within reach picked up (LIFE UP heals and scores its amount,
    /// 0x25DB40; each counted in [`Force::taken`]), the timed ones gone.
    fn force_items(&mut self, f: &mut Force) {
        let max = self.max_health;
        let mut kept = vec![];
        for mut it in std::mem::take(&mut f.items) {
            // (co-op: the first player standing within reach)
            let by = f.players.iter().copied().find(|&a| {
                let p = f.melee.actors[a].hips;
                f.melee.actors[a].health > 0 && flat2(it.at[0] - p[0], it.at[2] - p[2]) <= PICKUP
            });
            if let Some(by) = by {
                f.taken[usize::from(it.kind).min(4)] += 1;
                if it.kind < 3 {
                    let a = &mut f.melee.actors[by];
                    a.health = (a.health + i32::from(it.amount)).min(max);
                    f.score = (f.score + u32::from(it.amount)).min(999_999);
                }
                f.popups.push(Popup { kind: 2 + it.kind.min(4) as u8, value: it.amount, at: it.at, left: 60, row: 0 });
                continue;
            }
            it.age = it.age.wrapping_add(1);
            if it.left > 0 {
                it.left -= 1;
                if it.left == 0 {
                    continue;
                }
            }
            kept.push(it);
        }
        f.items = kept;
    }

    /// A door's sound as it starts to move, but not in the stage's first 3 frames (FM+0x1DD4, 0x25F7B0 / 0x2610xx).
    fn door_sound(&mut self, f: &Force) {
        if let Some(d) = f.stage.door_sound.as_ref().filter(|_| f.frames >= 3) {
            self.sounds.push(Sound { file: self.root.join(&d.file), volume: d.volume, speed: 1.0, voice: None, loop_at: None });
        }
    }

    /// The objects' frame (FM+0x1DE8's closes counted down; 0x202158, 0x201D50): each one moving takes its motion's
    /// share of a frame, at its last frame opening ends open (its walls off: +0x5C bit 0) and closing shut; the walls
    /// placed again when one moved.
    fn force_doors(&mut self, f: &mut Force) {
        let mut due = vec![];
        f.closing.retain_mut(|(id, n)| {
            *n -= 1;
            (*n != 1) || {
                due.push(*id);
                false
            }
        });
        for id in due {
            if f.door_to(id, 1) {
                self.door_sound(f);
            }
        }
        let mut moved = false;
        for (o, d) in f.stage.objects.iter().zip(&mut f.doors) {
            let Some(m) = (match d.state {
                0 => o.open,
                1 => o.close,
                _ => None,
            }) else {
                continue;
            };
            if d.left <= 0 {
                continue;
            }
            let n = f32::from(m.frames);
            d.shift.iter_mut().zip(m.shift).for_each(|(s, m)| *s += m / n);
            // (the turns about y: no other in the data)
            d.turn += m.turn[1] / n;
            d.left -= 1;
            if d.left == 0 {
                d.state += 2;
            }
            moved = true;
        }
        if moved {
            self.door_walls(f);
        }
    }

    /// The walls with the objects where they stand, an open one's quads without a normal (no wall test takes them).
    /// shortcut: stage 2's objects, without motions, are its barriers that wall hits break once event 12 lets them
    /// (event 11 at once, 20 not, 24 builds one again, condition 5 its end): they stand open; upgrade with the breakable
    /// objects' pause (POS runtime +0x1D, +0x1E) in kumite_sim::breaks.
    fn door_walls(&mut self, f: &mut Force) {
        let mut walls = f.shut.to_vec();
        for (o, d) in f.stage.objects.iter().zip(&f.doors) {
            for &q in &o.quads {
                if let Some(w) = walls.get_mut(q) {
                    w.0 = w.0.map(|c| d.at(o, c, 1.0));
                    w.1 = if d.state == 2 || (o.open.is_none() && o.close.is_none()) { [0.0; 3] } else { d.at(o, w.1, 0.0) };
                }
            }
        }
        let walls: Arc<[kumite_sim::t4::Wall]> = walls.into();
        self.walls = walls.clone();
        f.melee.set_walls(walls);
    }

    /// The camera (0x25CC18): its yaw turned toward the look point (at most [`TURN`] a frame), the fight camera on the
    /// player and a point that far along the yaw (the ending's: on the boss and the hidden player's point).
    fn force_camera(&mut self, f: &mut Force) {
        let lead = f.lead();
        let p = f.melee.actors[lead].hips;
        let want = (f.look[0] - p[0]).datan2(f.look[2] - p[2]);
        let mut d = want - f.yaw;
        while d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        }
        while d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        f.yaw += d.clamp(-TURN, TURN);
        // (its other one: the nearest standing foe within 3000 mm (0x25CCF0), else a point 1500 mm along the yaw)
        // shortcut: past 3000 mm the game takes the nearest of its own points ahead (FM+0x1B5C); upgrade with them
        let d2 = |q: [f32; 3]| flat2(q[0] - p[0], q[2] - p[2]);
        let near = (1..f.melee.actors.len())
            .filter(|&a| a != lead && !f.players.contains(&a) && f.melee.standing(a))
            .map(|a| f.melee.actors[a].hips)
            .filter(|&q| d2(q) <= 3000.0 * 3000.0)
            .min_by(|a, b| d2(*a).total_cmp(&d2(*b)));
        let mut v = f.melee.actors[lead].clone();
        let to = if f.ending { f.look } else { near.unwrap_or([p[0] + f.yaw.dsin() * 1500.0, p[1], p[2] + f.yaw.dcos() * 1500.0]) };
        v.shift([to[0] - p[0], to[2] - p[2]]);
        let mut u = f.melee.actors[lead].clone();
        // (co-op, OpenKumite's own: the pair about the living players' middle along the same line, as far each way
        // as the farthest of them and at least half the lone point's 1500 mm, so the camera keeps them all)
        let up: Vec<[f32; 3]> = f.players.iter().map(|&a| &f.melee.actors[a]).filter(|a| a.health > 0).map(|a| a.hips).collect();
        if up.len() > 1 {
            let n = up.len() as f32;
            let c = [up.iter().map(|q| q[0]).sum::<f32>() / n, up.iter().map(|q| q[2]).sum::<f32>() / n];
            let r = up.iter().map(|q| flat2(q[0] - c[0], q[2] - c[1])).fold(0.0f32, f32::max).sqrt().max(750.0);
            let (dx, dz) = (to[0] - c[0], to[2] - c[1]);
            let len = flat2(dx, dz).sqrt().max(1.0);
            let (ex, ez) = (dx / len * r, dz / len * r);
            u.shift([c[0] - ex - p[0], c[1] - ez - p[2]]);
            v = f.melee.actors[lead].clone();
            v.shift([c[0] + ex - p[0], c[1] + ez - p[2]]);
        }
        // (the fight camera frames its pair over the floor at 0 (0x21E0C8): the rules' heights are over the floor under
        // each, the lead's taken as the camera's 0 (stage 1's boss room is 8 m up), and its eye's floor (0x218F10) there)
        let fl = self.floor.clone();
        let g = fl.as_deref().and_then(|fl| fl.top(Vec3::new(p[0], 0.0, p[2]))).unwrap_or(0.0);
        f.ground = g;
        let l = Self::force_list(f, self, lead);
        // (the ending's pair in the records' order, the hidden player first: PCSX2 job t4force3's eye on its side)
        f.melee.fight.p = if f.ending { [v, u] } else { [u, v] };
        f.melee.fight.eye_floor(|e, was| fl.as_deref().map_or(was, |fl| fl.eye(Vec3::new(e[0], 0.0, e[2]), was + g) - g));
        f.melee.fight.step_camera([&l, &l]);
        {
            let a = &f.melee.actors;
            // (the PS2's places are the stage's: ours' heights over the floor under each, that floor added)
            let body = |k: usize| a.get(k).map_or((p, false), |b| (self.force_hips(b), b.health > 0));
            let foe = f.melee.target.get(lead).copied().unwrap_or(lead);
            // (the lead's camera point, 0x21DE88: in the stance its root, else bone 0)
            let me = kumite_sim::t4::Camera::point(&a[lead], &l);
            let me = [me[0], me[1] + self.force_hips(&a[lead])[1] - a[lead].hips[1], me[2]];
            f.follow.step(me, foe, !f.boss && foe == 1, body, |q| fl.as_deref().map_or(g, |fl| fl.eye(Vec3::new(q[0], 0.0, q[2]), p[1] + g)));
        }
        f.group = (f.players.len() > 1 && !f.ending).then(|| self.group_view(f));
        // (mode 8 over the fight camera while its keys last; the slot's mode 0 goes on from where it ends)
        // (PCSX2: 199 frames of a 200-key camera, then mode 0)
        let keys = |k: &Self, c: usize| k.data[1].cameras["cameras"][c]["keys"].as_array().map_or(0, Vec::len);
        if self.shot.is_some_and(|s| s.4 + 1 >= keys(self, s.1) as u32) {
            self.shot = None;
        }
        f.entrance_fov = None;
        if let Some((eye, at, fov)) = self.entrance_view() {
            f.entrance_fov = Some(fov);
            (f.follow.eye, f.follow.at) = ((eye * tekken::UNITS).into(), (at * tekken::UNITS).into());
            if let Some(s) = self.shot.as_mut() {
                s.4 += 1;
            }
        }
    }

    /// The boss's entrance camera this frame ([`T4Fight::shot_view`] in the detmath's turn: Force's camera is its state;
    /// PCSX2 job t4force3 #13, Heihachi's camera 6 within 0.1 mm, 2 z off the other way round).
    fn entrance_view(&self) -> Option<(Vec3, Vec3, f32)> {
        let (_, c, at, facing, n) = self.shot?;
        let keys = self.data[1].cameras["cameras"][c]["keys"].as_array()?;
        let key = keys.get((n as usize).min(keys.len().checked_sub(1)?))?;
        let v = |i: usize| key[i].as_f64().unwrap_or(0.0) as f32;
        let (s, c) = (f32::from(facing) * std::f32::consts::TAU / 65536.0).dsin_cos();
        let (fwd, left) = (Vec3::new(s, 0.0, c), Vec3::new(-c, 0.0, s));
        let place = |x: f32, y: f32, z: f32| at + fwd * x + Vec3::Y * y + left * z;
        Some((place(v(0), v(1), v(2)), place(v(3), v(4), v(5)), v(7).to_radians()))
    }

    fn force_body_shown(&self, pairs: &[T4Fight], a: usize) -> bool {
        if a < 2 {
            !self.hidden[a]
        } else {
            pairs.get((a - 2) / 2).is_some_and(|p| !p.hidden[(a - 2) % 2])
        }
    }

    /// The actors into the fights that draw them.
    fn show_force(&mut self, f: &mut Force) {
        // Before the boss arrives, its hidden slot is a placeholder for attack aim.
        // A fighter without a visible opponent keeps the motion's head direction.
        self.track_melee(&mut f.melee, |a| self.force_body_shown(&f.pairs, a));
        let a = &f.melee.actors;
        self.fight = f.melee.fight.clone();
        self.fight.p = [a[0].clone(), a[1].clone()];
        for (k, p) in f.pairs.iter_mut().enumerate() {
            // The main fight owns the camera and breakable objects. The draw pairs
            // only need the two actors, and no pose at all for an empty pair.
            if p.hidden == [true; 2] {
                continue;
            }
            // (the last pair's second body alone with three players: its first's, hidden)
            let one = |i: usize| a.get(i).or_else(|| a.get(2 + 2 * k)).cloned().unwrap_or_default();
            p.fight.p = [one(2 + 2 * k), one(3 + 2 * k)];
        }
    }

    /// A foreground body can fill the entire picture as the scripted camera
    /// travels through it. Cull the whole model close to the lens so a slice
    /// through a skinned mesh cannot leave disconnected pieces on screen.
    pub fn force_obstructs_view(&self, i: usize) -> bool {
        let Some(f) = &self.force else { return false };
        if (f.entrance_fov.is_some() && i == 1) || (f.entrance_fov.is_none() && f.players.contains(&i)) {
            return false;
        }
        let Some(actor) = f.melee.actors.get(i) else { return false };
        let eye = f.group.filter(|_| f.entrance_fov.is_none()).map_or_else(|| Vec3::from(f.follow.eye), |g| g.eye);
        flat2(eye.x - actor.hips[0], eye.z - actor.hips[2]) < 950.0 * 950.0 && (eye.y - self.force_hips(actor)[1]).abs() < 1300.0
    }

    /// Scripted entrances take priority over both gameplay cameras.
    pub(super) fn force_view(&self, f: &Force) -> (Vec3, Vec3, Option<f32>) {
        // (the entrance's key written into the camera this frame, its own fov)
        if let Some(fov) = f.entrance_fov {
            return (Vec3::from(f.follow.eye) / tekken::UNITS, Vec3::from(f.follow.at) / tekken::UNITS, Some(fov));
        }
        if let Some(g) = f.group {
            return (g.eye / tekken::UNITS, g.aim / tekken::UNITS, Some(g.fov));
        }
        let half = |deg: f32| (deg.to_radians() / 2.0).tan();
        let fov = 2.0 * (224.0 / 640.4927 * half(FOLLOW_FOV) / half(kumite_sim::t4::FIGHT_FOV)).atan();
        (Vec3::from(f.follow.eye) / tekken::UNITS, Vec3::from(f.follow.at) / tekken::UNITS, Some(fov))
    }

    /// OpenKumite co-op. Follow the route from slightly above and to one side.
    /// Switching to the lead's current enemy at a wall can reverse the view in one frame.
    fn group_view(&self, f: &Force) -> GroupView {
        let mut points = [Vec3::ZERO; 4];
        let mut n = 0;
        for &i in f.players.iter().take(points.len()) {
            let player = &f.melee.actors[i];
            if player.health > 0 {
                points[n] = Vec3::from(self.force_hips(player));
                n += 1;
            }
        }
        if n == 0 {
            points[0] = Vec3::from(self.force_hips(&f.melee.actors[f.lead()]));
            n = 1;
        }
        let team = &points[..n];
        let center = team.iter().copied().sum::<Vec3>() / n as f32;
        let aim = f.group.map_or(center, |g| g.aim.lerp(center, 0.15));
        let radius = team.iter().map(|p| p.distance(aim)).fold(0.0f32, f32::max);
        let (sin, cos) = (f.yaw + 0.36).dsin_cos();
        let dist = (2900.0 + radius).clamp(4250.0, 8000.0);
        let want = aim - Vec3::new(sin, 0.0, cos) * dist;
        // Slide along each wall with 200 mm clearance. Ease in at a pillar's
        // edge before it crosses the sight line, then recheck the interpolated eye.
        let held = |mut eye: Vec3, margin: f32| {
            for (q, n) in self.walls.iter() {
                let (n, p0) = (Vec3::from(*n), Vec3::from(q[0]));
                let (da, de) = ((aim - p0).dot(n), (eye - p0).dot(n));
                if da <= 0.0 || de >= 200.0 || de >= da {
                    continue;
                }
                let hit = aim.lerp(eye, (da / (da - de)).min(1.0));
                let (lo, hi) = q.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), c| (lo.min(Vec3::from(*c)), hi.max(Vec3::from(*c))));
                let gap = hit.distance(hit.clamp(lo, hi));
                if gap < margin {
                    let stop = eye + n * (200.0 - de).min(da - de);
                    let k = gap / margin;
                    eye = stop.lerp(eye, k * k);
                }
            }
            eye
        };
        let clear = held(want, 900.0);
        let mut eye = f.group.map_or(clear, |g| held(g.eye.with_y(aim.y).lerp(clear, 0.08), 200.0));
        let height = aim.y + 1850.0 + (4250.0 - eye.distance(aim)).max(0.0) * 0.35;
        eye.y = f.group.map_or(height, |g| g.eye.y + (height - g.eye.y) * 0.12);
        // (OpenKumite's own: a body at the eye (co-op's players, a soldier the eye was held behind) has it over its head:
        // 1.6 m over the hips within 600 mm across, none from 1200 mm)
        for a in (0..f.melee.actors.len()).filter(|&a| f.melee.actors[a].hips[0] < PARKED - 1000.0 && (a != 1 || f.boss) && f.enemies.get(a.wrapping_sub(2)).is_none_or(Option::is_some)) {
            let b = &f.melee.actors[a];
            let d = flat2(b.hips[0] - eye.x, b.hips[2] - eye.z);
            if d < 1200.0 * 1200.0 {
                let over = self.force_hips(b)[1] + 1600.0 * (1.0 - ((d.sqrt() - 600.0) / 600.0).clamp(0.0, 1.0));
                eye.y = eye.y.max(over);
            }
        }
        // Fit the team inside the 4:3 safe area. Widen quickly for a new arrival,
        // then ease back to avoid pumping the zoom with each attack.
        let forward = (aim - eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward);
        let mut half = 224.0f32 / 640.4927;
        for &p in team {
            let delta = p - eye;
            let depth = delta.dot(forward).max(1.0);
            let width = (delta.dot(right).abs() + 420.0) * 0.75;
            let height = delta.dot(up).abs() + 1000.0;
            half = half.max(width.max(height) / depth);
        }
        let want = (2.0 * half.atan()).min(75.0f32.to_radians());
        let fov = f.group.map_or(want, |g| g.fov + (want - g.fov) * if want > g.fov { 0.25 } else { 0.035 });
        GroupView { eye, aim, fov }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn areas_turn() {
        let a = Area { id: 0, at: [1000.0, 0.0, 0.0], half: [500.0, 0.0, 100.0], angle: std::f32::consts::FRAC_PI_2 };
        assert!(inside(&a, [1000.0, 400.0]));
        assert!(!inside(&a, [1400.0, 0.0]));
        assert!(holds(3, 5, 5) && !holds(4, 5, 5) && holds(5, 4, 5) && holds(0, 5, 5));
    }

    /// Kazuya's two belt tails are file bones 110..112 and 113..115, both rooted on bone 12.
    /// Measure in waist space so body movement alone cannot pass the test.
    #[test]
    fn belt_moves_in_force_and_keeps_its_pose_across_joins() {
        let Some(pack) = std::env::var_os("OK_T4_PACK") else { return };
        let root = Path::new(&pack).join("assets");
        let tips = |f: &T4Fight, actor| {
            let (pair, side) = f.body(actor).unwrap();
            let bones = &pair.bones[side];
            let (pose, _) = pair.pose(side);
            let waist = pose[bones[12]].inverse();
            [112, 115].map(|i| waist.transform_point3(pose[bones[i]].w_axis.truncate()))
        };
        for partner in [false, true] {
            let lead = if partner { 0 } else { 14 };
            let mut f = T4Fight::load(&root, [lead, 4], [1, 1], None, Arc::default()).unwrap();
            let (stage, kinds) = Force::load(&root, 12).unwrap();
            f.force(stage, kinds);
            if partner {
                f.force_join(14, 1, false).unwrap();
            }
            let actor = *f.force.as_ref().unwrap().players.last().unwrap();
            let pads = [Pad { right: true, ..Pad::default() }; 4];
            f.step_force(&pads);
            let first = tips(&f, actor);
            let mut travel = [0.0_f32; 2];
            for _ in 0..90 {
                f.step_force(&pads);
                let now = tips(&f, actor);
                for i in 0..2 {
                    assert!(now[i].is_finite());
                    travel[i] = travel[i].max(now[i].distance(first[i]));
                }
            }
            assert!(travel.iter().all(|&d| d > 5.0), "belt travel in mm: {travel:?}");
            if partner {
                let before = tips(&f, actor);
                f.force_join(1, 3, false).unwrap();
                assert_eq!(tips(&f, actor), before);
                let third = f.force.as_ref().unwrap().players[2];
                let (pair, side) = f.body(third).unwrap();
                assert_eq!(pair.costume[side], 1);
                assert!(pair.cloth[side].is_some());
            }
            f.step_force(&pads);
            f.force.as_mut().unwrap().over = Some(true);
            let frozen = tips(&f, actor);
            f.step_force(&pads);
            assert_eq!(tips(&f, actor), frozen);
        }
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: stage 1 with nobody at the pad plays the same twice over; its start list places
    /// the player at point 0, sets the timer and its first soldiers come, and the player falls (or time runs out).
    #[test]
    fn stage_one_runs() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let run = || {
            let mut f = T4Fight::load(&root, [0, 1], [1, 1], None, Arc::default()).unwrap();
            let (stage, kinds) = Force::load(&root, 12).unwrap();
            f.force(stage, kinds);
            let (mut trace, mut placed) = (Vec::new(), 0);
            for _ in 0..60 * 120 {
                f.step_force(&[Pad::default()]);
                let g = f.force.as_ref().unwrap();
                placed = placed.max(g.enemies.iter().flatten().filter(|e| e.placed).count());
                trace.push(format!("{:?}", g.melee.actors.iter().map(|a| (a.hips, a.health)).collect::<Vec<_>>()));
                if g.over.is_some() {
                    break;
                }
            }
            let g = f.force.as_ref().unwrap();
            (trace, placed, g.over, g.timer)
        };
        let (a, placed, over, _) = run();
        let (b, ..) = run();
        assert!(a == b, "the runs part at frame {:?}", a.iter().zip(&b).position(|(x, y)| x != y));
        assert!(placed >= 3, "no soldiers came: {placed}");
        assert_eq!(over, Some(false), "the idle player neither fell nor ran out of time");
    }

    // An entrance can explicitly wait for a player to approach. For example, a
    // stationary stage 1 sentry loops move 697 until requirement 0x18 (3000 mm).
    // A long approach is not an AI stall. Count every frame after the gate opens.
    fn waiting_for_approach(l: &MoveList, s: &Fighter) -> bool {
        let Some(first) = l.word(s.mv, 3) else { return false };
        let Some([0, req, _, _, _]) = l.moves.cancels.get(first as usize) else { return false };
        let Some([0x8000, _, back, _, _]) = l.moves.cancels.get(first as usize + 1) else { return false };
        *back == s.mv && matches!(l.moves.requirements.get(*req as usize), Some([0x18, limit]) if s.dist > f32::from(*limit))
    }

    /// Stage 1 for `frames` with the Force test video's scripts (t4force1: 1P's loop, 2P..4P joining at 5, 7 and 9 s
    /// with theirs): the longest stand of a soldier (its root in place out of an attack), its longest lie with health
    /// left, and the frames by how many soldiers attack at once (PCSX2's measurement's terms, t4ai2_s/ps/an.py).
    fn soldiers(root: &Path, players: usize, frames: usize, p1: &str) -> (u32, u32, [u32; 8]) {
        let arena = kumite_assets::Stage::load(&root.join("t4/force/stage_12.glb")).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let ground = Arc::new(arena.ground.iter().flatten().copied().collect());
        // (the measured scene, t4force1's s1_start: Kazuya in costume 1 (button 3), Force's 160 % health, the walls)
        let mut f = T4Fight::load(root, [14, 5], [3, 1], Some(Arc::new(floor)), ground).unwrap();
        f.max_health = kumite_sim::t4::HEALTH * 160 / 100;
        f.start_health = [f.max_health; 2];
        f.set_walls(arena.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        let (stage, kinds) = Force::load(root, 12).unwrap();
        f.force(stage, kinds);
        let loops = [p1, "f,n*2,f*40,d/f+1,n*20,1,n*4,2,n*16", "f*10,1,n*3,1,n*3,2,n*14,b*14,3,n*20,b*10", "f,n*2,f*24,1,n*3,1,n*3,2,n*14,b*10,3,n*20"];
        let pads: Vec<Vec<Pad>> = loops.iter().map(|l| tekken::parse_script(l).unwrap()).collect();
        let n = 2 + RECORDS;
        let (mut still, mut lie, mut was) = (vec![0u32; n], vec![0u32; n], vec![[0.0f32; 2]; n]);
        let (mut most_still, mut most_lie) = (vec![0u32; n], vec![0u32; n]);
        let mut hist = [0; 8];
        for k in 0..frames {
            for (j, at) in [300, 420, 540].into_iter().enumerate().take(players - 1) {
                if k == at {
                    f.force_join([3, 6, 9][j], 1, false).unwrap();
                }
            }
            let start = [0, 320, 440, 560];
            let now: Vec<Pad> = (0..players).map(|j| k.checked_sub(start[j]).map_or(Pad::default(), |t| pads[j][t % pads[j].len()])).collect();
            f.step_force(&now);
            let g = f.force.as_ref().unwrap();
            if g.over.is_some() {
                break;
            }
            let mut att = 0;
            for a in 2..n {
                let s = &g.melee.actors[a];
                let live = g.enemies[a - 2].as_ref().is_some_and(|e| e.placed && !e.dead) && s.health > 0;
                let l = T4Fight::force_list(g, &f, a);
                let attack = l.word(s.mv, 12).unwrap_or(0) & 0xFF != 0;
                let down = l.word(s.mv, 1).unwrap_or(0) & 0x404 != 0;
                let moved = flat2(s.root[0] - was[a][0], s.root[1] - was[a][1]) > 1.0;
                was[a] = s.root;
                att += usize::from(live && attack);
                still[a] = if live && !attack && !down && !moved && !waiting_for_approach(&l, s) { still[a] + 1 } else { 0 };
                lie[a] = if live && down { lie[a] + 1 } else { 0 };
                most_still[a] = most_still[a].max(still[a]);
                most_lie[a] = most_lie[a].max(lie[a]);
            }
            hist[att.min(7)] += 1;
        }
        let g = f.force.as_ref().unwrap();
        eprintln!("{players}P: frames {} 1P health {} kills {} stand {most_still:?} lie {most_lie:?} attacking {hist:?}", g.frames, g.melee.actors[0].health, g.kills);
        (most_still.into_iter().max().unwrap_or(0), most_lie.into_iter().max().unwrap_or(0), hist)
    }

    /// `OK_T4_PACK=… OK_T4_FORCE_TRACE=out.jsonl OK_T4_FORCE_SCRIPT=<pad script> OK_T4_FORCE_FRAMES=N cargo test
    /// --release force_trace`: stage 1 as the app plays it (the arena's floor and ground, Kazuya), one JSON line a frame
    /// in PCSX2's trace's terms (t4forcere_s/ps/ft.py): per actor root x / z, hips, health, move, frame, foe, and the drawn
    /// body's lowest node and the floor under its hips (mm).
    #[test]
    fn force_trace() {
        let (Some(p), Some(out)) = (std::env::var_os("OK_T4_PACK"), std::env::var_os("OK_T4_FORCE_TRACE")) else {
            eprintln!("skipped: OK_T4_PACK / OK_T4_FORCE_TRACE unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let arena = kumite_assets::Stage::load(&root.join("t4/force/stage_12.glb")).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let ground = Arc::new(arena.ground.iter().flatten().copied().collect());
        // (the PCSX2 traces' fighters: 1P 14 in costume 1 (+0x48 57: button 3, s1_start), the stage's boss 5 (+0x40))
        let mut f = T4Fight::load(&root, [14, 5], [3, 1], Some(Arc::new(floor)), ground).unwrap();
        // (the app's: TEKKEN FORCE's full health, 160 %)
        f.max_health = kumite_sim::t4::HEALTH * 160 / 100;
        f.start_health = [f.max_health; 2];
        // (the stage's walls, as the app sets them)
        f.set_walls(arena.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        let (stage, kinds) = Force::load(&root, 12).unwrap();
        f.force(stage, kinds);
        // (`OK_T4_FORCE_SEEDS=file.json`: per frame [seed, g2, effects' draws] or null, rand()'s state set before the
        // step: the PCSX2 trace's before that frame's first sim draw, so both draw the same numbers; then the effects'
        // draws before the CPUs')
        let seeds: Vec<Option<Vec<u32>>> = std::env::var("OK_T4_FORCE_SEEDS").map_or(Vec::new(), |p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap());
        let script = std::env::var("OK_T4_FORCE_SCRIPT").unwrap_or_else(|_| "n".into());
        let pads = tekken::parse_script(&script).unwrap();
        let frames: usize = std::env::var("OK_T4_FORCE_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(3600);
        let mut w = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
        // (`OK_T4_FORCE_BLINK=a,b`: 1P's and the phantom's blink waits at the trace's frame 1, from its RAM)
        if let Ok(v) = std::env::var("OK_T4_FORCE_BLINK") {
            let g = f.force.as_mut().unwrap();
            for (a, b) in v.split(',').enumerate() {
                g.melee.actors[a].face.blink = b.parse().unwrap();
            }
        }
        // (`OK_T4_FORCE_CPU=file.json`: {actor: {offset: word}}, the soldiers' CPU words at the trace's frame 1, from its RAM)
        if let Ok(p) = std::env::var("OK_T4_FORCE_CPU") {
            let words: std::collections::BTreeMap<usize, std::collections::BTreeMap<usize, i32>> = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
            let g = f.force.as_mut().unwrap();
            for (a, ws) in words {
                let c = g.melee.cpu[a].as_mut().unwrap();
                ws.into_iter().for_each(|(o, v)| c.side[0].set(o, v));
            }
        }
        for k in 0..frames {
            if let Some(Some(s)) = seeds.get(k) {
                let m = &mut f.force.as_mut().unwrap().melee;
                (m.fight.rand.seed, m.fight.rand.g2, m.fx_draws) = (s[0], s[1], s.get(2).map_or(0, |&n| n as usize));
            }
            f.step_force(&[pads[k % pads.len()]]);
            let g = f.force.as_ref().unwrap();
            // (the drawn body: its lowest bone's height and the floor under its hips the drawing takes)
            let drawn = |t: &T4Fight, s: usize| {
                let (pose, place) = t.pose(s);
                let ys: Vec<f32> = t.bones[s].iter().filter_map(|&n| pose.get(n)).map(|m| ((place * *m).w_axis.y * tekken::UNITS).round()).collect();
                (ys.iter().copied().fold(f32::MAX, f32::min), t.floor_y(s), ys)
            };
            let rows: Vec<serde_json::Value> = (0..g.melee.actors.len())
                .map(|a| {
                    let s = &g.melee.actors[a];
                    let (low, fl, ys) = match a {
                        0 | 1 => drawn(&f, a),
                        a => drawn(&g.pairs[(a - 2) / 2], (a - 2) % 2),
                    };
                    let l = T4Fight::force_list(g, &f, a);
                    let (attack, down) = (l.word(s.mv, 12).unwrap_or(0) & 0xFF != 0, l.word(s.mv, 1).unwrap_or(0) & 0x404 != 0);
                    serde_json::json!([
                        s.root[0],
                        s.root[1],
                        s.hips,
                        s.health,
                        s.mv,
                        s.frame,
                        g.melee.facing(a),
                        low,
                        fl,
                        attack,
                        down,
                        ys,
                        s.dist,
                        g.melee.cpu[a].as_ref().map(|c| [c.side[0].w(0x18), c.side[0].w(0x8C), c.side[0].w(8)]),
                        s.mats().iter().map(|m| m[3][1].round()).collect::<Vec<_>>()
                    ])
                })
                .collect();
            let hits: Vec<_> = g.melee.hits.iter().map(|h| format!("{h:?}")).collect();
            serde_json::to_writer(
                &mut w,
                &serde_json::json!({ "k": k, "f": rows, "hits": hits, "rand": [g.melee.fight.rand.seed, g.melee.fight.rand.g2], "foe": [g.foe, g.pending, g.detour], "ghost": g.ghost }),
            )
            .unwrap();
            std::io::Write::write_all(&mut w, b"\n").unwrap();
            if g.over.is_some() {
                break;
            }
        }
    }

    /// `OK_T4_PACK=… cargo test --release flying_bodies`: Kazuya's airborne moves hit in TEKKEN FORCE as in PCSX2's RAM
    /// (t4forcere_s/st/ee.bin, list 0x14B7F20): 707 +8 0xA1F, +0x2C 0x0D140D03, +0x30 0x1601; 1 active to 0x19; 64 none.
    #[test]
    fn flying_bodies() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let mut l = MoveList::load(&Path::new(&p).join("assets/t4/fighters/14.json")).unwrap();
        l.force_bodies();
        let w = |m: u32| [2, 11, 12].map(|k| l.word(m, k).unwrap());
        assert_eq!((w(707), w(1)[2], w(64)), ([0xA1F, 0x0D14_0D03, 0x1601], 0x1901, [0x40_0412, 0x0108_0008, 0xE0C]));
    }

    /// `OK_T4_PACK=… cargo test --release soldiers_keep_fighting -- --nocapture`
    #[test]
    fn soldiers_keep_fighting() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let video = "f,n*2,f*30,1,n*4,2,n*16,1+2,n*25";
        // (PCSX2's measurement t4ai2_s/ps/m.py: walking in two of four rounds of seven presses 7 frames apart)
        let mash = [true, true, false, false].map(|walk| ["1", "1", "2", "3", "4", "1", "2"].map(|b| if walk { format!("f+{b}*7,f*7") } else { format!("{b}*7,n*7") }).join(",")).join(",");
        // PCSX2 (stage 1, MEDIUM; t4ai2_s/ps): stands of 250 frames at most idle, 1090 mashing; lies of 111 frames at
        // most (the wake-up 0x1D1678 by 180); 3 soldiers at once attacking in 1.2 % of the frames mashing, 0 idle (the
        // PS2's Force has one player: the crowd is measured alone)
        for (players, frames, p1, stand) in [(1, 60 * 60, "n", 250), (1, 60 * 100, mash.as_str(), 1090), (1, 60 * 60, video, 1090), (4, 60 * 80, video, 1090)] {
            let (still, lie, hist) = soldiers(&root, players, frames, p1);
            let crowd: u32 = hist[3..].iter().sum();
            assert!(still <= stand && lie <= 111 && (players > 1 || crowd * 1000 <= hist.iter().sum::<u32>() * 12), "{players}P {p1}: stand {still}, lie {lie}, attacking {hist:?}");
        }
    }

    /// `OK_T4_CAM=<job t4force3's cam6.jsonl> cargo test --release follow_as_ps2`: [`Follow`] on stage 1's PCSX2 frames
    /// (`OK_T4_CAM_PHASE=B` with cam10_cam.jsonl: stage 4's boss room, #10 B: ours 0.15 / 1.5 cm)
    /// (#6 A: the manager's point 0, rec0's target's +0xE00, from the drawn camera of the first) keeps the drawn eye
    /// and look-at within 5 cm across (x, z) every frame, half of them within 1.5 cm (ours 1.0 / 4.8).
    #[test]
    fn follow_as_ps2() {
        let Some(p) = std::env::var_os("OK_T4_CAM") else {
            eprintln!("skipped: OK_T4_CAM unset");
            return;
        };
        let rows: Vec<Vec<serde_json::Value>> = std::fs::read_to_string(p).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        // (`OK_T4_CAM_PHASE=B`: job t4force3's cam10_cam.jsonl B, stage 4 from boss.p2s; `R`: cam13_cam.jsonl, the boss
        // fight in the hall from bossroom.p2s)
        let phase = std::env::var("OK_T4_CAM_PHASE").unwrap_or_else(|_| "A".into());
        let rows: Vec<_> = rows.iter().filter(|r| r[0] == phase.as_str() && r.len() > 72).collect();
        let v = |r: &Vec<serde_json::Value>, i: usize| -> [f32; 3] { std::array::from_fn(|k| r[i + k].as_f64().unwrap() as f32) };
        assert!(rows.len() >= 2, "no camera samples for phase {phase}");
        let (eye, at) = (v(rows[0], 50), v(rows[0], 54));
        let mut f = Follow { eye, at, foe: Some(0), point: v(rows[0], 70), ..Default::default() };
        let mut off = vec![];
        for w in rows.windows(2) {
            let (r, t) = (w[1], v(w[1], 70));
            let (eye, at) = (v(r, 50), v(r, 54));
            // (frames the log missed (rec0 +0x6DC, a byte; 5-9 at each still): their points are unknown, so the camera
            // starts again from the PS2's after the gap and only unbroken frames are compared)
            if (r[1].as_i64().unwrap() - w[0][1].as_i64().unwrap()).rem_euclid(256) != 1 {
                (f.eye, f.at) = (eye, at);
                continue;
            }
            f.step(v(r, 37), 0, false, |_| (t, true), |_| 0.0);
            off.push([0, 2].iter().map(|&k| (f.eye[k] - eye[k]).abs().max((f.at[k] - at[k]).abs())).fold(0.0, f32::max));
        }
        off.sort_by(f32::total_cmp);
        assert!(!off.is_empty(), "no consecutive camera samples for phase {phase}");
        eprintln!("camera phase {phase}: {} frames, median {:.3} mm, max {:.3} mm in X/Z", off.len(), off[off.len() / 2], off[off.len() - 1]);
        assert!(off[off.len() / 2] < 15.0 && off[off.len() - 1] < 50.0, "median {} most {}", off[off.len() / 2], off[off.len() - 1]);
    }

    /// `OK_T4_PACK=… cargo test --release boss_camera_on_its_floor`: stage 1's boss room (8 m up), the camera looks at the
    /// fight from over its floor: its aim within 1.5 m of the lead's hips, its eye over the room's floor, every frame.
    #[test]
    fn boss_camera_on_its_floor() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let arena = kumite_assets::Stage::load(&root.join("t4/force/stage_12.glb")).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let mut f = T4Fight::load(&root, [0, 1], [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        let (stage, kinds) = Force::load(&root, 12).unwrap();
        f.force(stage, kinds);
        f.force_boss();
        let (eye, aim, _) = f.camera();
        assert!(eye.distance(aim) > 1.0 && eye.y > 7.0, "invalid initial boss view {eye} to {aim}");
        // (the boss held: the bound is for the camera over fighters on their feet, a juggle's fall outruns its aim)
        if let Some(g) = f.force.as_mut() {
            g.melee.cpu[1] = None;
        }
        for k in 0..600 {
            f.step_force(&[Pad::default()]);
            let g = f.force.as_ref().unwrap();
            let (eye, aim, _) = f.force_view(g);
            let hips = f.force_hips(&g.melee.actors[g.lead()])[1] / tekken::UNITS;
            assert!(hips > 7.0, "the lead off the boss room's floor at frame {k}: {hips}");
            assert!((aim.y - hips).abs() < 1.5 && eye.y > g.ground / tekken::UNITS, "frame {k}: eye {eye}, aim {aim}, hips {hips}");
        }
    }

    /// `OK_T4_PACK=… OK_T4_CAM13=<t4force3_s/ps/cam13.jsonl> cargo test --release entrance_as_ps2`: stage 4's boss starts
    /// move 1020 at its point: the drawn camera is its camera 6 (mode 8) for 199 frames, as PCSX2 job t4force3 #13's
    /// rows in slot mode 8 (bossroom.p2s): eye and look-at within 5 mm every frame.
    #[test]
    fn entrance_as_ps2() {
        let (Some(p), Some(log)) = (std::env::var_os("OK_T4_PACK"), std::env::var_os("OK_T4_CAM13")) else {
            eprintln!("skipped: OK_T4_PACK / OK_T4_CAM13 unset");
            return;
        };
        let rows: Vec<Vec<serde_json::Value>> = std::fs::read_to_string(log).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let rows: Vec<_> = rows.iter().filter(|r| r.len() > 74 && r[73] == 8).collect();
        assert!(!rows.is_empty(), "no boss entrance frames");
        let root = Path::new(&p).join("assets");
        let arena = kumite_assets::Stage::load(&root.join("t4/force/stage_15.glb")).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let mut f = T4Fight::load(&root, [14, 13], [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        let (stage, kinds) = Force::load(&root, 15).unwrap();
        f.force(stage, kinds);
        f.force_boss();
        let mut g = f.force.take().unwrap();
        g.melee.cpu[1] = None;
        let l = T4Fight::force_list(&g, &f, 1);
        g.melee.actors[1].play(&l, 1020);
        f.force = Some(g);
        let mut off = vec![];
        // (the log's frame counter 0x35871C: the frames it missed (the stills) stepped too)
        let mut last = rows[0][74].as_i64().unwrap() - 1;
        let mut crossed = false;
        for r in &rows {
            for _ in last..r[74].as_i64().unwrap() {
                f.step_force(&[Pad::default()]);
            }
            last = r[74].as_i64().unwrap();
            let g = f.force.as_ref().unwrap();
            let (eye, at, fov) = f.force_view(g);
            assert!(g.entrance_fov.is_some() && fov == g.entrance_fov);
            assert_eq!(g.hud_target(), None);
            assert!(!f.force_obstructs_view(1));
            crossed |= f.force_obstructs_view(0);
            let v = |i: usize| Vec3::new(r[i].as_f64().unwrap() as f32, r[i + 1].as_f64().unwrap() as f32, r[i + 2].as_f64().unwrap() as f32);
            off.push((eye * tekken::UNITS).distance(v(50)).max((at * tekken::UNITS).distance(v(54))));
        }
        assert!(crossed, "the camera passed through the player without hiding the model");
        assert!(!off.is_empty(), "no boss entrance frames");
        let most = off.iter().copied().fold(0.0, f32::max);
        eprintln!("entrance: {} frames, maximum error {most:.3} mm", off.len());
        assert!(most < 5.0, "most {most} mm, first {:?}", &off[..off.len().min(4)]);
        for _ in 0..60 {
            if f.force.as_ref().unwrap().entrance_fov.is_none() {
                break;
            }
            f.step_force(&[Pad::default()]);
        }
        assert_eq!(f.force.as_ref().unwrap().hud_target(), Some(1));
    }

    fn camera_team(root: &Path, stage_id: usize, ids: [usize; 2], partners: [usize; 3]) -> T4Fight {
        let arena = kumite_assets::Stage::load(&root.join(format!("t4/force/stage_{stage_id}.glb"))).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let mut f = T4Fight::load(root, ids, [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        f.set_walls(arena.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        let (stage, kinds) = Force::load(root, stage_id).unwrap();
        f.force(stage, kinds);
        f.force_seat(0);
        for id in partners {
            f.force_join(id, 1, true).unwrap();
        }
        f
    }

    /// Four CPU players, thirty seconds per stage. Check the actual draw view
    /// at 4:3 through turns, pillars and the dojo's close rear wall.
    #[test]
    fn coop_camera_keeps_the_team_in_frame() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        for stage in 12..=15 {
            let mut f = camera_team(&root, stage, [14, 13], [0, 3, 6]);
            let mut previous = None;
            for frame in 0..1800 {
                f.step_force(&[Pad::default(); 4]);
                let g = f.force.as_ref().unwrap();
                let (eye, aim, fov) = f.camera();
                if let Some(last) = previous {
                    assert!(eye.distance(last) < 0.5, "stage {stage} frame {frame} camera jumped from {last} to {eye}");
                }
                previous = Some(eye);
                let forward = (aim - eye).normalize();
                let right = forward.cross(Vec3::Y).normalize();
                let up = right.cross(forward);
                let half = (fov.unwrap() * 0.5).tan();
                for &i in &g.players {
                    let player = &g.melee.actors[i];
                    if player.health > 0 {
                        let d = Vec3::from(f.force_hips(player)) / tekken::UNITS - eye;
                        let h = d.dot(forward) * half;
                        assert!(d.dot(right).abs() < h * 4.0 / 3.0 && d.dot(up).abs() < h, "stage {stage} frame {frame} player {i} out of view");
                    }
                }
            }
        }
    }

    /// `OK_T4_PACK=… cargo test --release eye_out_of_bodies`: four CPU players on stage 1 (the test video's 1:42): the
    /// eye is never inside a body: none drawn has its hips within 600 mm of the eye across and the eye under its head
    /// (hips + 800 mm).
    #[test]
    fn eye_out_of_bodies() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let mut f = camera_team(&root, 12, [0, 1], [3, 6, 9]);
        let mut inside = vec![];
        for frame in 0..60 * 60 {
            f.step_force(&[Pad::default(); 4]);
            let g = f.force.as_ref().unwrap();
            let (eye, _, _) = f.force_view(g);
            let eye = eye * tekken::UNITS;
            for a in (0..g.melee.actors.len()).filter(|&a| g.melee.actors[a].hips[0] < PARKED - 1000.0 && (a != 1 || g.boss) && g.enemies.get(a.wrapping_sub(2)).is_none_or(Option::is_some)) {
                let b = f.force_hips(&g.melee.actors[a]);
                if flat2(b[0] - eye.x, b[2] - eye.z) < 600.0 * 600.0 && eye.y < b[1] + 800.0 {
                    inside.push((frame, a));
                }
            }
            if g.over.is_some() {
                break;
            }
        }
        assert!(inside.is_empty(), "{} frames the eye in a body, first {:?}", inside.len(), inside.first());
    }

    /// `OK_T4_PACK=… cargo test --release doors_hold_until_opened`: stage 1 with the CPU playing 1P: its five doors start
    /// shut with their quads in the walls where the drawn door stands; the script opens some (rising 6 m over 60
    /// frames, then their quads off); and no body crosses a shut door's quads.
    #[test]
    fn doors_hold_until_opened() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let arena = kumite_assets::Stage::load(&root.join("t4/force/stage_12.glb")).unwrap();
        let floor = kumite_sim::Floor { triangles: arena.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let mut f = T4Fight::load(&root, [0, 1], [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        f.set_walls(arena.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        let (stage, kinds) = Force::load(&root, 12).unwrap();
        f.force(stage, kinds);
        f.force_seat(0);
        let g = f.force.as_ref().unwrap();
        assert_eq!(g.stage.objects.iter().map(|o| o.id).collect::<Vec<_>>(), [101, 102, 103, 104, 105]);
        assert!(g.doors.iter().all(|d| d.state == 3));
        // (door 101's quads stand by its place, 24 455, 19 185)
        let q = g.stage.objects[0].quads[0];
        assert!((f.walls[q].0[0][0] - 24_455.0).abs() < 3000.0 && (f.walls[q].0[0][2] - 19_185.0).abs() < 3000.0, "{:?}", f.walls[q]);
        let (mut opened, mut rise, mut heard) = (vec![], 0.0f32, 0);
        let mut was: Vec<[f32; 3]> = f.force.as_ref().unwrap().melee.actors.iter().map(|a| a.hips).collect();
        for frame in 0..60 * 300 {
            f.step_force(&[Pad::default()]);
            // (1P kept up, so the CPU gets through the rooms)
            f.force.as_mut().unwrap().melee.actors[0].health = 165;
            let g = f.force.as_ref().unwrap();
            heard += f.sounds.iter().filter(|s| s.file.ends_with("t4/force/door_0.flac")).count();
            for (k, (o, d)) in g.stage.objects.iter().zip(&g.doors).enumerate() {
                if d.state == 2 && !opened.contains(&k) {
                    opened.push(k);
                    rise = rise.max(d.shift[1]);
                    assert!(o.quads.iter().all(|&q| f.walls[q].1 == [0.0; 3]), "door {} open with its walls on", o.id);
                }
                if d.state != 3 {
                    continue;
                }
                // (each body's hips' path this frame against the shut door's quads, at the wall test's height)
                for (a, now) in g.melee.actors.iter().map(|a| a.hips).enumerate() {
                    let then = was.get(a).copied().unwrap_or(now);
                    if flat2(now[0] - then[0], now[2] - then[2]) > 1000.0 * 1000.0 {
                        continue;
                    }
                    for &q in &o.quads {
                        let (c, n) = f.walls[q];
                        let side = |p: [f32; 3]| (p[0] - c[0][0]) * n[0] + (p[2] - c[0][2]) * n[2];
                        let (lo, hi) = c.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[2])], [h[0].max(p[0]), h[1].max(p[2])]));
                        let within = now[0] >= lo[0] - 1.0 && now[0] <= hi[0] + 1.0 && now[2] >= lo[1] - 1.0 && now[2] <= hi[1] + 1.0;
                        assert!(!(within && side(then) > 0.0 && side(now) < 0.0), "frame {frame}: actor {a} through door {}'s quad {q}", o.id);
                    }
                }
            }
            was = g.melee.actors.iter().map(|a| a.hips).collect();
            if g.over.is_some() {
                break;
            }
        }
        assert!(!opened.is_empty(), "no door opened");
        // (each door heard as it starts to move: SE 0x110C)
        assert!(heard >= opened.len(), "{} doors opened, {heard} heard", opened.len());
        assert!((rise - 6000.0).abs() < 1.0, "door rose {rise}");
    }

    /// `OK_T4_PACK=… cargo test --release ending_scene`: the ending's scene on stage 4's arena (0x260970): 1P out and
    /// hidden, the boss at (40 000, -8 000) at full health, six soldiers of 100 at their points kneeling till they rise
    /// (PCSX2 job t4force3), then fighting it, never over, twice the same.
    #[test]
    fn ending_scene() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let e: Ending = kumite_sim::data::load(&root.join("t4/force/ending.json")).unwrap();
        let run = || {
            let mut f = T4Fight::load(&root, [0, 13], [1, 1], None, Arc::default()).unwrap();
            let (stage, kinds) = Force::load(&root, 15).unwrap();
            f.force(stage, kinds);
            f.force_ending(&e);
            let g = f.force.as_ref().unwrap();
            assert!(g.melee.actors[0].health <= 0 && f.hidden == [true, false]);
            let b = &g.melee.actors[1];
            assert!((b.root[0] - 40000.0).abs() < 1.0 && (b.root[1] + 8000.0).abs() < 1.0 && b.health == f.max_health);
            assert_eq!((2..2 + RECORDS).filter(|&a| g.melee.actors[a].health == 100).count(), 6);
            let mut trace = vec![];
            for k in 0..u32::from(RISE) + 52 + 320 + 1200 {
                f.step_force(&[]);
                let g = f.force.as_ref().unwrap();
                // (all six kneeling, untouched, till the first rise)
                if k + 2 < u32::from(RISE) {
                    assert!((2..8).all(|a| g.melee.actors[a].mv == KNEEL && g.melee.actors[a].health == 100), "frame {k}");
                }
                // (the camera restarted on the boss and the hidden player, still while they kneel: PCSX2 state 6, eye
                // (37 879, -863), look-at (37 366, -7 812); within 6 cm)
                // shortcut: the heights not compared: the PS2's look-at is 348 mm over the eye, 375 over the two body
                // points' middle, ours 29 under (the points' floors, 0x21E0C8, with the hidden player not traced);
                // upgrade with them
                if k == 600 {
                    let (eye, at) = g.melee.fight.camera();
                    let near = |a: f32, b: f32| (a - b).abs() < 60.0;
                    assert!(near(eye[0], 37879.0) && near(eye[2], -863.0) && near(at[0], 37366.0) && near(at[2], -7812.0), "camera {eye:?} {at:?}");
                    // (the drawn one: PCSX2 #5 through the kneel eye (41 913..41 987, 5 664, -11 240..-11 284),
                    // look-at (38 017..38 047, 5 136, -7 742..-7 772); its floor at 4 136, ours at 0)
                    let (eye, at) = (g.follow.eye, g.follow.at);
                    let near = |a: f32, b: f32| (a - b).abs() < 80.0;
                    let ok = near(eye[0], 41950.0) && near(eye[1], 1528.0) && near(eye[2], -11260.0);
                    assert!(ok && near(at[0], 38030.0) && near(at[1], 1000.0) && near(at[2], -7757.0), "drawn {eye:?} {at:?}");
                }
                trace.push(g.melee.actors.iter().map(|a| (a.health, a.mv)).collect::<Vec<_>>());
            }
            let g = f.force.as_ref().unwrap();
            assert!(g.over.is_none() && g.lead() == 1);
            trace
        };
        let (a, b) = (run(), run());
        assert!(a == b, "the runs part at frame {:?}", a.iter().zip(&b).position(|(x, y)| x != y));
        let last = a.last().unwrap();
        assert!(last[1].0 < a[0][1].0 && last[2..8].iter().any(|h| h.0 < 100), "no fight: {last:?}");
    }

    /// `OK_T4_PACK=… cargo test --release coop_four`: 1P idle and 2P..4P the CPU's on stage 1, twice the same; all four
    /// in, their bodies drawn (two more pairs), the CPU players fighting (soldiers fall), the stage over only once all
    /// four are down or the time is up.
    #[test]
    fn coop_four() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let run = || {
            let mut f = T4Fight::load(&root, [0, 1], [1, 1], None, Arc::default()).unwrap();
            let (stage, kinds) = Force::load(&root, 12).unwrap();
            f.force(stage, kinds);
            for id in [3, 6, 9] {
                f.force_join(id, 1, true).unwrap();
            }
            let (mut trace, mut close, mut struck) = (Vec::new(), 0, 0);
            for _ in 0..60 * 90 {
                let g = f.force.as_ref().unwrap();
                let was = (g.kills, g.chain, g.score, g.taken);
                f.step_force(&[Pad::default(); 4]);
                let g = f.force.as_ref().unwrap();
                // (a step felling none, linking no CHAIN and taking no item scores 10 a foe struck unguarded only, the
                // step before: the records (0x25D750) count +0x257 at the frame's start; stage 1's soldiers seldom
                // guard: levels 0-2 have no guard chance +0x356 in Force's table 0x2B4658)
                if (g.kills, g.taken) == (was.0, was.3) && g.chain <= was.1 {
                    assert_eq!(g.score - was.2, 10 * struck, "hits {:?}", g.melee.hits);
                }
                // (each scored hit pops its 10, twenty at most with the TIME BONUS ones)
                assert!(struck == 0 || g.popups.iter().any(|p| p.kind == 0 && p.left == 30), "no popup for a hit");
                let foe = |a: usize| if a == 1 { g.boss } else { g.enemies.get(a.wrapping_sub(2)).is_some_and(|e| e.as_ref().is_some_and(|e| e.placed)) };
                struck = (0..g.melee.actors.len()).filter(|&a| foe(a) && g.melee.hits.iter().any(|h| h.1 == a && !h.3)).count() as u32;
                assert!(g.popups.iter().filter(|p| p.kind < 2).count() <= 20);
                trace.push(format!("{:?}", g.melee.actors.iter().map(|a| (a.hips, a.health)).collect::<Vec<_>>()));
                // (two standing bodies out of a throw with their hips 200 mm apart: through each other; not the phantom foe)
                let up = |a: usize| (a != 1 || g.boss) && g.melee.actors[a].health > 0 && g.melee.actors[a].hips[0] < PARKED - 1000.0 && !g.melee.links.iter().any(|l| l.0 == a || l.1 == a);
                let x = |a: usize| g.melee.actors[a].hips;
                close += (0..g.melee.actors.len())
                    .flat_map(|a| (a + 1..g.melee.actors.len()).map(move |b| (a, b)))
                    .filter(|&(a, b)| up(a) && up(b) && flat2(x(a)[0] - x(b)[0], x(a)[2] - x(b)[2]) < 200.0 * 200.0 && (x(a)[1] - x(b)[1]).abs() < 400.0)
                    .count();
                if g.over.is_some() {
                    break;
                }
            }
            let g = f.force.take().unwrap();
            (trace, g.players.clone(), g.pairs.len(), (g.kills, g.score, close), g.over, g.players.iter().all(|&a| g.melee.actors[a].health <= 0), g.timer)
        };
        let (a, players, pairs, kills, over, all_down, timer) = run();
        let (b, ..) = run();
        assert!(a == b, "the runs part at frame {:?}", a.iter().zip(&b).position(|(x, y)| x != y));
        assert_eq!(players, vec![0, 2 + RECORDS, 3 + RECORDS, 4 + RECORDS]);
        assert_eq!(pairs, RECORDS / 2 + 2);
        let (kills, score, close) = kills;
        assert_eq!(close, 0, "bodies through each other");
        assert!(kills > 0, "the CPU players felled no soldier");
        // (each fallen gives its event's whole score, 50 at least on stage 1, falling only by its +0x10; 10 a hit)
        assert!(score >= 50 * kills + 10, "score {score} for {kills} fallen");
        if over == Some(false) {
            assert!(all_down || timer == 0, "over with a player standing and time left");
        }
    }
}
