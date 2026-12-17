//! Project the animated body and weapon onto a small coverage grid. A texel is occupied
//! once even when many overlapping mesh triangles land on it. The shared
//! floor pass can then multiply the surface colour without dark seams.
use glam::{Vec2, Vec3, Vec3Swizzles};
use kumite_render::StaticVertex;

const N: usize = 88;
const STEP: f32 = 0.05;

#[derive(Default)]
pub(super) struct Shadow {
    cells: Vec<f32>,
    heights: Vec<f32>,
    filtered: Vec<f32>,
    points: Vec<Vec3>,
    floor: Vec3,
    slope: Vec2,
    origin: Vec2,
}
impl Shadow {
    pub fn begin(&mut self, floor: Vec3, slope: Vec2) {
        self.floor = floor;
        self.slope = slope;
        // Centre the grid on the projected torso, leaving room for the blade.
        self.origin = Vec2::splat(N as f32 * 0.5) + slope * (0.85 / STEP);
        self.cells.resize(N * N, 0.);
        self.cells.fill(0.);
        self.heights.resize(N * N, 0.);
        self.heights.fill(0.);
    }

    pub fn cast(&mut self, pose: &[(Vec3, Vec3)], indices: &[u32]) {
        self.points.clear();
        self.points.extend(pose.iter().map(|(point, _)| {
            let v = *point - self.floor;
            let h = v.y.max(0.);
            ((v.xz() - self.slope * h) / STEP + self.origin).extend(h)
        }));
        for t in indices.as_chunks::<3>().0 {
            let projected = t.map(|i| self.points[i as usize]);
            let [a, b, c] = projected.map(Vec3::truncate);
            let [ha, hb, hc] = projected.map(|p| p.z);
            let lo = a.min(b).min(c).ceil().max(Vec2::ONE);
            let hi = a.max(b).max(c).floor().min(Vec2::splat((N - 2) as f32));
            if lo.x > hi.x || lo.y > hi.y {
                continue;
            }
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-6 {
                continue;
            }
            for y in lo.y as usize..=hi.y as usize {
                for x in lo.x as usize..=hi.x as usize {
                    let k = y * N + x;
                    let p = Vec2::new(x as f32, y as f32) - a;
                    let u = p.perp_dot(c - a) * area.signum();
                    let v = (b - a).perp_dot(p) * area.signum();
                    if u >= 0. && v >= 0. && u + v <= area.abs() {
                        let height = ha + ((hb - ha) * u + (hc - ha) * v) / area.abs();
                        // A dense contact shadow directly beneath the shoes.
                        let contact = (1. - height / 0.18).clamp(0., 1.);
                        self.cells[k] = self.cells[k].max(0.114 + 0.086 * contact);
                        self.heights[k] = self.heights[k].max(height);
                    }
                }
            }
        }
    }

    /// Sample the nearest occluder along the key light for the current mesh.
    /// A depth bias prevents a vertex from shadowing its own surface.
    pub fn occlusion(&self, id: usize) -> f32 {
        let q = self.points[id];
        if q.x < 0. || q.y < 0. || q.x >= (N - 1) as f32 || q.y >= (N - 1) as f32 {
            return 0.;
        }
        let k = q.y as usize * N + q.x as usize;
        let blocked = |i: usize| ((self.heights[i] - q.z - 0.045) / 0.08).clamp(0., 1.);
        let row = |i| blocked(i) * (1. - q.x.fract()) + blocked(i + 1) * q.x.fract();
        row(k) * (1. - q.y.fract()) + row(k + N) * q.y.fract()
    }

    pub fn emit(&mut self, vertices: &mut Vec<StaticVertex>) {
        // A tent filter softens moving silhouettes. One sample per corner,
        // shared by adjacent quads, including where two meshes overlap.
        let filtered = &mut self.filtered;
        filtered.resize(N * N, 0.);
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let k = y * N + x;
                let row = |i: usize| self.cells[i - 1] + 2. * self.cells[i] + self.cells[i + 1];
                filtered[k] = (row(k - N) + 2. * row(k) + row(k + N)) / 16.;
            }
        }
        for y in 0..N - 1 {
            for x in 0..N - 1 {
                let k = y * N + x;
                let weights = [k, k + 1, k + N, k + N + 1].map(|i| filtered[i]);
                if weights == [0.; 4] {
                    continue;
                }
                let [a, b, c, d] = std::array::from_fn(|i| {
                    let offset = (Vec2::new((x + i % 2) as f32, (y + i / 2) as f32) - self.origin) * STEP;
                    let strength = weights[i];
                    StaticVertex { pos: (self.floor + Vec3::new(offset.x, 0., offset.y)).to_array(), color: [strength, strength, strength, 1.], cell: [0.; 4], normal: [0.; 4], uv: [0.; 2] }
                });
                vertices.extend([a, c, b, b, c, d]);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occlusion_only_affects_vertices_behind_the_caster_and_resets_on_the_next_frame() {
        let mut shadow = Shadow::default();
        let pose = [Vec3::Y, Vec3::Y + Vec3::X, Vec3::Y + Vec3::Z, Vec3::new(0.2, 0., 0.2), Vec3::new(0.2, 1., 0.2)].map(|v| (v, Vec3::Y));
        shadow.begin(Vec3::ZERO, Vec2::ZERO);
        shadow.cast(&pose, &[0, 1, 2]);
        assert_eq!(shadow.occlusion(3), 1.);
        assert_eq!(shadow.occlusion(4), 0.);
        shadow.begin(Vec3::ZERO, Vec2::ZERO);
        shadow.cast(&pose, &[]);
        assert_eq!(shadow.occlusion(3), 0.);
    }

    #[test]
    fn weapon_extends_the_same_silhouette_and_contact_is_darker() {
        let mut shadow = Shadow::default();
        let mut mesh = vec![];
        let triangle = |h| [Vec3::ZERO, Vec3::X * 0.5, Vec3::Z * 0.5].map(|v| (v + Vec3::Y * h, Vec3::Y));
        shadow.begin(Vec3::ZERO, Vec2::X);
        shadow.cast(&triangle(0.), &[0, 1, 2]);
        shadow.cast(&triangle(1.), &[0, 1, 2]);
        shadow.emit(&mut mesh);
        let strength = |left| mesh.iter().filter(|v| (v.pos[0] < -0.5) == left).map(|v| v.color[0]).fold(0., f32::max);
        assert!(strength(true) > 0.);
        assert!(strength(false) > strength(true));
    }

    #[test]
    fn overlapping_triangles_darken_the_ground_once_and_follow_the_pose() {
        let mut shadow = Shadow::default();
        let mut mesh = vec![];
        let floor = Vec3::Y * 0.2;
        let pose = [Vec3::ZERO, Vec3::X, Vec3::Z].map(|v| (floor + v, Vec3::Y));
        shadow.begin(floor, Vec2::ZERO);
        shadow.cast(&pose, &[0, 1, 2]);
        shadow.emit(&mut mesh);
        assert!(!mesh.is_empty());
        let first = mesh.iter().map(|v| (v.pos, v.color)).collect::<Vec<_>>();
        mesh.clear();
        shadow.begin(floor, Vec2::ZERO);
        shadow.cast(&pose, &[0, 1, 2, 2, 1, 0]);
        shadow.emit(&mut mesh);
        assert!(mesh.iter().map(|v| (v.pos, v.color)).eq(first));
        mesh.clear();
        shadow.begin(floor, Vec2::ZERO);
        shadow.cast(&pose, &[0, 0, 0]);
        shadow.emit(&mut mesh);
        assert!(mesh.is_empty());
    }
}
