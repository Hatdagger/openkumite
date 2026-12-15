//! Tekken 4's wall reactions on its arenas (OpenKumite's Tekken Tag with the Tekken 4 pack: the Tekken 4 work's
//! FORMATS.md 10, read in the PAL disc's move lists and seen in PCSX2). Every hit reaction's cancel list tests the
//! wall in its first frames (a standing reaction on frames 1-2, an airborne one 1-4 and, later, 5-25) and plays one of
//! the move lists' system moves on the common bank's motions: a wall hit (40 frames, standing again after it), a splat
//! (120: held up at the wall to frame 60, then down) or a slide down the wall (60). The pack's `t4/walls.glb` has the
//! motions, turned onto each fighter's skeleton as clips `t4wall_M`.

use crate::detmath::DetMath;
use crate::{Fighter, Walls};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// How near a wall a struck fighter's root touches it in a window (game units): PCSX2's jab from 1 m with the victim
/// 0.70 m off the wall became a wall hit (its pushback carried it into the wall within the window; the walk grid stops
/// Tekken Tag's 0.4-0.65 m off).
/// shortcut: a distance, not 0x1B7770's test (four points of the fighter against the wall's quad, its pushback moving
/// it); upgrade: transcribe that test.
const CONTACT: f32 = 700.0;

/// Tekken 4's lying aliases a splat or slide ends in (Tekken Tag's own: face up, face down).
const FACE_UP: usize = 214;
const FACE_DOWN: usize = 226;

/// The wall's side to the fighter: behind, in front, left, right. Its standing wall hit (Tekken 4's contact bits 2, 8,
/// 4, 1 by 0x1B8534's 100-degree sectors of the wall's angle to the facing; PCSX2: a wall behind is bit 2, move 1056 =
/// motion 672), its splat and slide, and where their clips have the wall (x, z; the clips face +z, their root starts
/// off towards the wall: the splat behind holds the back to the wall, 663, and ends face up).
/// shortcut: which of bits 1 and 4 is left, and the splats' sides (PCSX2 showed a standing wall hit only), are taken from
/// the motions' own paths; upgrade: a PCSX2 splat with the victim's turn read.
struct Side {
    hit: u16,
    splat: u16,
    slide: u16,
    wall: Vec2,
}

const SIDES: [Side; 4] = [
    Side { hit: 672, splat: 663, slide: 657, wall: Vec2::new(0.0, -1.0) },
    Side { hit: 675, splat: 662, slide: 653, wall: Vec2::new(0.0, 1.0) },
    Side { hit: 667, splat: 665, slide: 661, wall: Vec2::new(1.0, 0.0) },
    Side { hit: 678, splat: 664, slide: 659, wall: Vec2::new(-1.0, 0.0) },
];

/// A wall reaction playing.
#[derive(Clone, Copy, Debug)]
pub struct WallHit {
    /// The common bank's motion (the fighter's clip `t4wall_M`) and its frame (from 0).
    pub motion: u16,
    pub frame: u32,
    /// Where the root path is laid from (game units) and its turn onto the floor.
    anchor: Vec3,
    turn: f32,
    /// What follows its last frame: standing (None) or lying (the alias).
    then: Option<usize>,
    /// The wall it is against: a point of it and its outward normal (m, x and z).
    wall: (Vec2, Vec2),
}

/// A fighter's wall state: the frames since a hit landed on it (the reaction's frame), and the wall reaction it plays.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub since: Option<u32>,
    pub hit: Option<WallHit>,
    /// The last hit's damage (what a breakable wall takes, [`crate::breaks`]).
    pub damage: i32,
}

impl WallHit {
    /// Its clip's name.
    pub fn anim(&self) -> &'static str {
        name(self.motion)
    }
    fn frames(&self) -> u32 {
        match self.motion {
            662..=665 => 120,
            653 | 657 | 659 | 661 => 60,
            _ => 40,
        }
    }
}

/// The clip of a motion (the names [`SIDES`] use; another: the first one's).
fn name(motion: u16) -> &'static str {
    match motion {
        653 => "t4wall_653",
        657 => "t4wall_657",
        659 => "t4wall_659",
        661 => "t4wall_661",
        662 => "t4wall_662",
        663 => "t4wall_663",
        664 => "t4wall_664",
        665 => "t4wall_665",
        667 => "t4wall_667",
        672 => "t4wall_672",
        675 => "t4wall_675",
        _ => "t4wall_678",
    }
}

/// What a reaction touching a wall plays at its frame `since` (1: the hit's): Tekken 4's cancel windows (bytes +0x10,
/// +0x11 of its entries): a standing, pushed one's wall hit on frames 1-2, an airborne one's splat on 1-4, its slide on
/// 5-25.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Hit,
    Splat,
    Slide,
}

fn kind(airborne: bool, pushed: bool, since: u32) -> Option<Kind> {
    match (airborne, since) {
        (false, 1..=2) if pushed => Some(Kind::Hit),
        (true, 1..=4) => Some(Kind::Splat),
        (true, 5..=25) => Some(Kind::Slide),
        _ => None,
    }
}

/// The nearest wall within [`CONTACT`] of `p` (game units) that `p` stands before, but those `gone`: the way to it
/// (unit, x and z), the wall (a point, its outward normal; m) and its segment.
fn touching(walls: &Walls, p: Vec3, gone: &dyn Fn(usize) -> bool) -> Option<(Vec2, (Vec2, Vec2), usize)> {
    let p = Vec2::new(p.x, p.z) / 1000.0;
    let mut best: Option<(f32, Vec2, (Vec2, Vec2), usize)> = None;
    for (k, s) in walls.segments.iter().enumerate().filter(|(k, _)| !gone(*k)) {
        let (a, b, n) = (Vec2::new(s[0], s[1]), Vec2::new(s[2], s[3]), Vec2::new(s[4], s[5]));
        let ab = b - a;
        if ab == Vec2::ZERO {
            continue;
        }
        let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        let to = a + ab * t - p;
        let d = to.length();
        // (on its free side, within reach)
        if (p - a).dot(n) < 0.0 || d * 1000.0 > CONTACT || d == 0.0 || best.is_some_and(|b| b.0 <= d) {
            continue;
        }
        best = Some((d, to / d, (a, n), k));
    }
    best.map(|b| (b.1, b.2, b.3))
}

/// Tekken 4's head-on share of a wall hit's damage to a breakable object (+0x208, 0x1B85FC) for a fighter facing `yaw`
/// knocked back (its heading the way back) with the wall `w` away: 1.3 less the heading's angle off the way into the
/// wall (65536 a turn) / 9104, 1 at most; 0 from 0x2390 on.
fn head_on(yaw: f32, w: Vec2) -> f32 {
    let off = ((w.x.datan2(w.y) - yaw).rem_euclid(TAU) - PI).abs() * 65536.0 / TAU;
    if off < 9104.0 {
        (1.3 - off / 9104.0).min(1.0)
    } else {
        0.0
    }
}

/// The wall's side to a fighter facing `yaw` (0 = +z) with the wall `w` away: behind, in front, then its sides.
fn side(yaw: f32, w: Vec2) -> &'static Side {
    let (s, c) = (yaw.dsin(), yaw.dcos());
    let (ahead, right) = (w.dot(Vec2::new(s, c)), w.dot(Vec2::new(-c, s)));
    // (cos 50 degrees: the sectors' half width)
    let k = if ahead <= -0.6428 {
        0
    } else if ahead >= 0.6428 {
        1
    } else if right > 0.0 {
        3
    } else {
        2
    };
    &SIDES[k]
}

impl Fighter {
    /// A Tekken 4 arena's wall, after the hit pass (`struck`: a hit, not a block, landed on it this frame): a reaction
    /// in its window that touches a wall plays the wall's reaction, laid from where it stands (`at`: the fight's frame,
    /// for the log). `clip_root`: a clip's
    /// root at a frame (game units, the clip's axes). `damage`: the hit's, `gone`: the segments of broken objects. The
    /// segment a reaction started against, its frame and the hit's damage times the head-on share.
    pub(crate) fn t4_wall(&mut self, walls: &Walls, struck: bool, damage: i32, gone: &dyn Fn(usize) -> bool, at: u64, clip_root: &dyn Fn(&str, u32) -> Option<Vec3>) -> Option<(usize, u32, f32)> {
        if struck {
            self.t4wall.damage = damage;
            // (struck in a wall reaction: the hit's reaction takes over from where it stands)
            if self.t4wall.hit.take().is_some() {
                self.position += Vec3::new(self.offset.x, 0.0, self.offset.z);
                self.offset = Vec3::ZERO;
            }
            self.t4wall.since = Some(0);
        }
        // A standing wall clip ends in neutral and cancels the queued
        // reaction. On a lethal hit let the fighter's own collapse or
        // launch run to the floor, including a KO during a wall hit.
        if self.health <= 0 {
            self.t4wall.since = None;
            return None;
        }
        let since = self.t4wall.since.map(|s| s + 1)?;
        self.t4wall.since = (since <= 25 && !self.locked && self.t4wall.hit.is_none()).then_some(since);
        let kind = kind(self.air.is_some(), self.pushback.is_some(), since).filter(|_| self.t4wall.since.is_some())?;
        let root = self.root();
        let (w, wall, segment) = touching(walls, root, gone)?;
        let head_on = head_on(self.yaw, w);
        let side = side(self.yaw, w);
        // (an airborne one laid so its clip's wall is the wall: Tekken 4 turns the motion's way to the wall, 0x8074)
        let along = w.x.datan2(w.y) - side.wall.x.datan2(side.wall.y);
        let (motion, turn, then) = match kind {
            Kind::Hit => (side.hit, self.yaw, None),
            Kind::Splat => (side.splat, along, Some(if side.splat == 662 { FACE_DOWN } else { FACE_UP })),
            Kind::Slide => (side.slide, along, Some(if side.slide == 653 { FACE_DOWN } else { FACE_UP })),
        };
        log::info!("wall {kind:?}: {} at {:.0} {:.0} (reaction frame {since}, fight frame {at})", name(motion), root.x, root.z);
        // Packs without the optional wall motions still have a
        // playable native reaction. Never replace it with a missing clip.
        let start = clip_root(name(motion), 0)?;
        let hit = WallHit { motion, frame: 0, anchor: root - turned(start, turn), turn, then, wall };
        self.t4wall = State { since: None, hit: Some(hit), damage: self.t4wall.damage };
        (self.yaw, self.root_yaw) = (turn, turn);
        (self.air, self.pushback, self.queued) = (None, None, None);
        self.place_on_wall(clip_root);
        Some((segment, since, self.t4wall.damage as f32 * head_on))
    }

    /// One frame of a wall reaction (its moves held meanwhile); false when none plays.
    pub(crate) fn t4_wall_step(&mut self, clip_root: &dyn Fn(&str, u32) -> Option<Vec3>) -> bool {
        let Some(h) = self.t4wall.hit.as_mut() else { return false };
        h.frame += 1;
        if h.frame < h.frames() {
            self.place_on_wall(clip_root);
            return true;
        }
        let then = h.then;
        self.t4wall.hit = None;
        self.position += Vec3::new(self.offset.x, 0.0, self.offset.z);
        self.offset = Vec3::ZERO;
        self.play_alias(then.unwrap_or(self.moveset.fixed.neutral));
        true
    }

    /// The root on its wall reaction's path at its frame.
    fn place_on_wall(&mut self, clip_root: &dyn Fn(&str, u32) -> Option<Vec3>) {
        let Some(h) = self.t4wall.hit else { return };
        let r = clip_root(h.anim(), h.frame).unwrap_or_default();
        self.position = Vec3::new(h.anchor.x, 0.0, h.anchor.z);
        self.offset = turned(r, h.turn);
        self.anim_root_y = r.y;
    }
}

impl Fighter {
    /// After the frame's moves: its body off the walls, as Tekken 4 keeps its fighters' points out of its wall quads
    /// (0x1B7770): each wall a node (`bones`: every node of the pose as drawn after the frame, game units) is behind, or nearer than its flesh
    /// ([`FLESH`]) while its root stands before it, pushes the fighter out along its normal; a splat's body held against its wall (its frames up to 60)
    /// is drawn to it, [`DRAW`] a frame. A node is against a wall within its ends.
    /// `people`: the arena's people where they stand (game units), kept out of as a body [`PERSON`] round.
    pub fn t4_keep_out(&mut self, walls: &Walls, bones: &[Vec3], people: &[Vec3]) {
        let root = Vec2::new(self.root().x, self.root().z);
        let held = self.t4wall.hit.filter(|h| matches!(h.motion, 662..=665) && h.frame < 60).map(|h| h.wall);
        // Broad phase shared by live and replay poses. The box moves
        // with each correction, including the second face of a corner.
        let (low, high) = bones.iter().fold((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)), |(lo, hi), p| {
            let at = Vec2::new(p.x, p.z);
            (lo.min(at), hi.max(at))
        });
        let mut moved = Vec2::ZERO;
        // (again while a push off one wall moved a node into another: a corner; a splat drawn to its wall once)
        for pass in 0..4 {
            let was = moved;
            for s in &walls.segments {
                let (a, b, n) = (Vec2::new(s[0], s[1]) * 1000.0, Vec2::new(s[2], s[3]) * 1000.0, Vec2::new(s[4], s[5]));
                let ab = b - a;
                if ab == Vec2::ZERO {
                    continue;
                }
                // (a wall faces the fighter: its root on the free side; a wall's back face, the other side's, does not)
                if (root + moved - a).dot(n) < 0.0 {
                    continue;
                }
                let drawn = pass == 0 && held.is_some_and(|(p, m)| (p * 1000.0 - a).length() < 1.0 && m == n);
                let nearest = Vec2::new(if n.x < 0.0 { high.x } else { low.x }, if n.y < 0.0 { high.y } else { low.y });
                if !drawn && (nearest + moved - a).dot(n) >= FLESH {
                    continue;
                }
                let len2 = ab.length_squared().max(1.0);
                let into = bones.iter().map(|p| Vec2::new(p.x, p.z) + moved - a).filter(|q| (0.0..=len2).contains(&q.dot(ab))).map(|q| FLESH - q.dot(n)).reduce(f32::max);
                let Some(into) = into else { continue };
                moved += n * if drawn { into.max(-DRAW) } else { into.max(0.0) };
            }
            // (a person: each node within its round pushes the fighter away from it, along the way to that node; one
            // behind a wall, the crowds lining Tekken 4's walls, is kept off by that wall)
            for q in people {
                let at = Vec2::new(q.x, q.z) - moved;
                if bones.is_empty() || at.distance_squared(at.clamp(low, high)) >= (PERSON + FLESH) * (PERSON + FLESH) {
                    continue;
                }
                let near = bones
                    .iter()
                    .filter(|p| (p.y - q.y).abs() < 1900.0)
                    .map(|p| Vec2::new(p.x, p.z) + moved - Vec2::new(q.x, q.z))
                    .filter(|d| d.length_squared() < (PERSON + FLESH) * (PERSON + FLESH))
                    .map(|d| (PERSON + FLESH - d.length(), d.normalize_or(Vec2::new(root.x - q.x, root.y - q.z).normalize_or(Vec2::X))))
                    .filter(|d| d.0 > 0.0)
                    .reduce(|a, b| if b.0 > a.0 { b } else { a });
                if let Some((d, way)) = near {
                    if !walled_off(walls, root, Vec2::new(q.x, q.z)) {
                        moved += way * d;
                    }
                }
            }
            if moved == was {
                break;
            }
        }
        if moved == Vec2::ZERO {
            return;
        }
        self.shift_on_stage(Vec3::new(moved.x, 0.0, moved.y));
    }

    /// A wall clip places the root from its anchor on every frame. Keep
    /// grid stops and body pushes when the next frame samples that clip.
    pub fn shift_on_stage(&mut self, m: Vec3) {
        self.position += m;
        if let Some(h) = self.t4wall.hit.as_mut() {
            h.anchor += m;
        }
    }
}

/// A wall stands between `a` and `b` (x, z, game units): the line between them crosses one of its segments.
fn walled_off(walls: &Walls, a: Vec2, b: Vec2) -> bool {
    let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
    walls.segments.iter().any(|s| {
        let (c, d) = (Vec2::new(s[0], s[1]) * 1000.0, Vec2::new(s[2], s[3]) * 1000.0);
        let (ab, cd) = (b - a, d - c);
        let den = cross(ab, cd);
        if den == 0.0 {
            return false;
        }
        let (t, u) = (cross(c - a, cd) / den, cross(c - a, ab) / den);
        (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
    })
}

/// A node's flesh: how far off a wall the nodes are kept (game units; the skin over the fingers' and toes' ends).
const FLESH: f32 = 40.0;
/// A person of the arena's crowd: the round its body takes (game units).
const PERSON: f32 = 500.0;
/// How fast a splat's body is drawn to its wall (game units a frame).
const DRAW: f32 = 60.0;

/// A clip's root (x, z) turned onto the floor by `turn` (as the fighter facing `turn` is drawn).
fn turned(r: Vec3, turn: f32) -> Vec3 {
    let (s, c) = (turn.dsin(), turn.dcos());
    Vec3::new(r.x * c + r.z * s, 0.0, -r.x * s + r.z * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall 0.3 m behind a fighter facing +z (the wall along x at z = -0.3, its free side +z).
    #[test]
    fn a_wall_behind_is_touched_and_its_side_is_behind() {
        let walls = Walls { origin: [0.0; 2], cell: 1.0, size: [0, 0], rows: vec![], segments: vec![[-5.0, -0.3, 5.0, -0.3, 0.0, 1.0]] };
        let (w, _, _) = touching(&walls, Vec3::ZERO, &|_| false).expect("touching");
        assert!((w - Vec2::new(0.0, -1.0)).length() < 1e-6);
        assert_eq!(side(0.0, w).hit, 672);
        // in front, then the sides
        assert_eq!(side(std::f32::consts::PI, w).hit, 675);
        assert!(touching(&walls, Vec3::new(0.0, 0.0, 500.0), &|_| false).is_none(), "0.8 m off: not touching");
        assert!(touching(&walls, Vec3::new(0.0, 0.0, 350.0), &|_| false).is_some(), "0.65 m off: touching");
        assert!(touching(&walls, Vec3::new(0.0, 0.0, -400.0), &|_| false).is_none(), "behind the wall: not its free side");
    }

    /// A person behind a wall pushes no one before it (the crowd behind Tekken 4's walls); one before it still does.
    #[test]
    fn a_person_behind_a_wall_does_not_push() {
        let walls = Walls { origin: [0.0; 2], cell: 1.0, size: [0, 0], rows: vec![], segments: vec![[-5.0, -0.3, 5.0, -0.3, 0.0, 1.0]] };
        assert!(walled_off(&walls, Vec2::new(0.0, 200.0), Vec2::new(0.0, -500.0)));
        assert!(!walled_off(&walls, Vec2::new(0.0, 200.0), Vec2::new(300.0, 100.0)));
    }

    /// The windows PCSX2 and the move lists show: Steve's jab into a wall behind (reaction 722) became the wall hit
    /// (1056) one frame later; an airborne knockback's entries splat on frames 1-4, slide on 5-25.
    #[test]
    fn a_reaction_meets_the_wall_in_tekken_4s_windows() {
        assert_eq!((kind(false, true, 1), kind(false, true, 2), kind(false, true, 3)), (Some(Kind::Hit), Some(Kind::Hit), None));
        assert_eq!(kind(false, false, 1), None, "not pushed (a throw, a reaction in place)");
        assert_eq!((kind(true, false, 4), kind(true, false, 5), kind(true, false, 25), kind(true, false, 26)), (Some(Kind::Splat), Some(Kind::Slide), Some(Kind::Slide), None));
    }

    /// Knocked straight back into a wall: all of the damage; 30 degrees off: 1.3 - 5461 / 9104; 50 degrees off and
    /// more: none (PCSX2 t4break: +0x208 0.4 to 1.0).
    #[test]
    fn head_on_share() {
        let back = Vec2::new(0.0, -1.0);
        assert_eq!(head_on(0.0, back), 1.0);
        let off = |deg: f32| head_on(0.0, Vec2::new(-deg.to_radians().sin(), -deg.to_radians().cos()));
        assert!((off(30.0) - (1.3 - 5461.33 / 9104.0)).abs() < 1e-3, "{}", off(30.0));
        assert_eq!(off(-60.0), 0.0);
        assert_eq!(head_on(0.0, Vec2::new(0.0, 1.0)), 0.0);
    }
}
