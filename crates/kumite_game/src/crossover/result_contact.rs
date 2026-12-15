//! Presentation contacts for a paired victory: keep the authored timing and
//! planted feet while fitting the winner's seat and legs to the foreign mesh.
use glam::{Mat4, Quat, Vec2, Vec3};
use kumite_assets::{Character, SkinVertex};

const CELL: f32 = 0.025;
const SIZE: usize = 128;
const CLEAR: f32 = 0.008;

struct Surface {
    origin: Vec2,
    heights: Vec<f32>,
    approach: Vec<f32>,
}
impl Surface {
    fn new(vertices: &[Vec3], triangles: &[[usize; 3]], centre: Vec3) -> Self {
        let origin = Vec2::new(centre.x, centre.z) - Vec2::splat(CELL * SIZE as f32 / 2.0);
        let mut out = Self { origin, heights: vec![f32::NEG_INFINITY; SIZE * SIZE], approach: vec![] };
        for &[a, b, c] in triangles {
            let [a, b, c] = [vertices[a], vertices[b], vertices[c]];
            let xz = |p: Vec3| (Vec2::new(p.x, p.z) - origin) / CELL;
            let [p, q, r] = [xz(a), xz(b), xz(c)];
            let det = (q - p).perp_dot(r - p);
            if det.abs() < 1e-6 {
                continue;
            }
            let min = p.min(q).min(r).floor().max(Vec2::ZERO);
            let max = p.max(q).max(r).ceil().min(Vec2::splat((SIZE - 1) as f32));
            for y in min.y as usize..=max.y.max(0.0) as usize {
                for x in min.x as usize..=max.x.max(0.0) as usize {
                    let at = Vec2::new(x as f32, y as f32) - p;
                    let u = at.perp_dot(r - p) / det;
                    let v = (q - p).perp_dot(at) / det;
                    if u >= -0.001 && v >= -0.001 && u + v <= 1.001 {
                        let h = a.y + u * (b.y - a.y) + v * (c.y - a.y);
                        let slot = &mut out.heights[y * SIZE + x];
                        *slot = slot.max(h);
                    }
                }
            }
        }
        // A two-pass distance envelope anticipates a walking foot's contact
        // without a hard search-radius edge or an expensive per-vertex scan.
        out.approach = out.heights.iter().map(|&h| h.max(-1000.0)).collect();
        for reverse in [false, true] {
            for n in 0..SIZE * SIZE {
                let i = if reverse { SIZE * SIZE - 1 - n } else { n };
                let (x, y) = ((i % SIZE) as i32, (i / SIZE) as i32);
                let sign = if reverse { 1 } else { -1 };
                for (dx, dy) in [(sign, 0), (0, sign), (sign, sign), (-sign, sign)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if (0..SIZE as i32).contains(&nx) && (0..SIZE as i32).contains(&ny) {
                        let cost = if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
                        out.approach[i] = out.approach[i].max(out.approach[ny as usize * SIZE + nx as usize] - 0.65 * CELL * cost);
                    }
                }
            }
        }
        out
    }
    fn at(&self, p: Vec3) -> f32 {
        let xy = ((Vec2::new(p.x, p.z) - self.origin) / CELL).floor();
        let mut h = f32::NEG_INFINITY;
        // Include the cell's corners so a triangle edge cannot disappear
        // between samples. The extra clearance is at most one grid cell.
        for y in [xy.y as i32, xy.y as i32 + 1] {
            for x in [xy.x as i32, xy.x as i32 + 1] {
                if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
                    h = h.max(self.heights[y as usize * SIZE + x as usize]);
                }
            }
        }
        h
    }

    fn foot_clearance(&self, p: Vec3) -> f32 {
        let xy = (Vec2::new(p.x, p.z) - self.origin) / CELL;
        let base = xy.floor();
        let fraction = xy - base;
        let mut h = 0.0;
        for (dy, wy) in [(0, 1.0 - fraction.y), (1, fraction.y)] {
            for (dx, wx) in [(0, 1.0 - fraction.x), (1, fraction.x)] {
                let (x, y) = (base.x as i32 + dx, base.y as i32 + dy);
                if !(0..SIZE as i32).contains(&x) || !(0..SIZE as i32).contains(&y) {
                    return 0.0;
                }
                h += self.approach[y as usize * SIZE + x as usize] * wx * wy;
            }
        }
        (h + CLEAR - p.y).max(self.at(p) + CLEAR - p.y).max(0.0)
    }
}

#[derive(Clone)]
pub(super) struct ContactPose {
    vertices: Vec<SkinVertex>,
    triangles: Vec<[usize; 3]>,
    joints: Vec<usize>,
    inverse_bind: Vec<Mat4>,
    seat: Vec<SkinVertex>,
    feet: [Vec<SkinVertex>; 2],
    legs: [[usize; 3]; 2],
    hip: usize,
    lift: f32,
    knees: [Option<Vec3>; 2],
    last_ankles: Option<[Vec3; 2]>,
    foot_lift: [f32; 2],
}
impl ContactPose {
    pub fn new(winner: &Character, loser: &crate::virtua_fighter::vf4::data::Fighter) -> anyhow::Result<Self> {
        use anyhow::Context;
        let model = kumite_assets::vf4::Model::from_glb(&kumite_fs::read(&loser.model)?)?;
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for part in model.parts.iter().filter(|p| p.group.is_none()) {
            let base = vertices.len();
            vertices.extend_from_slice(&part.vertices);
            triangles.extend(part.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| base + i as usize)));
        }
        let joints = model.joints.iter().map(|n| loser.joints.iter().position(|j| &j.name == n).context("missing result contact joint")).collect::<anyhow::Result<Vec<_>>>()?;
        let node = |name| winner.nodes.iter().position(|n| n.name == name).context("missing result leg joint");
        let legs = [[node("bone_013")?, node("bone_014")?, node("bone_015")?], [node("bone_017")?, node("bone_018")?, node("bone_019")?]];
        let hip = node("bone_012")?;
        let selected = |nodes: &[usize]| {
            winner.vertices.iter().filter(|v| v.joints.iter().zip(v.weights).filter(|(j, _)| nodes.contains(&winner.joints[**j as usize])).map(|(_, w)| w).sum::<f32>() > 0.5).copied().collect()
        };
        let seat = selected(&[hip, legs[0][0], legs[1][0]]);
        let feet = [selected(&[legs[0][2], node("bone_016")?]), selected(&[legs[1][2], node("bone_020")?])];
        Ok(Self { vertices, triangles, joints, inverse_bind: model.inverse_bind, seat, feet, legs, hip, lift: 0.0, knees: [None; 2], last_ankles: None, foot_lift: [0.0; 2] })
    }

    pub fn apply(&mut self, ch: &Character, original: &[Mat4], loser: &[Mat4]) -> Vec<Mat4> {
        let skin: Vec<_> = self.joints.iter().zip(&self.inverse_bind).map(|(&j, ib)| loser[j] * *ib).collect();
        let vertices: Vec<_> = self.vertices.iter().map(|v| skin_point(v, &skin)).collect();
        let centre = original[self.hip].w_axis.truncate();
        let surface = Surface::new(&vertices, &self.triangles, centre);
        let ankles = self.legs.map(|[_, _, a]| original[a].w_axis.truncate());
        let moving = [0, 1].map(|i| self.last_ankles.map_or(0.0, |old| ((ankles[i] - old[i]).with_y(0.0).length() - 0.006).max(0.0) / 0.035).min(1.0));
        let mut foot_lift = self.foot_lift.map(|h| (h - 0.02).max(0.0));
        let mut lift = (self.lift - 0.008).max(0.0);
        let mut out = original.to_vec();
        for _ in 0..8 {
            let shift = Mat4::from_translation(Vec3::Y * lift);
            out = original.iter().map(|m| shift * *m).collect();
            for (i, leg) in self.legs.iter().enumerate() {
                let preferred = original[leg[1]].w_axis.truncate() + Vec3::Y * lift;
                if lift > 0.0001 {
                    leg_to(ch, &mut out, *leg, ankles[i], preferred, self.knees[i]);
                }
                let skin = ch.skin_matrices(&out, Mat4::IDENTITY);
                let direct = penetration(&self.feet[i], &skin, &surface);
                let approach = self.feet[i].iter().map(|v| surface.foot_clearance(skin_point(v, &skin))).fold(0.0, f32::max);
                foot_lift[i] = foot_lift[i].max(direct + moving[i] * (approach - direct).max(0.0));
                let depth = foot_lift[i];
                leg_to(ch, &mut out, *leg, ankles[i] + Vec3::Y * depth, preferred, self.knees[i]);
            }
            let skin = ch.skin_matrices(&out, Mat4::IDENTITY);
            let depth = penetration(&self.seat, &skin, &surface);
            if depth < 0.001 || lift >= 0.35 {
                break;
            }
            lift = (lift + depth).min(0.35);
        }
        self.lift = lift;
        self.foot_lift = foot_lift;
        self.last_ankles = Some(ankles);
        self.knees = self.legs.map(|[_, k, _]| Some(out[k].w_axis.truncate()));
        out
    }
}
fn skin_point(v: &SkinVertex, skin: &[Mat4]) -> Vec3 {
    v.joints.iter().zip(v.weights).map(|(&j, w)| skin[j as usize].transform_point3(Vec3::from(v.pos)) * w).sum()
}
fn penetration(vertices: &[SkinVertex], skin: &[Mat4], surface: &Surface) -> f32 {
    vertices
        .iter()
        .map(|v| {
            let p = skin_point(v, skin);
            surface.at(p) + CLEAR - p.y
        })
        .fold(0.0, f32::max)
}
fn turn(ch: &Character, pose: &mut [Mat4], root: usize, at: Vec3, q: Quat) {
    let delta = Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_translation(-at);
    for (i, m) in pose.iter_mut().enumerate() {
        let mut node = Some(i);
        while let Some(n) = node {
            if n == root {
                *m = delta * *m;
                break;
            }
            node = ch.nodes[n].parent;
        }
    }
}
fn leg_to(ch: &Character, pose: &mut [Mat4], [thigh, knee, ankle]: [usize; 3], target: Vec3, preferred: Vec3, pole: Option<Vec3>) {
    let point = |i: usize| pose[i].w_axis.truncate();
    let (h, k, a) = (point(thigh), point(knee), point(ankle));
    let foot = pose[ankle].to_scale_rotation_translation().1;
    let (upper, lower) = (h.distance(k), k.distance(a));
    let reach = h.distance(target).clamp((upper - lower).abs() + 0.0001, upper + lower - 0.0001);
    let axis = (target - h).normalize_or(Vec3::Y);
    let along = (upper * upper - lower * lower + reach * reach) / (2.0 * reach);
    let guide = preferred - h;
    let mut bend = (guide - axis * guide.dot(axis)).normalize_or(Vec3::Z);
    if let Some(previous) = pole {
        let guide = previous - h;
        let was = (guide - axis * guide.dot(axis)).normalize_or(bend);
        let angle = was.dot(bend).clamp(-1.0, 1.0).acos();
        if angle > 0.20 {
            bend = Quat::IDENTITY.slerp(Quat::from_rotation_arc(was, bend), 0.20 / angle) * was;
        }
    }
    let goal_knee = h + axis * along + bend * (upper * upper - along * along).max(0.0).sqrt();
    turn(ch, pose, thigh, h, Quat::from_rotation_arc((k - h).normalize_or(Vec3::Y), (goal_knee - h).normalize_or(Vec3::Y)));
    let (k, a) = (pose[knee].w_axis.truncate(), pose[ankle].w_axis.truncate());
    let goal = h + axis * reach;
    turn(ch, pose, knee, k, Quat::from_rotation_arc((a - k).normalize_or(Vec3::Y), (goal - k).normalize_or(Vec3::Y)));
    let rotation = pose[ankle].to_scale_rotation_translation().1;
    turn(ch, pose, ankle, pose[ankle].w_axis.truncate(), foot * rotation.inverse());
}
