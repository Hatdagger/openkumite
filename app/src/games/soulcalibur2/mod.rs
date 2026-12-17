//! Soulcalibur II joins the same native shell as Tobal 2.
mod effects;
mod hair;
mod hud;
mod light;
mod portrait;
mod view;
use super::native::{Host, Runtime};
use crate::menu::Key;
use anyhow::{Context, Result};
use kumite_game::soulcalibur2::{data, Fight, STAGES};
use kumite_render::{Camera, Renderer};
use ok_soulcalibur2_converter::{archive::sections, audio};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use winit::{event::KeyEvent, keyboard::KeyCode};

pub(crate) type Play = Host<Game>;
#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Title,
    Mode,
    Roster,
    Arena,
    Fight,
}
const MODES: [&str; 4] = ["ARCADE", "VERSUS", "PRACTICE", "WATCH"];
pub(crate) struct Game {
    graphics: Option<(kumite_render::RenderSettings, bool)>,
    polished: bool,
    root: PathBuf,
    names: Vec<String>,
    screen: Screen,
    mode: usize,
    picks: [usize; 2],
    outfits: [usize; 2],
    ready: [bool; 2],
    stage: usize,
    fight: Option<Fight>,
    scene: Option<view::Scene>,
    preview: Option<view::Preview>,
    art: hud::Art,
    paused: bool,
    tick: usize,
    ladder: usize,
    sounds: Vec<Arc<[f32]>>,
    cue: Option<usize>,
    track: Option<usize>,
}
// The first eight slots are full-detail costumes. The next eight contain
// their low-detail counterparts, which do not belong in the picker.
fn costume_count(root: &Path, fighter: usize) -> usize {
    let base = ok_soulcalibur2_converter::fighter_slot(fighter);
    (1..8).find(|i| !kumite_fs::exists(&root.join(format!("olk/4-{}.bin", base + i)))).unwrap_or(8)
}

impl Game {
    fn new(root: &Path, args: &[String]) -> Result<Self> {
        let names = data::roster(root)?;
        let opt = |key: &str| args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str());
        let mut picks = [0, 2];
        for (i, key) in ["--p1", "--p2"].into_iter().enumerate() {
            if let Some(name) = opt(key) {
                picks[i] = names.iter().position(|s| s.eq_ignore_ascii_case(name)).context("unknown Soulcalibur II fighter")?;
            }
        }
        let mut outfits = [0; 2];
        for (seat, flag) in ["--p1-costume", "--p2-costume"].iter().enumerate() {
            let count = costume_count(root, picks[seat]);
            let selected = opt(flag).map(str::parse::<usize>).transpose()?.unwrap_or((seat + 1).min(count));
            anyhow::ensure!((1..=count).contains(&selected), "expected costume 1 to {count} for {}", names[picks[seat]]);
            outfits[seat] = selected - 1;
        }
        let stage = if let Some(v) = opt("--arena") {
            let id = v.parse::<usize>()?;
            STAGES.iter().position(|s| *s == id).context("unknown stage record")?
        } else {
            0
        };
        let flag = |k: &str| args.iter().any(|s| s == k);
        let screen = if flag("--select") {
            Screen::Roster
        } else if flag("--stages") {
            Screen::Arena
        } else if flag("--fight") {
            Screen::Fight
        } else {
            Screen::Title
        };
        let mode = if flag("--vs") {
            1
        } else if flag("--practice") {
            2
        } else if flag("--watch") {
            3
        } else {
            0
        };
        let graphics = crate::graphics::Graphics::default().with_args(|k| opt(k).map(str::to_owned), flag)?.render();
        let automatic = opt("--aa").is_none() && opt("--look").is_none();
        Ok(Self {
            root: root.to_owned(),
            graphics: Some((graphics, automatic)),
            polished: opt("--look") != Some("original"),
            names,
            screen,
            mode,
            picks,
            outfits,
            ready: [false; 2],
            stage,
            fight: None,
            scene: None,
            preview: None,
            art: hud::Art::default(),
            paused: false,
            tick: 0,
            ladder: 0,
            sounds: Vec::new(),
            cue: None,
            track: None,
        })
    }
    fn stage_model(&mut self, r: &Renderer) -> Result<()> {
        let id = STAGES[self.stage];
        if self.preview.as_ref().is_none_or(|p| p.id != id) {
            self.preview = Some(view::Preview::load(&self.root, r, id, self.polished)?);
        }
        Ok(())
    }
    fn start(&mut self, r: &Renderer) -> Result<()> {
        let mut fight = Fight::on_stage(&self.root, self.picks, STAGES[self.stage])?;
        fight.training = self.mode == 2;
        self.stage_model(r)?;
        let scene = view::Scene::load(&self.root, r, self.preview.take().context("missing stage")?, &fight, self.outfits)?;
        self.fight = Some(fight);
        self.scene = Some(scene);
        self.screen = Screen::Fight;
        self.paused = false;
        Ok(())
    }
    fn leave(&mut self) {
        self.scene = None;
        self.fight = None;
        self.paused = false;
        self.ready = [false; 2];
        self.screen = Screen::Roster;
        self.ladder = 0;
    }
    fn pick(&mut self, seat: usize, fighter: usize) {
        if self.picks[seat] != fighter {
            self.picks[seat] = fighter;
            self.outfits[seat] = seat.min(costume_count(&self.root, fighter) - 1);
        }
    }
    fn choose(&mut self, side: usize, key: Key) -> bool {
        let confirm = matches!(key, Key::Start | Key::Button(0..=2));
        let back = matches!(key, Key::Back | Key::Button(3));
        let advance = |i: usize, n: usize, vertical: usize| match key {
            Key::Left => (i + n - 1) % n,
            Key::Right => (i + 1) % n,
            Key::Up => (i + n - vertical) % n,
            Key::Down => (i + vertical) % n,
            _ => i,
        };
        let s = side.min(1);
        match self.screen {
            Screen::Title => {
                if confirm {
                    self.screen = Screen::Mode
                }
            }
            Screen::Mode => {
                self.mode = advance(self.mode, MODES.len(), 1);
                if confirm {
                    self.ready = [false; 2];
                    self.screen = Screen::Roster
                }
                if back {
                    self.screen = Screen::Title
                }
            }
            Screen::Roster => {
                let seat = if self.mode == 1 { s } else { usize::from(self.ready[0]) };
                if back {
                    if self.ready[seat] {
                        self.ready[seat] = false
                    } else if self.ready[0] && self.mode != 1 {
                        self.ready[0] = false
                    } else {
                        self.screen = Screen::Mode;
                        self.ready = [false; 2]
                    }
                } else if !self.ready[seat] {
                    if key == Key::Button(0) {
                        self.outfits[seat] = (self.outfits[seat] + 1) % costume_count(&self.root, self.picks[seat]);
                        return false;
                    }
                    self.pick(seat, advance(self.picks[seat], self.names.len(), 6));
                    if confirm {
                        self.ready[seat] = true;
                        if self.mode == 0 {
                            self.pick(1, (self.picks[0] + 2) % self.names.len());
                            self.ready[1] = true;
                        }
                        if self.ready == [true; 2] {
                            self.screen = Screen::Arena
                        }
                    }
                }
            }
            Screen::Arena => {
                self.stage = advance(self.stage, STAGES.len(), 1);
                if back {
                    self.ready = [false; 2];
                    self.screen = Screen::Roster
                }
                if confirm {
                    return true;
                }
            }
            Screen::Fight => {
                if key == Key::Back {
                    self.leave()
                } else if let Some(fight) = &self.fight
                    && fight.wins.contains(&2)
                {
                    if confirm && fight.finished > 20 {
                        if self.mode == 0 && fight.wins[0] == 2 && self.ladder < 7 {
                            self.ladder += 1;
                            self.pick(1, (self.picks[1] + 1) % self.names.len());
                            self.stage = (self.stage + 1) % STAGES.len();
                            return true;
                        }
                        self.leave();
                    }
                } else if key == Key::Start {
                    self.paused = !self.paused
                }
            }
        }
        false
    }
    fn draw(&mut self, r: &mut Renderer, layer: &mut crate::debug::EguiLayer, win: Option<&winit::window::Window>, _pads: &crate::gamepad::Gamepads) -> Result<()> {
        if let Some((mut graphics, automatic)) = self.graphics.take() {
            if automatic {
                let [w, h] = r.size();
                let gpu = crate::graphics::Gpu::of(r.device_type());
                graphics.msaa = if !cfg!(any(target_os = "android", target_arch = "wasm32")) && w.saturating_mul(h) <= 1920 * 1080 && gpu != crate::graphics::Gpu::Software {
                    4
                } else {
                    gpu.enhanced().msaa.max(1)
                };
            }
            r.set_settings(graphics);
        }
        if self.screen == Screen::Fight && self.fight.is_none() {
            self.start(r)?
        }
        if self.screen == Screen::Arena {
            self.stage_model(r)?;
        } else {
            self.preview = None;
        }
        let size = r.size();
        let mut painted = Ok(());
        let camera = if let (Some(fight), Some(scene)) = (&self.fight, &mut self.scene) { Some(scene.prepare(r, fight)?) } else { None };
        let mut overlay = layer.run(win, size, |ctx| {
            painted = hud::paint(self, ctx);
            #[cfg(target_os = "android")]
            super::mobile::draw(_pads, ctx, size);
        });
        painted?;
        if let (Some(camera), Some(scene)) = (camera, &self.scene) {
            scene.draw(r, &camera, &mut overlay)
        } else if let Some(arena) = &self.preview {
            arena.draw(r, self.tick, &mut overlay)
        } else {
            r.render_with(&Camera::new(glam::Vec3::Z, glam::Vec3::ZERO, 0.66), &[], &[], &[], None, &[], Some(&mut overlay))?;
            Ok(())
        }
    }
}
// The stage records and S BGM banks are arranged in families. The music
// selection within a family is provisional until the event tables are mapped.
fn battle_music(stage: usize) -> usize {
    match stage {
        20..=146 => 27 + (stage - 20) / 14,
        160 => 37,
        174 | 181 => 41,
        194 | 201 => 42,
        214..=235 => 43,
        246..=316 => 44 + ((stage - 246) / 7) % 6,
        328..=398 => 50 + ((stage - 328) / 7) % 5,
        _ => 55,
    }
}
fn music(root: &Path, id: usize, player: &mut kumite_audio::Audio) -> Result<()> {
    let path = root.join(format!("bgm/{id}.adx"));
    let data = kumite_fs::read(&path)?;
    let mut pcm = audio::adx(&data)?;
    let mut track = kumite_assets::sound::Track::plain(&path, true);
    track.gain = 0.65;
    // CRI ADX version 3 stores the loop as sample frames, before encoder padding.
    if let Some(header) = data.get(..40)
        && header[18] == 3
        && header[24..28] == [0, 0, 0, 1]
    {
        let begin = u32::from_be_bytes(header[28..32].try_into()?) as usize;
        let end = u32::from_be_bytes(header[36..40].try_into()?) as usize;
        if begin < end && end <= pcm.samples.len() / 2 {
            track.loop_at = begin as f64 / pcm.rate as f64;
            pcm.samples.truncate(end * 2);
        }
    }
    player.music_pcm(&track, pcm.rate, pcm.samples.into_iter().map(|v| v as f32 / 32768.).collect());
    Ok(())
}
fn cues(root: &Path) -> Result<Vec<Arc<[f32]>>> {
    let mut out = Vec::new();
    let bytes = data::record(root, 4, 46)?;
    for i in [2, 12] {
        let Some(&b) = sections(&bytes).get(i) else { continue };
        for sample in audio::samples(b)? {
            if sample.bytes.len() < 700 || sample.bytes.len() > 8192 {
                continue;
            }
            let pcm = sample.decode()?;
            let count = pcm.samples.len() * 48000 / pcm.rate as usize;
            let stereo: Vec<f32> = (0..count).flat_map(|j| [pcm.samples[j * pcm.rate as usize / 48000] as f32 / 48000.; 2]).collect();
            out.push(Arc::from(stereo));
            if out.len() == 4 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
impl Play {
    pub fn new(root: &Path, args: &[String]) -> Result<Self> {
        let mut game = Game::new(root, args)?;
        game.sounds = cues(root)?;
        Ok(Host::create(game, crate::save::Records::load(&[], &[]).controls))
    }
}
impl Runtime for Play {
    const TITLE: &'static str = "OpenKumite · Soulcalibur II";
    fn prepare(&mut self) {}
    fn blur(&mut self) {
        if self.game.screen == Screen::Fight {
            self.game.paused = true
        }
    }
    fn pressed(&mut self, c: KeyCode, _event: KeyEvent) {
        if let Some((side, key)) = self.controls.menu_key(c)
            && (self.game.screen != Screen::Fight || matches!(key, Key::Start | Key::Back) || self.game.fight.as_ref().is_some_and(|f| f.wins.contains(&2)))
        {
            self.command(side, key);
            return;
        }
        self.held.insert(c);
        self.tapped.insert(c);
    }
    fn command(&mut self, side: usize, key: Key) {
        if side > 1 {
            return;
        }
        if self.game.screen == Screen::Title && key == Key::Back {
            self.game_data = true;
            return;
        }
        if self.game.screen != Screen::Fight {
            self.game.cue = Some(0);
        }
        if self.game.choose(side, key) {
            self.held.clear();
            self.tapped.clear();
            if let Some(r) = &self.renderer
                && let Err(e) = self.game.start(r)
            {
                self.game_data = true;
                self.message = Some(format!("Soulcalibur II could not start. {e:#}"));
            }
        }
    }
    fn redraw(&mut self) -> Result<()> {
        if let Some(player) = &mut self.audio
            && player.ready_for_music()
        {
            let id = match self.game.screen {
                Screen::Title | Screen::Mode => 1,
                Screen::Roster | Screen::Arena => 2,
                Screen::Fight => battle_music(STAGES[self.game.stage]),
            };
            if self.game.track != Some(id) {
                self.game.track = Some(id);
                player.music(None);
                if let Err(e) = music(&self.game.root, id, player) {
                    log::warn!("Soulcalibur II music {id} unavailable: {e:#}");
                }
                self.clock = web_time::Instant::now();
            }
            player.duck(self.game.paused);
        }

        let now = web_time::Instant::now();
        let dt = Duration::from_secs_f64(1. / 60.);
        self.elapsed += (now - self.clock).min(dt * 6);
        self.clock = now;
        while self.elapsed >= dt {
            self.elapsed -= dt;
            self.game.tick = self.game.tick.wrapping_add(1);
            if let Some(fight) = &mut self.game.fight
                && !self.game.paused
            {
                let keys = self.controls.keyboard_pads(self.game.mode == 1, |k| self.held.contains(&k) || self.tapped.contains(&k));
                let pads = self.pads.frame_pads(&self.controls);
                let mut input = std::array::from_fn(|i| pads[i].map_or(keys[i], |p| crate::controls::merge(p, keys[i])));
                if self.game.mode == 3 {
                    input[0] = fight.cpu(0)
                }
                if self.game.mode == 0 || self.game.mode == 3 {
                    input[1] = fight.cpu(1)
                }
                fight.step(input);
                // One sound per contact tick. A trade must not replay on every
                // frame of the round-end hold.
                if let Some(cue) = fight.impacts.iter().flatten().filter(|hit| hit.age == 0).map(|hit| if hit.guarded { 2 } else { 1 }).min() {
                    self.game.cue = Some(cue);
                }
            }
            self.tapped.clear();
            if let Some(i) = self.game.cue.take()
                && let Some(sound) = self.game.sounds.get(i)
                && let Some(audio) = &mut self.audio
            {
                audio.pcm(sound);
            }
        }
        if let (Some(r), Some(layer)) = (&mut self.renderer, &mut self.layer) {
            self.game.draw(r, layer, self.window.as_deref(), &self.pads)?;
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn headless(root: &Path, args: &[String]) -> Result<()> {
    let arg = |key: &str| args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str());
    let n = arg("--frames").unwrap_or("0").parse::<usize>()?;
    anyhow::ensure!(n <= 3_600_000, "frame limit");
    let mut game = Game::new(root, args)?;
    if !args.iter().any(|s| matches!(s.as_str(), "--select" | "--title" | "--stages")) {
        let mut f = Fight::on_stage(root, game.picks, STAGES[game.stage])?;
        f.training = game.mode == 2;
        if let Some(distance) = arg("--distance") {
            f.practice_distance(distance.parse()?)?;
        }
        let guard = f.training && args.iter().any(|s| s == "--guard");
        if let Some(attack) = arg("--attack") {
            let i = attack.parse::<usize>()?;
            anyhow::ensure!(i < f.actors[0].style.strikes.len(), "unknown move");
            f.actors[0].action = kumite_game::soulcalibur2::Action::Strike(i);
        }
        let throw = match arg("--throw") {
            Some("a") if f.training => 9,
            Some("b") if f.training => 10,
            None => 0,
            Some(_) => anyhow::bail!("--throw expects a or b in Practice"),
        };
        for frame in 0..n {
            let mut input = if game.mode == 3 { [f.cpu(0), f.cpu(1)] } else { Default::default() };
            if frame == 0 && throw != 0 {
                input[0].buttons = throw;
            }
            if guard {
                input[1].buttons = 8;
            }
            f.step(input);
        }
        eprintln!("Soulcalibur II · {n} frames · HP {} / {} · wins {:?}", f.actors[0].life, f.actors[1].life, f.wins);
        game.screen = Screen::Fight;
        game.fight = Some(f)
    }
    if let Some(path) = arg("--shot") {
        let mut r = Renderer::headless(1280, 720)?;
        if let Some(f) = &game.fight {
            game.scene = Some(view::Scene::load(root, &r, view::Preview::load(root, &r, STAGES[game.stage], game.polished)?, f, game.outfits)?);
        }
        let mut layer = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        game.draw(&mut r, &mut layer, None, &crate::gamepad::Gamepads::new())?;
        crate::write_png(Path::new(path), &r.capture()?)?;
    }
    Ok(())
}
