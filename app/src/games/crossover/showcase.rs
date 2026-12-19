//! The select screen's fighters in 3D, behind the two portrait boxes: each holds the first frame of its victory pose
//! while its player browses, and plays the pose through to its last frame once they are ready. Hair, cloth and
//! chains keep moving on the held frame where the body simulates them (Tag, Dead or Alive 2).
//! A pick loads after the cursor rests on it, like the arena preview; one that cannot load leaves the portraits.
use super::load::Loader;
use super::*;
use kumite_game::crossover::registry::Choice;

/// Rest on a fighter this long before loading it.
const SETTLE_MS: u128 = 250;
/// The height a portrait box shows, in metres: a fighter with room for raised arms and weapons.
const TALL: f32 = 2.6;
/// A pose that holds itself (`u32::MAX` steps) still stops stepping after this many.
const LONGEST: u32 = 600;

pub(crate) struct Showcase {
    keys: [String; 2],
    game: Match,
    bodies: [Body; 2],
    sway: [tekken::Cloth; 2],
    /// Steps of each pose left to play once its player is ready, and the pose's whole length.
    left: [u32; 2],
    motion: [u32; 2],
    ready: [bool; 2],
    /// A pick waiting to settle: its key and when it was seen.
    pending: [Option<(String, Instant)>; 2],
    since: Instant,
    lag: f64,
    tick: u64,
    /// Body steps are reset after a new pose.
    fresh: [bool; 2],
    /// Where each pose's skeleton stood on its first frame (x, z): a pose that walks is drawn back onto it.
    anchor: [Option<Vec3>; 2],
}

/// Where the two portrait boxes are, as fractions of the screen: (centre x, centre y, height).
pub(crate) type Boxes = [[f32; 3]; 2];

fn camera(boxes: &Boxes, aspect: f32) -> (Camera, [f32; 2]) {
    const FOV: f32 = 30.0;
    let half = (FOV.to_radians() * 0.5).tan();
    let share = boxes[0][2].max(0.05);
    // the box's height shows the fighter with a margin; at distance d the screen shows 2 d tan(fov/2)
    let seen = TALL / share;
    let distance = seen / (2.0 * half);
    let ndc = |b: &[f32; 3]| (b[0] * 2.0 - 1.0, 1.0 - b[1] * 2.0);
    let (_, y) = ndc(&boxes[0]);
    let eye_y = 0.98 - y * seen * 0.5;
    let x = boxes.map(|b| ndc(&b).0 * seen * 0.5 * aspect);
    let eye = Vec3::new(0.0, eye_y, distance);
    (Camera::new(eye, Vec3::new(0.0, eye_y, 0.0), FOV.to_radians()), x)
}

impl Showcase {
    /// Whether `seat`'s fighter is on screen (its portrait box can let it show through).
    pub(crate) fn shows(&self, seat: usize, key: &str) -> bool {
        seat < 2 && self.keys[seat] == key
    }

    fn load(r: &Renderer, root: &Path, keys: [&str; 2], spots: [f32; 2]) -> Result<Self> {
        let loader = Loader { root, renderer: r, vf_stage: None, floor: None, hardest: false, floor_y: 0.0, br3: keys.iter().any(|k| k.starts_with("br3:")), cage: false, audio: false };
        let load = |k: &str| -> Result<(Fighter, Body)> {
            let (f, body, _) = loader.player(&Choice::parse(k)?, false)?;
            Ok((f, body))
        };
        let (a, ba) = load(keys[0])?;
        let (b, bb) = load(keys[1])?;
        let mut game = Match::new([a, b], None, false);
        game.spawn = spots.map(|x| Vec3::new(x, 0.0, 0.0));
        let mut s = Self {
            keys: keys.map(String::from),
            game,
            bodies: [ba, bb],
            sway: Default::default(),
            left: [0; 2],
            motion: [0; 2],
            ready: [false; 2],
            pending: [None, None],
            since: Instant::now(),
            lag: 0.0,
            tick: 0,
            fresh: [true; 2],
            anchor: [None; 2],
        };
        for i in 0..2 {
            s.pose(i);
        }
        Ok(s)
    }

    /// Back to the first frame of `seat`'s victory pose.
    fn pose(&mut self, seat: usize) {
        self.anchor[seat] = None;
        let n = self.game.showcase_pose(seat);
        self.motion[seat] = n.min(LONGEST);
        self.left[seat] = 0;
        self.ready[seat] = false;
        self.fresh[seat] = true;
        // (some games only place their pose on its first step)
        self.game.showcase_step(seat);
    }

    fn replace(&mut self, r: &Renderer, root: &Path, seat: usize, key: &str) -> Result<()> {
        let loader = Loader { root, renderer: r, vf_stage: None, floor: None, hardest: false, floor_y: 0.0, br3: key.starts_with("br3:"), cage: false, audio: false };
        let (f, body, _) = loader.player(&Choice::parse(key)?, false)?;
        self.game.showcase_replace(seat, f);
        self.bodies[seat] = body;
        self.sway[seat] = Default::default();
        self.keys[seat] = key.into();
        self.pose(seat);
        Ok(())
    }

    /// Draw the two picks behind the select screen's `ui`. `locked`: each player is ready. A failure leaves `cache`
    /// empty and the screen black behind the portraits, which then show the games' own pictures.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        cache: &mut Option<Box<Self>>,
        failed: &mut Vec<String>,
        r: &mut Renderer,
        ui: &mut dyn kumite_render::Overlay,
        root: &Path,
        keys: [&str; 2],
        locked: [bool; 2],
        boxes: &Boxes,
        still: bool,
    ) -> Result<()> {
        let blank = |r: &mut Renderer, ui: &mut dyn kumite_render::Overlay| r.render_with(&Camera::new(Vec3::Z, Vec3::ZERO, 1.), &[], &[], &[], None, &[], Some(ui)).map(|_| ());
        let (cam, spots) = camera(boxes, r.aspect());
        if keys.iter().any(|k| failed.iter().any(|f| f == k)) {
            *cache = None;
            return blank(r, ui);
        }
        if cache.is_none() {
            match Self::load(r, root, keys, spots) {
                Ok(s) => *cache = Some(Box::new(s)),
                Err(e) => {
                    log::warn!("no select screen fighters for {keys:?}: {e:#}");
                    // (remember which pick failed; both, when the pair fails together)
                    for k in keys {
                        if Choice::parse(k).is_err() || Self::load_one(r, root, k).is_err() {
                            failed.push(k.into());
                        }
                    }
                    if !keys.iter().any(|k| failed.iter().any(|f| f == k)) {
                        failed.extend(keys.map(String::from));
                    }
                    return blank(r, ui);
                }
            }
        }
        let Some(s) = cache.as_deref_mut() else { return blank(r, ui) };
        for i in 0..2 {
            if s.keys[i] == keys[i] {
                s.pending[i] = None;
                continue;
            }
            let at = match &s.pending[i] {
                Some((k, at)) if k == keys[i] => *at,
                _ => {
                    s.pending[i] = Some((keys[i].into(), Instant::now()));
                    continue;
                }
            };
            if at.elapsed().as_millis() >= SETTLE_MS {
                s.pending[i] = None;
                if let Err(e) = s.replace(r, root, i, keys[i]) {
                    log::warn!("no select screen fighter for {}: {e:#}", keys[i]);
                    failed.push(keys[i].into());
                    *cache = None;
                    return blank(r, ui);
                }
            }
        }
        // 60 steps a second, as the match runs
        let now = Instant::now();
        if !still {
            s.lag = (s.lag + now.duration_since(s.since).as_secs_f64()).min(0.1);
        }
        s.since = now;
        while s.lag >= 1.0 / 60.0 {
            s.lag -= 1.0 / 60.0;
            s.tick += 1;
            for i in 0..2 {
                if locked[i] && !s.ready[i] {
                    s.ready[i] = true;
                    s.left[i] = s.motion[i];
                } else if !locked[i] && s.ready[i] {
                    s.pose(i);
                }
                if s.left[i] > 0 {
                    s.game.showcase_step(i);
                    s.left[i] -= 1;
                }
            }
        }
        s.draw(r, ui, cam)
    }

    fn load_one(r: &Renderer, root: &Path, key: &str) -> Result<()> {
        let loader = Loader { root, renderer: r, vf_stage: None, floor: None, hardest: false, floor_y: 0.0, br3: key.starts_with("br3:"), cage: false, audio: false };
        loader.player(&Choice::parse(key)?, false).map(|_| ())
    }

    fn draw(&mut self, r: &mut Renderer, ui: &mut dyn kumite_render::Overlay, cam: Camera) -> Result<()> {
        let mut poses = [0, 1].map(|i| self.game.showcase_world_pose(i));
        // Some victories travel (Zack runs off): keep each fighter in its own box.
        for (pose, anchor) in poses.iter_mut().zip(&mut self.anchor) {
            if let Some(at) = centre(pose) {
                let shift = anchor.get_or_insert(at).with_y(0.0) - at.with_y(0.0);
                pin(pose, shift);
            }
        }
        for (i, body) in self.bodies.iter_mut().enumerate() {
            match (body, &self.game.fighters[i]) {
                (Body::Soul(b), Fighter::Soul(guest)) => b.prepare_guest(r, guest, Some(&poses[i]))?,
                (Body::Doa(b), Fighter::Doa(d, _)) => b.step(d, Some(&poses[i]), std::mem::take(&mut self.fresh[i])),
                _ => {}
            }
        }
        let mut souls = Vec::new();
        let mut models = Vec::new();
        for (i, body) in self.bodies.iter().enumerate() {
            let paired = Some(&poses[i][..]);
            match (body, &self.game.fighters[i]) {
                (Body::Doa(b), Fighter::Doa(d, _)) => models.extend(b.draw(r, d, paired, cam.light.as_ref())),
                (Body::Soul(b), Fighter::Soul(_)) => b.meshes(&mut souls),
                (Body::Tobal(m), Fighter::Tobal(_)) | (Body::Soul1(m), Fighter::Soul1(_)) => {
                    let skin = match &self.game.fighters[i] {
                        Fighter::Soul1(f) => f.fighter.rig.skin(&poses[i]),
                        _ => poses[i].clone(),
                    };
                    r.update_bones(m, &skin);
                    models.push(&**m);
                }
                (Body::Psx(b), Fighter::Psx(f)) => models.extend(b.draw(r, f, paired)),
                (Body::Beast(b), Fighter::BloodyRoar(f)) => models.extend(b.draw(r, f, paired)),
                (Body::Virtua(b), Fighter::Virtua(v)) => models.extend(b.draw(r, &v.setup, &v.fight, paired)?),
                (Body::Tekken(model), f) => {
                    let character = match f {
                        Fighter::Tekken(_, t) => &t.bodies[0].character,
                        Fighter::Tekken4(t) => &*t.characters[0],
                        _ => bail!("missing Tekken controller"),
                    };
                    let mut pose = poses[i].clone();
                    if matches!(f, Fighter::Tekken(Title::Ttt, _)) && !character.cloth.is_empty() {
                        self.sway[i].apply(character, self.tick, glam::Mat4::IDENTITY, &mut pose, &[]);
                    }
                    r.update_bones(model, &character.skin_matrices(&pose, glam::Mat4::IDENTITY));
                    models.push(&**model);
                }
                _ => bail!("body does not match its fighter"),
            }
        }
        r.render_with(&cam, &[], &souls, &models, None, &[], Some(ui))?;
        Ok(())
    }
}

/// The middle of a pose's placed bones (hidden ones, of zero scale, left out).
fn centre(pose: &[glam::Mat4]) -> Option<Vec3> {
    let placed: Vec<Vec3> = pose.iter().filter(|m| m.x_axis != glam::Vec4::ZERO).map(|m| m.w_axis.truncate()).collect();
    (!placed.is_empty()).then(|| placed.iter().sum::<Vec3>() / placed.len() as f32)
}
/// Move a pose's placed bones by `shift`.
fn pin(pose: &mut [glam::Mat4], shift: Vec3) {
    for m in pose.iter_mut().filter(|m| m.x_axis != glam::Vec4::ZERO) {
        *m = glam::Mat4::from_translation(shift) * *m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_travelling_pose_is_drawn_back_on_its_first_spot() {
        let at = |x: f32, z: f32| vec![glam::Mat4::from_translation(Vec3::new(x, 1.0, z)), glam::Mat4::from_translation(Vec3::new(x, 0.2, z + 0.1)), glam::Mat4::ZERO];
        let start = centre(&at(-0.8, 0.0)).unwrap();
        let mut ran = at(1.5, 0.4);
        let now = centre(&ran).unwrap();
        pin(&mut ran, start.with_y(0.0) - now.with_y(0.0));
        let back = centre(&ran).unwrap();
        assert!((back - start).length() < 1e-5, "{back} {start}");
        // (heights stay: a jump still jumps) and hidden bones stay hidden
        assert!((ran[0].w_axis.y - 1.0).abs() < 1e-6 && ran[2] == glam::Mat4::ZERO);
    }
    #[test]
    fn camera_puts_each_fighter_in_its_box() {
        let boxes = [[0.35, 0.5, 0.82], [0.65, 0.5, 0.82]];
        let aspect = 16.0 / 9.0;
        let (cam, spots) = camera(&boxes, aspect);
        let clip = cam.projection(aspect) * cam.view();
        for (b, x) in boxes.iter().zip(spots) {
            // the fighter's middle lands on its box's centre
            let p = clip.project_point3(Vec3::new(x, 0.98, 0.0));
            assert!((p.x - (b[0] * 2.0 - 1.0)).abs() < 0.02, "{p} {b:?}");
            assert!((p.y - (1.0 - b[1] * 2.0)).abs() < 0.02, "{p} {b:?}");
            // and a TALL column fills the box's height
            let top = clip.project_point3(Vec3::new(x, 0.98 + TALL * 0.5, 0.0));
            assert!(((top.y - p.y) - b[2]).abs() < 0.02, "{top} {p}");
        }
        assert!(spots[0] < 0.0 && spots[1] > 0.0);
    }
}

/// Screenshots of two picks: the held first frame, then the pose played to its end. Needs a GPU and a converted
/// pack in OPENKUMITE_ASSETS (`OK_SHOWCASE`: the two keys, comma separated; `OK_PICKER_SHOTS`: where the PNGs go).
#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs converted packs and a GPU"]
fn showcase_shots() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let keys = std::env::var("OK_SHOWCASE").unwrap_or_else(|_| "sc1:1:1,sc1:2:1".into());
    let keys: Vec<&str> = keys.split(',').collect();
    let dir = PathBuf::from(std::env::var_os("OK_PICKER_SHOTS").unwrap_or_else(|| "target/showcase".into()));
    std::fs::create_dir_all(&dir)?;
    let mut r = Renderer::headless(1440, 900)?;
    let mut ui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
    let boxes = [[0.35, 0.5, 0.82], [0.65, 0.5, 0.82]];
    let mut cache = None;
    let mut failed = vec![];
    for (name, locked, frames) in [("held", [false, false], 3), ("played", [true, true], 400)] {
        for _ in 0..frames {
            let mut frame = ui.run(None, r.size(), |_| {});
            if let Some(s) = cache.as_deref_mut() {
                // (faster than the wall clock: a step a frame)
                let s: &mut Showcase = s;
                s.lag = 1.0 / 60.0;
                s.since = Instant::now();
            }
            Showcase::show(&mut cache, &mut failed, &mut r, &mut frame, &root, [keys[0], keys[1]], locked, &boxes, false)?;
        }
        anyhow::ensure!(cache.is_some(), "no showcase: {failed:?}");
        crate::write_png(&dir.join(format!("{name}.png")), &r.capture()?)?;
    }
    Ok(())
}
