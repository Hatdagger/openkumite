//! A Tekken 4 arena's uneven ground under the drawn fighters: the body lowered to its lower planted foot, each planted
//! foot raised onto the ground under it by its leg (two bones: thigh, shin) and turned to its slope, as Tekken 4's own
//! foot IK keeps its fighters' feet on its steps and slopes (t4conv's README: track 6, "the game's foot IK").
//! A foot in the air is only kept out of the ground.
//! shortcut: the rule is ours (a planted foot: its ankle under 15 cm, none over 30 cm; the body on the lower foot),
//! not traced from Tekken 4's solver; upgrade: its code once found in the ELF.

use super::Body;
use glam::{Mat3, Mat4, Quat, Vec3};
use kumite_assets::Character;
use std::sync::{Arc, OnceLock, Weak};

/// Steps up to this high (m) are the ground under a fighter (over the fight's floor, under its feet over the root's);
/// higher faces (tables, rails) are not.
const STEP: f32 = 0.6;

// The mesh and its bind pose stay the same for the lifetime of a body.
// Flat stages never need to build these lists.
pub(crate) type Soles = [std::sync::OnceLock<Vec<Vec3>>; 2];

type Face = [Vec3; 3];

/// The same immutable arena is sampled by both fighters, the replay and rollback snapshots.
/// Index it once. Preserve the pack's face order in each cell for equal-height overlaps.
#[derive(Clone, Default)]
pub(crate) struct GroundIndex(Arc<OnceLock<Option<Grid>>>);

struct Grid {
    source: Weak<Vec<Vec3>>,
    cells: std::collections::HashMap<(i32, i32), Vec<Face>>,
}

fn cell(x: f32) -> i32 {
    (x * 0.5).floor() as i32
}

impl Grid {
    fn build(ground: &Arc<Vec<Vec3>>) -> Option<Self> {
        let faces = ground.as_chunks::<3>().0;
        if faces.len() <= 128 {
            return None;
        }
        let mut grid = Self { source: Arc::downgrade(ground), cells: Default::default() };
        // Bound storage for large scenery triangles or malformed packs. Fall back to
        // the mesh scan if the index would be much bigger than the source.
        let mut budget = faces.len().saturating_mul(12).min(500_000);
        for &[a, b, c] in faces {
            if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                return None;
            }
            let lo = a.min(b).min(c) - Vec3::splat(0.001);
            let hi = a.max(b).max(c) + Vec3::splat(0.001);
            let (x0, x1, z0, z1) = (cell(lo.x), cell(hi.x), cell(lo.z), cell(hi.z));
            let count = (x0.abs_diff(x1) as usize).checked_add(1)?.checked_mul((z0.abs_diff(z1) as usize).checked_add(1)?)?;
            if count > 256 {
                return None;
            }
            budget = budget.checked_sub(count)?;
            for x in x0..=x1 {
                for z in z0..=z1 {
                    grid.cells.entry((x, z)).or_default().push([a, b, c]);
                }
            }
        }
        Some(grid)
    }

    fn faces(&self, p: Vec3) -> &[Face] {
        self.cells.get(&(cell(p.x), cell(p.z))).map_or(&[], Vec::as_slice)
    }
}

impl GroundIndex {
    pub(crate) fn surface<'a>(&'a self, ground: &'a Arc<Vec<Vec3>>) -> Surface<'a> {
        let grid = self.0.get_or_init(|| Grid::build(ground)).as_ref().filter(|g| g.source.as_ptr() == Arc::as_ptr(ground));
        Surface { faces: ground.as_chunks::<3>().0, grid }
    }
}

pub(crate) struct Surface<'a> {
    faces: &'a [Face],
    grid: Option<&'a Grid>,
}

impl<'a> From<&'a [Face]> for Surface<'a> {
    fn from(faces: &'a [Face]) -> Self {
        Self { faces, grid: None }
    }
}

/// `pose` (node world matrices) with its feet on `ground`, and the placement to draw it with: `place` raised or lowered
/// to the ground the fighter stands on; `floor`: the height (m) its motion stands on (the fight's floor under it).
pub fn plant(body: &Body, pose: &mut [Mat4], place: Mat4, ground: &[[Vec3; 3]], floor: f32) -> Mat4 {
    plant_body(body, pose, place, ground.into(), floor)
}

pub(crate) fn plant_body(body: &Body, pose: &mut [Mat4], place: Mat4, ground: Surface<'_>, floor: f32) -> Mat4 {
    const JOINTS: [[&str; 3]; 2] = [["thigh_A", "shin_A", "foot_A"], ["thigh_B", "shin_B", "foot_B"]];
    plant_cached(&body.character, &body.twins, JOINTS, "pelvis", pose, place, ground, floor, Some(&body.soles))
}

/// [`plant`] on any skeleton: its legs' joints (thigh, shin, foot) and its hips by name, `twins` its twist copies.
#[allow(clippy::too_many_arguments)]
pub fn plant_joints(ch: &Character, twins: &[(usize, usize)], joints: [[&str; 3]; 2], pelvis: &str, pose: &mut [Mat4], place: Mat4, ground: &[[Vec3; 3]], floor: f32) -> Mat4 {
    plant_cached(ch, twins, joints, pelvis, pose, place, ground.into(), floor, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn plant_cached(
    ch: &Character,
    twins: &[(usize, usize)],
    joints: [[&str; 3]; 2],
    pelvis: &str,
    pose: &mut [Mat4],
    place: Mat4,
    surface: Surface<'_>,
    floor: f32,
    soles: Option<&Soles>,
) -> Mat4 {
    let node = |name: &str| ch.nodes.iter().position(|n| n.name == name).filter(|&n| n < pose.len());
    // (the raise to the drawn ground under the root; the feet's and the hips' ground: up to a step over it)
    let centre = place.w_axis.truncate();
    // An arena can contain over 11,000 floor faces. Cull once per pose
    // before probing the soles. Preserve face order for overlapping
    // surfaces, and use the full mesh for an outstretched limb.
    let Surface { faces: ground, grid } = surface;
    let range = 1.5;
    let nearby = (grid.is_none() && soles.is_some() && ground.len() > 128).then(|| {
        let outside = |a: f32, b: f32, c: f32, mid: f32| (a < mid - range && b < mid - range && c < mid - range) || (a > mid + range && b > mid + range && c > mid + range);
        ground.iter().filter(|[a, b, c]| !outside(a.x, b.x, c.x, centre.x) && !outside(a.z, b.z, c.z, centre.z)).copied().collect::<Vec<_>>()
    });
    let local = nearby.as_deref().unwrap_or(ground);
    let root = kumite_assets::ground_at(grid.map_or(local, |g| g.faces(centre)), centre.x, centre.z, floor + STEP).map_or(0.0, |g| g - floor);
    let under = |p: Vec3| {
        let faces = if let Some(grid) = grid {
            grid.faces(p)
        } else if (p.x - centre.x).abs() <= range && (p.z - centre.z).abs() <= range {
            local
        } else {
            ground
        };
        kumite_assets::ground_face(faces, p.x, p.z, floor + root + STEP)
    };
    let temporary = Soles::default();
    let soles = soles.unwrap_or(&temporary);
    // (each leg: thigh, shin, foot; how planted it is, the ground's slope under it, the foot tilted to it (up to 30
    // degrees); its raise to stand on the ground keeping the motion's own clearance over the fight's floor, and the
    // raise that only keeps it out of the ground, by its sole's points)
    let legs = [0, 1].map(|i| {
        let [t, s, f] = joints[i];
        let (thigh, shin, foot) = (node(t)?, node(s)?, node(f)?);
        let ankle = place.transform_point3(pose[foot].w_axis.truncate());
        let w = ((0.30 - (ankle.y - floor)) / 0.15).clamp(0.0, 1.0);
        let normal = under(ankle).map_or(Vec3::Y, |g| g.1);
        let tilt = Quat::from_rotation_arc(Vec3::Y, normal);
        let tilt = Quat::IDENTITY.slerp(tilt, w * (0.52 / tilt.angle_between(Quat::IDENTITY).max(0.52)));
        let points = soles[i].get_or_init(|| sole(ch, foot));
        let mut low = f32::MAX;
        let out = points
            .iter()
            .map(|&p| {
                let point = ankle + tilt * (place.transform_point3(pose[foot].transform_point3(p)) - ankle);
                low = low.min(point.y);
                under(point).map_or(floor + root, |g| g.0) - point.y
            })
            .reduce(f32::max)?;
        let clear = (low - floor).max(0.0);
        Some((thigh, shin, foot, w, tilt, out + clear, out))
    });
    let Some(base) = legs.iter().flatten().map(|&(.., w, _, stand, _)| w * stand + (1.0 - w) * root).reduce(f32::min) else {
        return Mat4::from_translation(Vec3::Y * root) * place;
    };
    // (a body down on the ground: on the ground under its hips as on the fight's floor; higher hips only kept out of it)
    let mut body_at = base;
    if let Some(p) = node(pelvis) {
        let hips = place.transform_point3(pose[p].w_axis.truncate());
        let w = ((0.5 - (hips.y - floor)) / 0.2).clamp(0.0, 1.0);
        let g = under(hips).map_or(root, |g| g.0 - floor);
        body_at = body_at.max(g - (1.0 - w) * (hips.y - floor).max(0.0));
    }
    let place = Mat4::from_translation(Vec3::Y * body_at) * place;
    let inv = place.inverse();
    for &(thigh, shin, foot, w, tilt, stand, out) in legs.iter().flatten() {
        let lift = w * (stand - body_at) + (1.0 - w) * (out - body_at).max(0.0);
        if lift.abs() < 1e-4 && w == 0.0 {
            continue;
        }
        let was = turn_of(pose[foot]);
        let (h, k, a) = (pose[thigh].w_axis.truncate(), pose[shin].w_axis.truncate(), pose[foot].w_axis.truncate());
        let target = a + inv.transform_vector3(Vec3::Y * lift);
        let (ta, tb) = ((k - h).length(), (a - k).length());
        let reach = (target - h).length().clamp((ta - tb).abs() + 1e-4, ta + tb - 1e-4);
        // (the knee bent to the reach, the way that leaves the ankle nearer it; then the thigh turned at it)
        let axis = (k - h).cross(a - h).normalize_or_zero();
        if axis != Vec3::ZERO {
            let angle = |x: Vec3, y: Vec3| x.normalize_or_zero().dot(y.normalize_or_zero()).clamp(-1.0, 1.0).acos();
            let want = ((ta * ta + tb * tb - reach * reach) / (2.0 * ta * tb)).clamp(-1.0, 1.0).acos();
            let turn = want - angle(h - k, a - k);
            let miss = |q: &Quat| ((k + *q * (a - k) - h).length() - reach).abs();
            let bend = [turn, -turn].map(|t| Quat::from_axis_angle(axis, t)).into_iter().min_by(|p, q| miss(p).total_cmp(&miss(q)));
            if let Some(q) = bend {
                turn_about(ch, twins, pose, shin, k, q);
            }
        }
        let a = pose[foot].w_axis.truncate();
        turn_about(ch, twins, pose, thigh, h, Quat::from_rotation_arc((a - h).normalize_or_zero(), (target - h).normalize_or_zero()));
        // (the foot as the motion turned it, then tilted)
        let (up, n) = (inv.transform_vector3(Vec3::Y).normalize_or_zero(), inv.transform_vector3(tilt * Vec3::Y).normalize_or_zero());
        let back = was * turn_of(pose[foot]).inverse();
        turn_about(ch, twins, pose, foot, pose[foot].w_axis.truncate(), Quat::from_rotation_arc(up, n) * back);
    }
    place
}

/// A foot's sole: its skin's lowest vertices in the bind pose (within 1.5 cm), in the foot's own space: each kept on
/// the ground under it (a step's edge under the foot).
fn sole(ch: &kumite_assets::Character, foot: usize) -> Vec<Vec3> {
    let Some(j) = ch.joints.iter().position(|&n| n == foot) else { return vec![] };
    let Some(ibm) = ch.inverse_bind.get(j) else { return vec![] };
    let skin: Vec<Vec3> = (ch.vertices.iter()).filter(|v| v.joints.iter().zip(v.weights).any(|(&k, w)| k as usize == j && w > 0.5)).map(|v| Vec3::from(v.pos)).collect();
    let low = skin.iter().map(|p| p.y).fold(f32::MAX, f32::min) + 0.015;
    skin.into_iter().filter(|p| p.y <= low).map(|p| ibm.transform_point3(p)).collect()
}

/// A matrix's turn (its scale left out).
fn turn_of(m: Mat4) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(m.x_axis.truncate().normalize_or_zero(), m.y_axis.truncate().normalize_or_zero(), m.z_axis.truncate().normalize_or_zero())).normalize()
}

/// Turns node `n`, what hangs from it and its twist copies by `q` about `at` (model space).
fn turn_about(ch: &Character, twins: &[(usize, usize)], pose: &mut [Mat4], n: usize, at: Vec3, q: Quat) {
    let d = Mat4::from_translation(at) * Mat4::from_quat(q) * Mat4::from_translation(-at);
    let nodes = &ch.nodes;
    let tops: Vec<usize> = std::iter::once(n).chain(twins.iter().filter(|t| t.1 == n).map(|t| t.0)).collect();
    for (i, m) in pose.iter_mut().enumerate() {
        let mut at = Some(i);
        while let Some(x) = at {
            if tops.contains(&x) {
                *m = d * *m;
                break;
            }
            at = nodes.get(x).and_then(|x| x.parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_floor_keeps_overlaps_edges_and_steps() {
        let mut ground = vec![];
        for i in -9..9 {
            for z in -9..9 {
                let p = Vec3::new(i as f32, 0., z as f32);
                ground.extend([p, p + Vec3::X, p + Vec3::Z]);
                ground.extend([p, p + Vec3::X + Vec3::Y * 0.25, p + Vec3::Z]);
            }
        }
        let ground = Arc::new(ground);
        let cache = GroundIndex::default();
        let surface = cache.surface(&ground);
        let Some(grid) = surface.grid else { panic!("regular mesh should be indexed") };
        for x in -42..=42 {
            for z in [-8., -2.5, 0., 0.125, 4., 10.] {
                let p = Vec3::new(x as f32 * 0.25, 0., z);
                for height in [0., 0.5] {
                    let sample = |faces: &[Face]| kumite_assets::ground_face(faces, p.x, p.z, height);
                    assert_eq!(sample(grid.faces(p)), sample(surface.faces));
                }
            }
        }
        let replacement = Arc::new(vec![Vec3::ZERO; 3]);
        assert!(cache.surface(&replacement).grid.is_none());
    }
}
