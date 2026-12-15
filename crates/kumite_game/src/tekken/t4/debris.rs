//! A Tekken 4 arena's flying debris (the glass panes, frame bars and concrete chunks of its breakable objects) as the PS2
//! throws it: a script's effect 100 and over (0x20D9E0) gives 0x23FA80 the stage's debris kind `value - 100` (the
//! pack's `t4_breaks.kinds`, table 0x323B40) and the record's place and turn; it plays the kind's sound (0x2276E0) and
//! 0x23F3C0 copies each node of the kind's debris model (POS +0x60, 0x209B98) into a task 0x239EA0 moves a frame at a
//! time: thrown out, spun, fallen, bounced off the floor under the record, sized and faded, gone after its frames.
//! Arena space (mm, y up) inside; the pack's places are the fight's (placed: `t4_breaks.place`). Drawing only, with
//! its own rand(): nothing feeds the rules.

use glam::{Mat3, Mat4, Vec3};
use serde::Deserialize;
use std::f32::consts::PI;

/// A debris kind (a row of 0x323B40, ok_tekken4_converter `breaks::kind`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Kind {
    pub model: f32,
    pub sphere: bool,
    pub scale: [f32; 3],
    pub alpha: [f32; 2],
    pub size: [f32; 2],
    pub bounces: u16,
    pub copies: f32,
    pub life: [u16; 2],
    pub off: [f32; 3],
    pub gravity: f32,
    pub speed: f32,
    pub speed_rand: f32,
    pub dir: [f32; 2],
    pub spread: f32,
    pub spin: f32,
    pub rest: f32,
    pub sound: Option<u16>,
}

/// A debris model's node: its id, its place less the model's origin (arena mm), its turn's rows and place.
type Node = (u32, [f32; 3], [f32; 9], [f32; 3]);

/// A piece in flight (the task's +0x20 record): its node and the kind's numbers it keeps.
#[derive(Clone, Debug)]
struct Piece {
    node: u32,
    at: Vec3,
    vel: Vec3,
    ang: Vec3,
    spin: [f32; 2],
    size: f32,
    grow: f32,
    alpha: f32,
    fade: f32,
    gravity: f32,
    bounces: u16,
    floor: f32,
    rest: f32,
    frame: u32,
    life: u32,
}

/// The arena's debris: its kinds, models and placing, the pieces flying and the sounds this frame started.
#[derive(Clone, Debug, Default)]
pub struct Debris {
    kinds: Vec<Option<Kind>>,
    models: Vec<(u32, Vec<Node>)>,
    /// Arena space to the fight's: the turn about y, the base (mm).
    place: (Mat3, Vec3),
    pieces: Vec<Piece>,
    seed: u32,
    /// The SE ids the kinds thrown this frame play (0x2276E0).
    pub sounds: Vec<u16>,
}

/// The turn (sin, cos) the PS2's VU code builds a matrix from: about z, then y, then x (0x23A0A4..), a row vector's
/// `v S Rz Ry Rx`, glam's `Rx Ry Rz S v`.
fn turn(a: Vec3) -> Mat3 {
    Mat3::from_rotation_x(a.x) * Mat3::from_rotation_y(a.y) * Mat3::from_rotation_z(a.z)
}

/// (cos a sin b, sin a, cos a cos b): out along z, `a` up, `b` round.
fn out(a: f32, b: f32) -> Vec3 {
    Vec3::new(a.cos() * b.sin(), a.sin(), a.cos() * b.cos())
}

impl Debris {
    /// The pack's `t4_breaks` (`kinds`, `debris`, `place`: none, no debris).
    pub fn from_pack(v: &serde_json::Value) -> Self {
        let kinds = (v["kinds"].as_array().into_iter().flatten()).map(|k| serde_json::from_value(k.clone()).ok()).collect();
        let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
        let a3 = |v: &serde_json::Value| std::array::from_fn(|k| f(&v[k]));
        let models = (v["debris"].as_array().into_iter().flatten())
            .map(|m| {
                let nodes = (m["nodes"].as_array().into_iter().flatten()).map(|n| (n[0].as_u64().unwrap_or(0) as u32, a3(&n[1]), std::array::from_fn(|k| f(&n[2][k])), a3(&n[3]))).collect();
                (m["id"].as_u64().unwrap_or(0) as u32, nodes)
            })
            .collect();
        let p = &v["place"];
        let (c, s) = (f(&p[3]), f(&p[4]));
        let place = (Mat3::from_cols(Vec3::new(c, 0.0, -s), Vec3::Y, Vec3::new(s, 0.0, c)), Vec3::new(f(&p[0]), f(&p[1]), f(&p[2])));
        Debris { kinds, models, place, seed: 0x1234_5678, ..Default::default() }
    }

    /// 0x1D48A8: rand() / 2^31, 0..1.
    fn rand(&mut self) -> f32 {
        self.rand_int() as f32 / 2_147_483_648.0
    }

    /// rand() (0x2A3178): 0..0x7FFFFFFF.
    fn rand_int(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        self.seed & 0x7FFF_FFFF
    }

    /// A fight's place (mm) in arena space.
    fn unplace(&self, p: Vec3) -> Vec3 {
        self.place.0.transpose() * p + self.place.1
    }

    /// Kind `kind` thrown out from a record at `at` (the fight's mm) along `z` (its z axis), the floor under it at
    /// `floor` (the fight's y, mm): 0x23FA80 / 0x23F3C0, each node of the kind's model `copies` times.
    pub fn spawn(&mut self, kind: usize, at: Vec3, z: Vec3, floor: f32) {
        let Some(k) = self.kinds.get(kind).cloned().flatten() else { return };
        let Some(nodes) = self.models.iter().find(|m| m.0 as f32 == k.model).map(|m| m.1.clone()) else { return };
        self.sounds.extend(k.sound);
        let (at, z) = (self.unplace(at), self.place.0.transpose() * z);
        // (the record's turn: its z's yaw, 0x298AE8 atan2)
        let yaw = z.x.atan2(z.z);
        let floor = floor + self.place.1.y;
        for (node, off, _, _) in nodes {
            for _ in 0..k.copies.max(0.0) as usize {
                let ang = Vec3::new(0.0, yaw, 0.0);
                let start = Mat3::from_rotation_y(yaw) * Vec3::from(off) + at;
                // (thrown out: each axis by (rand - 0.5) x 10, or round a sphere of that radius)
                let r = |d: &mut Self| d.rand() - 0.5;
                let thrown = if k.sphere {
                    let (a, b, rad) = (r(self) * PI, r(self) * PI, r(self) * 10.0);
                    out(a, b) * rad
                } else {
                    Vec3::new(r(self) * 10.0, r(self) * 10.0, r(self) * 10.0)
                };
                let m = turn(ang) * Mat3::from_diagonal(Vec3::from(k.scale));
                let at = m * (Vec3::from(k.off) * thrown) + start;
                // (its velocity: out along z spread, turned by the kind's way out about x then y, then the piece's)
                let (a, b) = (r(self) * k.spread, r(self) * k.spread);
                let speed = k.speed + r(self) * k.speed_rand;
                let vel = m * Mat3::from_rotation_y(k.dir[1]) * Mat3::from_rotation_x(k.dir[0]) * (out(a, b) * speed);
                let life = u32::from(k.life[0]) + self.rand_int() % (u32::from(k.life[1]) + 1);
                let n = life.max(1) as f32;
                let spin = [r(self) * k.spin, r(self) * k.spin];
                let p = Piece {
                    node,
                    at,
                    vel,
                    ang,
                    spin,
                    size: k.size[0],
                    grow: (k.size[1] - k.size[0]) / n,
                    alpha: k.alpha[0],
                    fade: (k.alpha[1] - k.alpha[0]) / n,
                    gravity: k.gravity,
                    bounces: k.bounces,
                    floor,
                    rest: k.rest,
                    frame: 0,
                    life,
                };
                self.pieces.push(p);
            }
        }
    }

    /// The pieces' frame (0x239EA0): turned by their spin (the angles kept within a half turn), moved, bounced off the
    /// floor while their bounce frames last, fallen, sized and faded; gone once their frames are up.
    pub fn step(&mut self) {
        self.pieces.retain(|p| p.frame < p.life);
        for p in &mut self.pieces {
            p.ang.x += p.spin[0];
            p.ang.y += p.spin[1];
            p.ang = p.ang.map(|a| {
                if a > PI {
                    a - 2.0 * PI
                } else if a < -PI {
                    a + 2.0 * PI
                } else {
                    a
                }
            });
            p.at += p.vel;
            if p.bounces > 0 && p.at.y < p.floor {
                p.bounces -= 1;
                p.vel.y *= p.rest;
            }
            p.vel.y -= p.gravity;
            p.size += p.grow;
            p.alpha = (p.alpha + p.fade).clamp(0.0, 2.0);
            p.frame += 1;
        }
    }

    /// The sounds started since the last call.
    pub fn take_sounds(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.sounds)
    }

    /// The pieces of node `id` that may fly at once: the most copies a kind throws of a model holding it, twice (two
    /// objects broken together).
    /// shortcut: more at once go undrawn; upgrade: count the scripts' records of each kind
    pub fn copies(&self, id: u32) -> usize {
        let models: Vec<f32> = self.models.iter().filter(|m| m.1.iter().any(|n| n.0 == id)).map(|m| m.0 as f32).collect();
        2 * self.kinds.iter().flatten().filter(|k| models.contains(&k.model)).map(|k| k.copies.max(0.0) as usize).max().unwrap_or(0)
    }

    /// Node `id`'s point `p` (the fight's place, mm, as the arena draws it whole) in its own space (0x23F3C0 draws the
    /// node's geometry by the piece's matrix alone).
    pub fn local(&self, id: u32, p: Vec3) -> Option<Vec3> {
        let (_, _, r, t) = self.models.iter().flat_map(|m| &m.1).find(|n| n.0 == id)?;
        let r = Mat3::from_cols_array(r);
        Some(r.inverse() * (self.unplace(p) - Vec3::from(*t)))
    }

    /// The pieces flying: each one's node, its matrix (its own space to the fight's place, mm) and its alpha (+0x74).
    pub fn pieces(&self) -> impl Iterator<Item = (u32, Mat4, f32)> + '_ {
        self.pieces.iter().map(|p| {
            let m = Mat4::from_mat3(self.place.0) * Mat4::from_translation(p.at - self.place.1) * Mat4::from_mat3(turn(p.ang) * p.size);
            (p.node, m, p.alpha)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind like Shinjuku's booth glass (stage 4, kind 4): each node of its model thrown up and out, falling, bounced
    /// off the floor, gone after its frames; its sound once.
    #[test]
    fn glass_flies_falls_and_goes() {
        let kind = serde_json::json!({"model": 4.0, "sphere": true, "scale": [1.0, 1.0, 1.0], "alpha": [1.0, 1.0], "size": [1.0, 1.0],
            "bounces": 7, "copies": 1.0, "life": [120, 30], "off": [0.0, 0.0, 0.0], "gravity": 2.8, "speed": 16.0, "speed_rand": 9.6,
            "dir": [-PI / 2.0, 0.0], "spread": PI, "spin": 0.07, "rest": -0.5, "sound": 179});
        let pack = serde_json::json!({"kinds": [null, null, null, null, kind], "place": [0.0, 0.0, 0.0, 1.0, 0.0],
            "debris": [{"id": 4, "nodes": [[401, [0.0, 500.0, 0.0], [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], [0.0, 1500.0, 0.0]],
                                            [402, [300.0, 900.0, 0.0], [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], [300.0, 1900.0, 0.0]]]}]});
        let mut d = Debris::from_pack(&pack);
        d.spawn(4, Vec3::new(1000.0, 0.0, 0.0), Vec3::Z, 0.0);
        assert_eq!(d.take_sounds(), [179]);
        assert_eq!(d.pieces().count(), 2);
        let start: Vec<Vec3> = d.pieces().map(|p| p.1.transform_point3(Vec3::ZERO)).collect();
        assert!((start[0] - Vec3::new(1000.0, 500.0, 0.0)).length() < 1.0, "{start:?}");
        d.step();
        let up = d.pieces.iter().all(|p| p.vel.y > 0.0);
        let mut bounced = false;
        for _ in 0..119 {
            let was: Vec<f32> = d.pieces.iter().map(|p| p.vel.y).collect();
            d.step();
            // (under the floor its fall turned up, while its 7 frames of bounce last: then it falls through, as on the PS2)
            bounced |= d.pieces.iter().zip(&was).any(|(p, &v)| v < 0.0 && p.vel.y > 0.0 && p.at.y < 0.0);
        }
        assert!(up, "thrown up");
        assert!(bounced, "bounced off the floor");
        assert!(d.pieces.iter().all(|p| p.bounces == 0), "its bounce frames spent");
        for _ in 0..40 {
            d.step();
        }
        assert_eq!(d.pieces().count(), 0, "gone");
        assert_eq!(d.local(402, Vec3::new(310.0, 1900.0, 0.0)), Some(Vec3::new(10.0, 0.0, 0.0)));
    }
}
