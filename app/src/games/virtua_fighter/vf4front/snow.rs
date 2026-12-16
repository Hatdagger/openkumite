//! Castle's EVOEF_CAS groups. Keep the visual snow surface separate from the
//! collision plane. The pack supplies the sheet, flake silhouettes and UVs.
//! Drift, settling and compression are approximations on the 60 Hz scene clock.
use super::*;

// The Castle ring extends six metres each way from the arena origin.
const HALF: f32 = 6.;
const THICKNESS: f32 = 0.088;
const BANK: f32 = 0.056;
const CLEARANCE: f32 = 0.012;
const FRESH: [f32; 4] = [0.78, 0.87, 0.905, 1.];
const SIDE: usize = 129;
const CELL: f32 = 2. * HALF / (SIDE - 1) as f32;

struct Cover {
    floor: f32,
    points: Vec<StaticVertex>,
    dirty: bool,
}
impl Cover {
    fn new(floor: f32) -> Self {
        let points = (0..SIDE * SIDE)
            .map(|i| {
                let (x, z) = ((i % SIDE) as f32 * CELL - HALF, (i / SIDE) as f32 * CELL - HALF);
                vertex([x, floor + THICKNESS, z], [x * 0.55, z * 0.55], FRESH)
            })
            .collect();
        Self { floor, points, dirty: false }
    }
    fn indices() -> Vec<u32> {
        let mut out = Vec::with_capacity(6 * (SIDE - 1) * (SIDE - 1));
        let n = SIDE as u32;
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let i = z * n + x;
                out.extend([i, i + n, i + 1, i + n, i + n + 1, i + 1]);
            }
        }
        out
    }
    // Stamp the whole swept contact on the grid. Small gaps between cells
    // show up as a row of dots when a fighter slides quickly across the ring.
    fn press(&mut self, from: Vec3, to: Vec3, radius: f32) -> bool {
        let coord = |v: f32| ((v + HALF) / CELL).round() as usize;
        let range = |a: f32, b: f32| coord(a.min(b) - radius)..=coord(a.max(b) + radius).min(SIDE - 1);
        let delta = to - from;
        let length2 = delta.length_squared().max(1e-7);
        let mut fresh = false;
        for j in range(from.z, to.z) {
            for i in range(from.x, to.x) {
                let v = &mut self.points[j * SIDE + i];
                let d = Vec3::new(v.pos[0], 0., v.pos[2]) - from;
                let offset = d - delta * (d.dot(delta) / length2).clamp(0., 1.);
                // Break up the rim in ring space, so its shape stays fixed as the camera moves.
                let grain = fraction((j * SIDE + i) as u32);
                let r = offset.length() / radius * (0.93 + grain * 0.14);
                if r >= 1. {
                    continue;
                }
                let depth = (2.05 - r * 2.8).clamp(0., 1.);
                let rim = (1. - (r - 0.77).abs() * 4.4).max(0.);
                let surface = self.floor + THICKNESS;
                let y = surface - depth * (THICKNESS - CLEARANCE) + (BANK - 0.029 * grain) * rim;
                // A raised lip of powder may never refill an existing track.
                if (y < surface && v.pos[1] > y) || (v.pos[1] >= surface && v.pos[1] < y) {
                    fresh |= depth > 0.6 && v.pos[1] >= surface;
                    v.pos[1] = y;
                    let bank = (0.08 + grain * 0.14) * rim;
                    v.color = [FRESH[0] - 0.23 * depth + bank, FRESH[1] - 0.25 * depth + bank, FRESH[2] - 0.14 * depth + bank, 1.];
                    self.dirty = true;
                }
            }
        }
        fresh
    }
}

#[derive(Clone, Copy, Default)]
struct Trace {
    last: Option<(u32, Vec3)>,
    burst: u32,
}

impl Trace {
    fn mark(&mut self, cover: &mut Cover, frame: u32, mut p: Vec3, body: bool) -> Option<Vec3> {
        let height = p.y - cover.floor;
        let limit = if body { 0.32 } else { 0.22 };
        if !p.is_finite() || !(-0.12..=limit).contains(&height) || p.x.abs() > HALF || p.z.abs() > HALF {
            self.last = None;
            return None;
        }
        p.y = 0.;
        // Never bridge a jump, a cut to a new round or a teleport.
        let prev = self.last.replace((frame, p)).filter(|(t, q)| frame.wrapping_sub(*t) == 1 && p.distance_squared(*q) < 0.75 * 0.75);
        let from = prev.map_or(p, |(_, q)| q);
        let fresh = cover.press(from, p, if body { 0.58 } else { 0.32 });
        if fresh && frame.wrapping_sub(self.burst) > 10 && (prev.is_none() || p.distance_squared(from) > 0.015 * 0.015) {
            self.burst = frame;
            Some(p + Vec3::Y * (cover.floor + THICKNESS))
        } else {
            None
        }
    }
}

// Two 32-frame SIBUKI sequences. Keep the authored triangles and UVs,
// batching all active scuffs and landings into one dynamic buffer.
const BURSTS: usize = 8;
struct Powder {
    frames: Vec<Vec<StaticVertex>>,
    active: Vec<(u32, Vec3, usize)>,
    vertices: Vec<StaticVertex>,
    mesh: StaticMesh,
}
impl Powder {
    fn load(r: &Renderer, model: &Model) -> Option<Self> {
        let mut frames = Vec::new();
        let group = |id| model.parts.iter().find(|p| p.display == Some(id));
        for id in 65..129 {
            let part = group(id)?;
            frames.push(
                part.indices
                    .iter()
                    .map(|&i| {
                        let v = &part.vertices[i as usize];
                        vertex(v.pos, v.uv, [0.93, 0.96, 1., 1.])
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let count = BURSTS * frames.iter().map(Vec::len).max()?;
        if count == 0 {
            return None;
        }
        let vertices = vec![vertex([0.; 3], [0.; 2], [0.; 4]); count];
        let mesh = r.dynamic_mesh(&vertices, &(0..count as u32).collect::<Vec<_>>(), texture(r, group(65)?));
        Some(Self { frames, active: Vec::with_capacity(BURSTS), vertices, mesh })
    }
    fn update(&mut self, r: &Renderer, frame: u32) {
        if self.active.is_empty() {
            return;
        }
        let mut out = self.vertices.iter_mut();
        for &(start, p, base) in &self.active {
            let age = frame.wrapping_sub(start) as usize;
            for (v, dest) in self.frames[base + age].iter().zip(out.by_ref()) {
                *dest = *v;
                dest.pos = (p + Vec3::from(v.pos) * if base == 0 { 0.70 } else { 1. }).to_array();
            }
        }
        for v in out {
            v.pos = [0.; 3];
        }
        r.update_mesh(&mut self.mesh, &self.vertices);
    }
}
fn vertex(pos: [f32; 3], uv: [f32; 2], color: [f32; 4]) -> StaticVertex {
    StaticVertex { pos, uv, color, cell: [0.; 4], normal: [0.; 4] }
}
struct Flake {
    origin: Vec3,
    shape: [[f32; 2]; 3],
    speed: f32,
    phase: f32,
}
// No game RNG or frame-time input. Drawing a paused frame is idempotent.
fn fraction(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    ((n ^ (n >> 16)) >> 8) as f32 / 16777216.
}
impl Flake {
    fn at(&self, time: f32) -> Vec3 {
        let t = self.phase + time * self.speed;
        let wrap = |p: f32| (p + 9.).rem_euclid(18.) - 9.;
        Vec3::new(wrap(self.origin.x + time * 0.32 + t.sin() * 0.26), (self.origin.y - time * self.speed).rem_euclid(8.), wrap(self.origin.z + time * 0.09 + (t * 0.63).cos() * 0.31))
    }
}
pub(super) struct Snow {
    cover: Cover,
    sheet: StaticMesh,
    flakes: Vec<Flake>,
    vertices: Vec<StaticVertex>,
    falling: StaticMesh,
    frame: u32,
    contacts: [[Trace; 3]; kumite_catalog::MAX_PLAYERS],
    powder: Option<Powder>,
}
impl Snow {
    pub fn load(r: &Renderer, root: &Path, code: &str, floor: f32) -> Result<Option<Self>> {
        if code != "CAS" {
            return Ok(None);
        }
        let path = root.join("stages/effects/evoef_cas.glb");
        if !kumite_fs::exists(&path) {
            return Ok(None);
        }
        let model = read_model(&path)?;
        let Some(surface) = model.parts.iter().find(|p| p.display == Some(64)).and_then(|p| p.texture.as_ref()) else { return Ok(None) };
        let Some(spark) = model.parts.iter().find(|p| p.display == Some(129)).and_then(|p| p.texture.as_ref()) else { return Ok(None) };
        let mut flakes = Vec::new();
        let mut vertices = Vec::new();
        for part in model.parts.iter().filter(|p| matches!(p.display, Some(129 | 130))) {
            let [a, b, c] = part.indices.as_slice() else { continue };
            let tri = [a, b, c].map(|&i| &part.vertices[i as usize]);
            let center = tri.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>() / 3.;
            let seed = flakes.len() as u32 * 7;
            let scale = 0.42 + fraction(seed + 5) * 0.62;
            // The second flake group lies on tilted planes.
            let edge = Vec3::from(tri[1].pos) - Vec3::from(tri[0].pos);
            let along = edge.normalize_or(Vec3::X);
            let perpendicular = (center - Vec3::from(tri[2].pos)).normalize_or(Vec3::Z);
            let shape = tri.map(|v| {
                let offset = (Vec3::from(v.pos) - center) * scale;
                [offset.dot(along), offset.dot(perpendicular)]
            });
            let origin = Vec3::new((fraction(seed + 1) - 0.5) * 18. + center.x, fraction(seed + 2) * 8., (fraction(seed + 3) - 0.5) * 18. + center.z);
            flakes.push(Flake { origin, shape, speed: 0.65 + fraction(seed + 4) * 0.86, phase: fraction(seed + 6) * std::f32::consts::TAU });
            vertices.extend(tri.map(|v| vertex([0.; 3], v.uv, [1.; 4])));
        }
        if flakes.is_empty() {
            return Ok(None);
        }
        let cover = Cover::new(floor);
        let sheet = r.dynamic_mesh(&cover.points, &Cover::indices(), r.texture_smooth_tiled(surface.width, surface.height, &surface.rgba)).shadowed(true);
        let falling = r.dynamic_mesh(&vertices, &(0..vertices.len() as u32).collect::<Vec<_>>(), r.texture_smooth_clamped(spark.width, spark.height, &spark.rgba)).blended(1);
        Ok(Some(Self { cover, sheet, flakes, vertices, falling, frame: 0, contacts: Default::default(), powder: Powder::load(r, &model) }))
    }
    pub fn surface_top(&self) -> f32 {
        self.cover.floor + THICKNESS + BANK
    }
    pub fn advance(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        if let Some(powder) = &mut self.powder {
            powder.active.retain(|&(start, _, _)| self.frame.wrapping_sub(start) < 32);
        }
    }
    pub fn contact(&mut self, seat: usize, probe: usize, p: Vec3) {
        let body = probe == 2;
        if let Some(pos) = self.contacts[seat][probe].mark(&mut self.cover, self.frame, p, body)
            && let Some(powder) = &mut self.powder
            && powder.active.len() < BURSTS
        {
            powder.active.push((self.frame, pos, if body { 32 } else { 0 }));
        }
    }
    pub fn update(&mut self, r: &Renderer, eye: Vec3) {
        if self.cover.dirty {
            r.update_mesh(&mut self.sheet, &self.cover.points);
            self.cover.dirty = false;
        }
        if let Some(powder) = &mut self.powder {
            powder.update(r, self.frame);
        }
        let time = self.frame as f32 / 60.;
        for (flake, tri) in self.flakes.iter().zip(self.vertices.as_chunks_mut::<3>().0) {
            let p = flake.at(time);
            let center = p + Vec3::Y * self.cover.floor;
            let to_eye = eye - center;
            let normal = to_eye.normalize_or(Vec3::Z);
            let right = Vec3::Y.cross(normal).normalize_or(Vec3::X);
            let up = normal.cross(right);
            let fade = ((to_eye.length() - 0.7) * 0.85).clamp(0., 1.) * (p.y * 5.).min(1.) * ((8. - p.y) * 2.).min(1.);
            for (v, [x, y]) in tri.iter_mut().zip(flake.shape) {
                v.pos = (center + right * x + up * y).to_array();
                v.color = [fade, fade, fade, 1.];
            }
        }
        r.update_mesh(&mut self.falling, &self.vertices);
    }
    pub fn meshes(&self) -> impl Iterator<Item = &StaticMesh> {
        [&self.sheet, &self.falling].into_iter().chain(self.powder.iter().filter(|p| !p.active.is_empty()).map(|p| &p.mesh))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_planted_feet_compress_the_surface() {
        let mut s = Cover::new(4.);
        let mut trace = Trace::default();
        for p in [Vec3::Y * 4.4, Vec3::Y * 3., Vec3::new(8., 4., 0.), Vec3::NAN] {
            trace.mark(&mut s, 1, p, false);
        }
        assert!(!s.dirty);
        trace.mark(&mut s, 2, Vec3::Y * 4.1, false);
        assert!(s.dirty);
        let mid = SIDE * SIDE / 2;
        let y = s.points[mid].pos[1];
        assert!(y > 4. && y < s.points[mid + 4].pos[1]);
        s.dirty = false;
        trace.mark(&mut s, 2, Vec3::Y * 4.1, false);
        assert!(!s.dirty);
        assert!(Cover::indices().iter().all(|i| (*i as usize) < s.points.len()));
    }
    #[test]
    fn slides_leave_a_continuous_track_but_jumps_do_not() {
        let mut cover = Cover::new(4.);
        let mut trace = Trace::default();
        let mid = SIDE * SIDE / 2;
        let point = |i: i32| Vec3::new(i as f32 * CELL, 4.11, 0.);
        for (t, i) in [(1, -6), (2, 0), (3, 6), (7, 14), (8, 38)] {
            trace.mark(&mut cover, t, point(i), false);
        }
        for v in &cover.points[mid - 6..=mid + 6] {
            assert!(v.pos[1] < 4.02 && v.color[0] < 0.60);
        }
        for i in [10, 26] {
            assert_eq!(cover.points[mid + i].pos[1], 4. + THICKNESS);
        }
        assert!(cover.points[mid + SIDE * 3].pos[1] > 4. + THICKNESS);
        trace.mark(&mut cover, 9, Vec3::new(6., 4.2, -6.), true);
        assert!(cover.points[SIDE - 1].pos[1] < 4.02);
    }
    #[test]
    #[ignore = "requires a converted VF4 pack and a GPU"]
    fn castle_tracks_survive_skipped_draws() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
        let assets = crate::packs::game_root(&root, crate::packs::Game::Vf4);
        let renderer = Renderer::headless(320, 180)?;
        let args = ["--training", "--stage", "CAS", "--player", "LIO", "--opponent", "AKI"].map(String::from);
        let mut scene = Scene::load(&renderer, &assets, &args)?;
        let mut bursts = 0;
        for t in 0..100 {
            scene.step([Buttons { left: t < 44, right: (44..92).contains(&t), ..Buttons::default() }, Buttons::default()]);
            let snow = scene.snow.as_ref().context("snow")?;
            bursts += snow.powder.as_ref().context("powder")?.active.len();
        }
        let snow = scene.snow.as_mut().context("snow")?;
        let marked = snow.cover.points.iter().filter(|v| v.pos[1] < snow.cover.floor + 0.015).count();
        assert!(marked > 50, "only {marked} compressed cells");
        assert!(bursts > 0);
        assert_eq!(snow.flakes.len(), 1100);
        snow.update(&renderer, scene.camera.eye);
        assert!(!snow.cover.dirty);
        // Two different simultaneous sprays must stay on triangle boundaries.
        let powder = snow.powder.as_mut().context("powder")?;
        powder.active = vec![(snow.frame, Vec3::Y * 4., 0), (snow.frame, Vec3::Y * 4., 32)];
        powder.update(&renderer, snow.frame);
        let end = powder.frames[0].len() + powder.frames[32].len();
        assert!(powder.vertices[..end].iter().all(|v| v.pos[1] > 3.));
        assert!(powder.vertices[end..].iter().all(|v| v.pos == [0.; 3]));
        for _ in 0..32 {
            snow.advance();
        }
        assert_eq!(snow.meshes().count(), 2);
        assert!(Snow::load(&renderer, &assets, "ARE", 0.)?.is_none());
        let (arena, floor) = Arena::preview(&renderer, &assets, "CAS")?;
        let mut camera = Camera::new(Vec3::Z, Vec3::ZERO, 1.);
        arena.camera(&mut camera, [Vec3::ZERO; 2], floor);
        let (pair, _) = camera.cutaway.context("foreground cutaway")?;
        assert!(pair.iter().all(|p| snow.cover.points.iter().all(|v| v.pos[1] <= p.y)));
        assert_eq!(camera.shadow.context("shadow")?.floor, floor);
        Ok(())
    }
    #[test]
    fn falling_is_clocked_and_stays_above_the_ring() {
        let f = Flake { origin: Vec3::splat(3.), speed: 1., phase: 1., shape: [[0.; 2]; 3] };
        assert_eq!(f.at(1.), f.at(1.));
        assert!(f.at(1.).y < f.at(0.).y);
        assert!((0.0..8.).contains(&f.at(103.).y));
    }
}
