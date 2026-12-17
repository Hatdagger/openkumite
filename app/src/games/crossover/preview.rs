//! A single live arena behind the stage grid.
//! Do not load arenas that the player scrolls straight past.
use super::*;

enum Stage {
    Soul(Box<sc2::view::Preview>),
    Tekken(Box<Scene>),
    Virtua(Box<vf4front::Arena>),
    Doa(Box<cage::Arena>),
}
struct Backdrop {
    stage: Stage,
    center: Vec3,
    ticks: u64,
}

impl Backdrop {
    fn load(r: &Renderer, root: &Path, key: &str) -> Result<Self> {
        let id = Choice::parse(key)?;
        let dir = load::assets(root, id.title);
        let (stage, center) = match id.title {
            Title::Sc2 => {
                let n = id.name.parse()?;
                ensure!(kumite_game::soulcalibur2::STAGES.contains(&n), "invalid Soulcalibur II arena");
                (Stage::Soul(Box::new(sc2::view::Preview::load(&dir, r, n, true)?)), Vec3::ZERO)
            }
            Title::Tobal2 => (Stage::Tekken(Box::new(super::super::tobal2::frame::gpu::arena(r, &dir, id.name.parse()?)?)), Vec3::ZERO),
            Title::Ttt | Title::T4 => {
                let n = id.name.parse()?;
                let scene = load::load_scene(r, &dir, n);
                ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "missing arena geometry");
                let mut center = if id.title == Title::T4 { load::t4_spawn(&dir, n)?.map_or(Vec3::ZERO, |[a, b]| a.midpoint(b)) } else { Vec3::ZERO };
                if let Some(floor) = &scene.floor {
                    center.y = floor.under(center * 1000., 0.) / 1000.;
                }
                (Stage::Tekken(Box::new(scene)), center)
            }
            Title::Vf4 => {
                let (arena, floor) = vf4front::Arena::preview(r, &dir, &id.name)?;
                (Stage::Virtua(Box::new(arena)), Vec3::Y * floor)
            }
            Title::Doa2 => {
                let n = id.name.strip_prefix("stage").context("missing stage number")?.parse()?;
                let arena = Box::new(cage::Arena::preview(r, &dir, n)?);
                let floor = arena.preview_floor();
                (Stage::Doa(arena), Vec3::Y * floor)
            }
            _ => bail!("unsupported preview"),
        };
        Ok(Self { stage, center, ticks: 0 })
    }
}

fn orbit(center: Vec3, seconds: f32) -> (Camera, [Vec3; 2]) {
    let (s, c) = (0.29 + seconds * 0.16).sin_cos();
    let radius = 4.18 + 0.48 * (seconds * 0.32).cos();
    let elevation = 1.85 + 0.42 * (seconds * 0.48).sin();
    let eye = center + Vec3::new(s * radius, elevation, c * radius);
    let aim = center + Vec3::Y * (1.04 + (elevation - 1.85) * 0.42);
    let right = Vec3::new(c, 0., -s);
    (Camera::new(eye, aim, 45f32.to_radians()), [center - right, center + right])
}

pub(crate) struct Preview {
    key: String,
    since: Instant,
    scene: Option<Backdrop>,
    attempted: bool,
    elapsed: f64,
}
impl Preview {
    pub(crate) fn ready(&self, key: &str) -> bool {
        self.key == key && self.scene.is_some()
    }
    pub(crate) fn show(cache: &mut Option<Box<Self>>, r: &mut Renderer, ui: &mut dyn kumite_render::Overlay, root: &Path, key: &str, still: bool) -> Result<()> {
        if cache.as_ref().is_some_and(|p| p.key != key) {
            *cache = None;
        }
        let p = cache.get_or_insert_with(|| Box::new(Self { key: key.into(), since: Instant::now(), scene: None, attempted: false, elapsed: 0. }));
        if !p.attempted && p.since.elapsed().as_millis() >= 150 {
            p.attempted = true;
            match Backdrop::load(r, root, key) {
                Ok(scene) => p.scene = Some(scene),
                Err(e) => log::warn!("skipping preview for {key}: {e:#}"),
            }
            p.since = Instant::now();
        }
        let Some(scene) = &mut p.scene else {
            r.render_with(&Camera::new(Vec3::Z, Vec3::ZERO, 1.), &[], &[], &[], None, &[], Some(ui))?;
            return Ok(());
        };
        let now = Instant::now();
        if !still {
            p.elapsed += now.duration_since(p.since).as_secs_f64().min(0.10);
        }
        p.since = now;
        let (mut cam, pair) = orbit(scene.center, (p.elapsed % (std::f64::consts::TAU / 0.16)) as f32);
        let ticks = (p.elapsed * 60.) as u64;
        let (sky, statics) = match &mut scene.stage {
            Stage::Soul(s) => {
                cam.gamma = true;
                cam.clip = Some((0.1, 10000.));
                s.lighting(&mut cam, ticks as usize);
                (vec![], s.meshes())
            }
            Stage::Tekken(s) => {
                stage_view(&mut cam, s, pair, false);
                scene_lighting(&mut cam, s);
                cam.cutaway = Some((pair, 0.35));
                cam.cutaway_all = true;
                // Resolve debris visibility and camera-facing scenery even on
                // the first frame and when the user has turned off motion.
                s.eye = cam.eye;
                s.view_proj = cam.projection(r.aspect()) * cam.view();
                s.update_ghosts(&pair);
                s.frame = ticks;
                s.animate(r);
                (s.sky.iter().collect::<Vec<_>>(), s.statics.iter().collect::<Vec<_>>())
            }
            Stage::Doa(s) => {
                s.camera(&mut cam, pair, scene.center + Vec3::Y * 0.95);
                (vec![], s.meshes(r, &cam, ["", ""], None))
            }
            Stage::Virtua(s) => {
                for _ in scene.ticks..ticks {
                    s.preview_step();
                }
                s.camera(&mut cam, pair, scene.center.y);
                (vec![], s.preview_meshes(r, cam.eye, pair))
            }
        };
        scene.ticks = ticks;
        r.render_with(&cam, &sky, &statics, &[], None, &[], Some(ui))?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_moves_around_the_playable_floor_and_loops() {
        let center = Vec3::new(8., -3., -5.);
        let (start, _) = orbit(center, 0.);
        let (end, _) = orbit(center, std::f32::consts::TAU / 0.16);
        assert!(start.eye.abs_diff_eq(end.eye, 1e-4));
        let (next, anchors) = orbit(center, 3.);
        assert!(next.eye.distance(start.eye) > 1.);
        assert!(next.eye.y > center.y + 1.);
        assert!(anchors[0].midpoint(anchors[1]).abs_diff_eq(center, 1e-4));
    }
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs installed arenas and a GPU"]
fn orbit_installed_arenas() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let menu = menu(&root);
    ensure!(!menu.stages.is_empty(), "no stages");
    let mut r = Renderer::headless(384, 216)?;
    let mut ui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
    let dir = std::env::var_os("OK_PICKER_SHOTS").map(|path| PathBuf::from(path).join("orbit"));
    if let Some(path) = &dir {
        std::fs::create_dir_all(path)?;
    }
    let mut failed = vec![];
    for (i, (_, key)) in menu.stages.iter().enumerate() {
        let mut cache = Some(Box::new(Preview { key: key.clone(), since: Instant::now() - std::time::Duration::from_secs(1), scene: None, attempted: false, elapsed: 0. }));
        let mut first = None;
        for angle in 0..4 {
            cache.as_mut().context("lost preview")?.elapsed = f64::from(angle) * std::f64::consts::FRAC_PI_2 / 0.16;
            let mut frame = ui.run(None, r.size(), |_| {});
            Preview::show(&mut cache, &mut r, &mut frame, &root, key, true)?;
            drop(frame);
            if !cache.as_ref().is_some_and(|p| p.ready(key)) {
                failed.push(key);
                break;
            }
            let pixels = r.capture()?;
            if let Some(path) = &dir {
                crate::write_png(&path.join(format!("{i:02}-{angle}.png")), &pixels)?;
            }
            if Some(&pixels.rgba) == first.as_ref() {
                failed.push(key);
                break;
            }
            if angle == 0 {
                first = Some(pixels.rgba);
            }
        }
    }
    println!("Orbit tested on {} arenas", menu.stages.len());
    ensure!(failed.is_empty(), "missing or static previews {failed:?}");
    Ok(())
}
