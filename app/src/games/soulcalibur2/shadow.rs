//! Project the animated body onto a small coverage grid. A texel is occupied
//! once even when many overlapping mesh triangles land on it. The shared
//! floor pass can then multiply the surface colour without dark seams.
use glam::{Vec2, Vec3, Vec3Swizzles};
use kumite_render::StaticVertex;

const N: usize = 64;
const STEP: f32 = 0.05;
const ORIGIN: Vec2 = Vec2::new(36., 36.);

#[derive(Default)]
pub(super) struct Shadow {
    cells: Vec<u8>,
    points: Vec<Vec2>,
}
impl Shadow {
    pub fn project(&mut self, pose: &[(Vec3, Vec3)], indices: &[u32], floor: Vec3, vertices: &mut Vec<StaticVertex>) {
        self.cells.resize(N * N, 0);
        self.cells.fill(0);
        self.points.clear();
        self.points.extend(pose.iter().map(|(point, _)| {
            let v = *point - floor;
            (v.xz() - Vec2::new(0.54, 0.29) * v.y.max(0.)) / STEP + ORIGIN
        }));
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| self.points[i as usize]);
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
                    let cell = &mut self.cells[y * N + x];
                    if *cell != 0 {
                        continue;
                    }
                    let p = Vec2::new(x as f32, y as f32) - a;
                    let u = p.perp_dot(c - a) * area.signum();
                    let v = (b - a).perp_dot(p) * area.signum();
                    if u >= 0. && v >= 0. && u + v <= area.abs() {
                        *cell = 1;
                    }
                }
            }
        }
        // Average four samples at each corner. Only covered cells and their
        // immediate neighbours need geometry.
        let coverage = |k: usize| self.cells[k] + self.cells[k - 1] + self.cells[k - N] + self.cells[k - N - 1];
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let k = y * N + x;
                let weights = [k, k + 1, k + N, k + N + 1].map(coverage);
                if weights == [0; 4] {
                    continue;
                }
                let [a, b, c, d] = std::array::from_fn(|i| {
                    let offset = (Vec2::new((x + i % 2) as f32, (y + i / 2) as f32) - ORIGIN - Vec2::splat(0.5)) * STEP;
                    let strength = weights[i] as f32 * 0.049;
                    StaticVertex { pos: (floor + Vec3::new(offset.x, 0., offset.y)).to_array(), color: [strength, strength, strength, 1.], cell: [0.; 4], normal: [0.; 4], uv: [0.; 2] }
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
    fn overlapping_triangles_darken_the_ground_once_and_follow_the_pose() {
        let mut shadow = Shadow::default();
        let mut mesh = vec![];
        let floor = Vec3::Y * 0.2;
        let pose = [Vec3::ZERO, Vec3::X, Vec3::Z].map(|v| (floor + v, Vec3::Y));
        shadow.project(&pose, &[0, 1, 2], floor, &mut mesh);
        assert!(!mesh.is_empty());
        let first = mesh.iter().map(|v| (v.pos, v.color)).collect::<Vec<_>>();
        mesh.clear();
        shadow.project(&pose, &[0, 1, 2, 2, 1, 0], floor, &mut mesh);
        assert!(mesh.iter().map(|v| (v.pos, v.color)).eq(first));
        mesh.clear();
        shadow.project(&pose, &[0, 0, 0], floor, &mut mesh);
        assert!(mesh.is_empty());
    }
}
