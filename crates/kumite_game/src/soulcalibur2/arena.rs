//! The second OLK stage section ends with indexed collision faces. Read
//! those directly instead of relying on the platform-specific grid cache.
use super::data;
use anyhow::{ensure, Context, Result};
use glam::{Vec2, Vec3, Vec3Swizzles};
use ok_soulcalibur2_converter::archive::sections;
use std::path::Path;

const RADIUS: f32 = 0.28;
struct Floor {
    origin: Vec2,
    edge: [Vec2; 2],
    area: f32,
    heights: Vec3,
}
impl Floor {
    fn new([a, b, c]: [Vec3; 3]) -> Option<Self> {
        let edge = [(b - a).xz(), (c - a).xz()];
        let area = edge[0].perp_dot(edge[1]);
        (area.abs() > 1.0e-7).then_some(Self { origin: a.xz(), edge, area, heights: Vec3::new(a.y, b.y, c.y) })
    }
    fn height(&self, p: Vec2) -> Option<f32> {
        let v = p - self.origin;
        let x = v.perp_dot(self.edge[1]) / self.area;
        let y = self.edge[0].perp_dot(v) / self.area;
        let w = Vec3::new(1. - x - y, x, y);
        (w.min_element() >= -0.0001).then(|| self.heights.dot(w))
    }
}
struct Wall {
    start: Vec2,
    end: Vec2,
}
impl Wall {
    // Sweep a disc against the finite segment and both rounded end caps.
    // Return the earliest contact and the supporting plane at that point.
    fn hit(&self, origin: Vec2, delta: Vec2) -> Option<(f32, Vec2, Vec2)> {
        let edge = self.end - self.start;
        let n = edge.length_squared();
        if n < 1.0e-8 {
            return None;
        }
        let along = |p: Vec2| (p - self.start).dot(edge) / n;
        let closest = self.start + edge * along(origin).clamp(0., 1.);
        let gap = origin - closest;
        if gap.length_squared() < RADIUS * RADIUS - 1.0e-6 {
            let normal = gap.try_normalize().unwrap_or_else(|| {
                let v = edge.perp().normalize();
                if delta.dot(v) < 0. {
                    -v
                } else {
                    v
                }
            });
            if (origin + delta - closest).dot(normal) < RADIUS {
                return Some((0., normal, closest));
            }
        }
        let mut normal = edge.perp().normalize();
        if gap.dot(normal) < 0. {
            normal = -normal
        }
        let speed = -delta.dot(normal);
        if speed > 1.0e-7 {
            let t = ((origin - self.start).dot(normal) - RADIUS) / speed;
            if t <= 1. && t * speed >= -1.0e-5 && (0. ..=1.).contains(&along(origin + delta * t)) {
                return Some((t.max(0.), normal, self.start));
            }
        }
        let a = delta.length_squared();
        if a < 1.0e-12 {
            return None;
        }
        [self.start, self.end]
            .into_iter()
            .filter_map(|cap| {
                let rel = origin - cap;
                let b = rel.dot(delta);
                if b >= 0. {
                    return None;
                }
                let d = b * b - a * (rel.length_squared() - RADIUS * RADIUS);
                if d <= 0. {
                    return None;
                }
                let t = ((-b - d.sqrt()) / a).max(0.);
                if t > 1. {
                    return None;
                }
                let center = origin + t * delta;
                if along(center).clamp(0., 1.) != along(cap) {
                    return None;
                }
                Some((t, (center - cap).try_normalize()?, cap))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}
#[derive(Default)]
pub struct Arena {
    floor: Vec<Floor>,
    walls: Vec<Wall>,
}
fn read_vec3(b: &[u8]) -> Result<Vec3> {
    let f = |s: &[u8]| f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let v = Vec3::new(f(b), f(&b[4..]), f(&b[8..]));
    ensure!(v.is_finite() && v.abs().max_element() < 100_000., "bad stage coordinates");
    Ok(v)
}
impl Arena {
    pub(super) fn external(&self) -> bool {
        self.floor.is_empty()
    }
    pub fn load(root: &Path, slot: usize) -> Result<Self> {
        // 398 contains the same bridge deck as 370, but its own collision
        // section describes a square platform, allowing walks into midair.
        let collision = if slot == 398 { 370 } else { slot };
        let bytes = data::record(root, 3, collision)?;
        let parts = sections(&bytes);
        Self::parse(parts.get(1).context("missing stage collision")?, slot)
    }
    fn parse(bytes: &[u8], slot: usize) -> Result<Self> {
        let header = bytes.get(..48).context("missing collision header")?;
        let count = u16::from_le_bytes(header[30..32].try_into()?) as usize;
        let end = u32::from_le_bytes(header[36..40].try_into()?) as usize;
        let start = end.checked_sub(count * 64).context("bad collision length")?;
        ensure!(start >= 48 && count <= 16384, "invalid stage collision table");
        let mut floor = vec![];
        let mut walls = vec![];
        for (i, b) in bytes.get(start..end).context("truncated collision table")?.as_chunks::<64>().0.iter().enumerate() {
            ensure!(u32::from_le_bytes(b[44..48].try_into()?) as usize == i, "invalid collision face index");
            let category = b[12];
            let points = [read_vec3(b)?, read_vec3(&b[16..])?, read_vec3(&b[32..])?].map(|p| super::stage_position(slot, p));
            // Two collapsed triangles on stage 132 have undefined normals.
            // Ignore zero-area faces before reading the plane, and still
            // reject non-finite geometry or normals on ordinary triangles.
            if (points[1] - points[0]).cross(points[2] - points[0]).length_squared() <= 1.0e-14 {
                continue;
            }
            let normal = super::stage_direction(slot, read_vec3(&b[48..])?);
            let y = Vec3::new(points[0].y, points[1].y, points[2].y);
            // Filter out the out-of-bounds catcher and scenery. Height
            // limits are provisional for the current ground-based moves.
            if category & 15 == 0
                && !matches!(category, 0xc0 | 0xe0)
                && normal.y > 0.5
                && y.max_element() >= -0.32
                && y.min_element() <= 0.49
                && let Some(face) = Floor::new(points)
            {
                floor.push(face);
            }
            // C1 marks open ring edges. E1 marks the outer camera bounds.
            if category & 15 == 1 && !matches!(category, 0xc1 | 0xd1 | 0xe1) && y.min_element() < 0.5 && y.max_element() > 0.6 && normal.y.abs() < 0.5 {
                let mut a = points.map(|v| v.xz());
                let axis = normal.xz().perp();
                a.sort_by(|a, b| a.dot(axis).total_cmp(&b.dot(axis)));
                walls.push(Wall { start: a[0], end: a[2] });
            }
        }
        ensure!(!floor.is_empty(), "stage collision has no walkable faces");
        Ok(Self { floor, walls })
    }
    /// Check both sides before using the shrine’s opening distance.
    pub fn start_x(&self) -> f32 {
        if [-1.75, 1.75].iter().all(|&x| self.height(Vec3::X * x).is_some()) {
            1.75
        } else {
            1.25
        }
    }
    pub fn height(&self, p: Vec3) -> Option<f32> {
        self.floor.iter().filter_map(|face| face.height(p.xz())).filter(|h| (-0.32..=0.49).contains(h)).max_by(f32::total_cmp)
    }
    fn slide(&self, mut origin: Vec2, mut goal: Vec2) -> Vec2 {
        // Resolve in travel order, including a second wall after a slide.
        for _ in 0..4 {
            let delta = goal - origin;
            let Some((t, normal, base)) = self.walls.iter().filter_map(|w| w.hit(origin, delta)).min_by(|a, b| a.0.total_cmp(&b.0)) else { return goal };
            origin += delta * t;
            let clear = |p: Vec2| p + normal * (RADIUS + 0.000002 - (p - base).dot(normal)).max(0.);
            origin = clear(origin);
            goal = clear(goal);
        }
        origin
    }
    pub(super) fn block_walls(&self, previous: Vec3, pos: &mut Vec3) {
        let p = self.slide(previous.xz(), pos.xz());
        pos.x = p.x;
        pos.z = p.y;
    }
    pub fn constrain(&self, previous: Vec3, next: &mut Vec3) -> Option<f32> {
        self.block_walls(previous, next);
        self.height(*next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_and_slopes_are_independent_of_winding() {
        for (a, b) in [(Vec3::X, Vec3::Z), (Vec3::Z, Vec3::X)] {
            let face = Floor::new([Vec3::ZERO, a, b + Vec3::Y]).unwrap();
            assert_eq!(face.height(Vec2::splat(0.5)), Some(0.5));
            assert_eq!(face.height(Vec2::ONE), None);
        }
        assert!(Floor::new([Vec3::ZERO; 3]).is_none());
    }
    #[test]
    fn walls_block_crossings_but_allow_movement_past_the_end() {
        let arena = Arena { floor: vec![], walls: vec![Wall { start: Vec2::NEG_Y, end: Vec2::Y }] };
        let p = arena.slide(Vec2::X, Vec2::new(-0.1, 0.2));
        assert!((p.x - RADIUS).abs() < 0.00001);
        let end = Vec2::new(-0.1, 2.);
        assert_eq!(arena.slide(Vec2::new(0.05, 2.), end), end);
        let slide = arena.slide(Vec2::X, Vec2::new(-1., 1.4));
        assert!((slide.x - RADIUS).abs() < 0.00001 && (slide.y - 1.4).abs() < 0.00001);
        let cap = arena.slide(Vec2::new(0.9, 1.1), Vec2::new(-0.9, 1.1));
        assert!(cap.y > 1.1 && cap.distance(Vec2::Y) >= RADIUS);
        let tangent = Vec2::new(RADIUS, 0.8);
        assert_eq!(arena.slide(Vec2::new(RADIUS, 0.), tangent), tangent);
    }
    #[test]
    fn corners_stop_a_fast_slide_independent_of_wall_order() {
        let mut arena = Arena { floor: vec![], walls: vec![Wall { start: Vec2::ZERO, end: Vec2::Y * 2. }, Wall { start: Vec2::X * 2., end: Vec2::ZERO }] };
        for _ in 0..2 {
            let p = arena.slide(Vec2::ONE, Vec2::new(-2., -1.));
            assert!(p.distance(Vec2::splat(RADIUS)) < 0.00001, "{p}");
            arena.walls.reverse();
        }
    }
    #[test]
    fn truncated_grid_is_rejected() {
        let mut data = [0; 48];
        assert!(Arena::parse(&data[..20], 0).is_err());
        data[30] = 1;
        assert!(Arena::parse(&data, 0).is_err());
    }
    #[test]
    #[ignore = "needs OK_SC2"]
    fn disc_collision_covers_both_spawns() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for &id in super::super::STAGES {
            let arena = Arena::load(&root, id).with_context(|| format!("arena {id}"))?;
            let spacing = arena.start_x();
            for x in [-spacing, 0., spacing] {
                let p = Vec3::X * x;
                let mut next = p;
                assert!(arena.constrain(p, &mut next).is_some(), "stage {id} spawn {x}");
                assert!(p.distance(next) < 0.001, "stage {id} obstacle at {x}");
            }
            assert!(arena.height(Vec3::X * 300.).is_none());
            if matches!(id, 370 | 398) {
                assert!(arena.height(Vec3::X * 5.).is_some(), "stage {id} bridge deck");
                assert!(arena.height(Vec3::Z * 2.).is_none(), "stage {id} bridge edge");
            }
            if id == 246 {
                assert!(arena.height(Vec3::X * 7.).is_some());
                assert!(arena.height(Vec3::new(7.8, 0., 7.8)).is_none());
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn same_impact_at_a_wall_an_open_edge_and_in_practice() -> Result<()> {
        use super::super::{Fight, LIFE};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        let edge = 1.14;
        std::sync::Arc::get_mut(&mut f.arena).unwrap().floor = vec![Floor::new([Vec3::new(-6., 0., 0.), Vec3::new(edge, 0., -4.), Vec3::new(edge, 0., 4.)]).unwrap()];
        for (wall, training) in [(true, false), (false, true), (false, false)] {
            std::sync::Arc::get_mut(&mut f.arena).unwrap().walls.clear();
            if wall {
                std::sync::Arc::get_mut(&mut f.arena).unwrap().walls.push(Wall { start: Vec2::new(edge, -4.), end: Vec2::new(edge, 4.) });
            }
            f.reset();
            f.training = training;
            f.actors[0].position = Vec3::X * (-0.6);
            f.actors[1].position = Vec3::X * 0.76;
            let blow = f.actors[0].style.strikes[0].blow;
            f.actors[1].receive(blow, Vec3::X, Vec3::X, false, false);
            for _ in 0..24 {
                f.step(Default::default());
            }
            assert_eq!(f.ring_out, [false, !wall && !training]);
            if wall {
                assert!(f.actors[1].position.x <= edge - RADIUS + 1e-4);
            }
            assert_eq!(f.actors[1].life, if !wall && !training { 0 } else { LIFE });
            assert_eq!(f.result, (!wall && !training).then_some(0));
        }
        Ok(())
    }
}
