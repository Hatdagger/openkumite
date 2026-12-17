//! Tobal 2 standalone match, sharing the launcher, renderer and pad layouts.
mod art;
mod backdrop;
mod menu;
mod party;
mod session;
use menu::{Action, Menu, Mode, Screen};
pub(crate) mod frame;
mod hud;
mod raster;
mod view;
use super::native::{Host, Runtime};
use crate::menu::Key;
use anyhow::Result;
use kumite_game::tobal2::fight::Fight;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use view::Scene;
use winit::{event::KeyEvent, keyboard::KeyCode};
#[cfg(not(target_arch = "wasm32"))]
use {crate::debug::EguiLayer, kumite_render::Renderer};
pub(crate) type Play = Host<Tobal>;
pub(crate) struct Tobal {
    root: PathBuf,
    scene: Option<Scene>,
    fight: Fight,
    party: Option<Box<party::Party>>,
    signal: String,
    menu: Menu,
    round: session::Round,
    records: crate::save::Records,
    tick: u32,
    paused: bool,
    countdown: u8,
    impacts: [Arc<[f32]>; 2],
    stereo: [[Arc<[f32]>; 2]; 2],
}
// Temporary impact cues until the original sound bank events are mapped.
// The mixer accepts interleaved stereo at 48 kHz on all hosts.
fn impact(block: bool) -> Arc<[f32]> {
    let mut phase = 0.0;
    let mut noise = 234515_u32;
    (0..7680)
        .flat_map(|i| {
            let t = i as f32 / 48000.;
            let pitch = if block { 530. } else { 83. };
            phase += std::f32::consts::TAU * (pitch + 191. * (-51. * t).exp()) / 48000.;
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let transient = (noise as i32 as f32 / i32::MAX as f32) * (-56. * t).exp();
            let tone = phase.sin() * (-36. * t).exp();
            [0.26 * transient + 0.22 * tone; 2]
        })
        .collect()
}
impl Play {
    pub fn new(root: &Path, args: &[String]) -> Result<Self> {
        let mut records = crate::save::Records::load_tobal2();
        let mut menu = Menu::new(args.iter().any(|s| s == "--vs"));
        menu.roster = kumite_game::tobal2::fight::catalog(root)?;
        menu.adventure = menu::adventure::Adventure::open(root);
        menu.unlock_all = crate::save::unlock_all_characters();
        menu.progress = records.tobal2.take().unwrap_or_default();
        let impacts = [impact(false), impact(true)];
        let stereo = std::array::from_fn(|side| {
            std::array::from_fn(|i| {
                let mut samples = impacts[i].to_vec();
                for pair in samples.as_chunks_mut::<2>().0 {
                    pair[1 - side] *= 0.58;
                }
                Arc::from(samples)
            })
        });
        let controls = records.controls.clone();
        Ok(Host::create(
            Tobal {
                fight: Fight::load(root)?,
                root: root.to_owned(),
                scene: None,
                party: None,
                signal: args.windows(2).find(|p| p[0] == "--signal").map_or_else(|| kumite_net::online::DEFAULT_SIGNAL.to_owned(), |p| p[1].clone()),
                records,
                round: session::Round::default(),
                menu,
                tick: 0,
                paused: false,
                countdown: 0,
                impacts,
                stereo,
            },
            controls,
        ))
    }
    fn persist(&mut self) {
        if std::mem::take(&mut self.game.menu.dirty) {
            self.game.records.tobal2 = Some(std::mem::take(&mut self.game.menu.progress));
            self.game.records.save_tobal2();
            self.game.menu.progress = self.game.records.tobal2.take().unwrap_or_default();
        }
    }
    fn load_match(&mut self) -> Result<()> {
        let mut fight = Fight::matchup(&self.game.root, self.game.menu.picks)?;
        self.game.round.start(&mut fight, &self.game.menu);
        if let Some(scene) = &mut self.game.scene {
            scene.select(&self.game.root, &fight, self.game.menu.arena)?;
            scene.field(&self.game.root, &self.game.menu)?;
        }
        self.game.fight = fight;
        self.game.countdown = if self.game.menu.training() { 0 } else { 45 };
        self.elapsed = Duration::ZERO;
        self.clock = web_time::Instant::now();
        Ok(())
    }
}
impl Runtime for Play {
    const TITLE: &'static str = "OpenKumite · Tobal 2";
    fn prepare(&mut self) {
        self.game.scene = match Scene::new(&self.game.root, &self.game.fight) {
            Ok(scene) => Some(scene),
            Err(e) => {
                self.message = Some(format!("Tobal 2 could not start. {e:#}"));
                self.game_data = true;
                None
            }
        };
    }
    fn blur(&mut self) {
        self.game.paused = self.game.menu.screen == Screen::Battle && self.game.countdown == 0 && self.game.fight.ended == 0;
    }
    fn pressed(&mut self, c: KeyCode, event: KeyEvent) {
        if let Some(party) = &mut self.game.party {
            if c == KeyCode::Escape {
                party.back();
            } else if party.editing {
                if c == KeyCode::Enter {
                    party.editing = false;
                } else if c == KeyCode::Backspace {
                    party.text('\u{8}');
                } else if let Some(s) = event.text {
                    for ch in s.chars() {
                        party.text(ch);
                    }
                }
            } else {
                self.held.insert(c);
                self.tapped.insert(c);
            }
            return;
        }
        if c == KeyCode::KeyM {
            if let Some(audio) = &mut self.audio {
                audio.toggle_mute();
            }
            return;
        }
        if let Some((side, key)) = self.controls.menu_key(c)
            && (self.game.menu.screen != Screen::Battle || self.game.menu.mode == Mode::Demo || (self.game.menu.training() && self.game.paused) || matches!(key, Key::Start | Key::Back))
        {
            if self.game.menu.walking() && matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
                self.held.insert(c);
                self.tapped.insert(c);
                return;
            }
            // Both keyboard layouts steer 1P outside versus.
            let player = if !self.game.menu.versus() && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right) { 0 } else { side };
            self.command(player, key);
            return;
        }
        if self.game.menu.screen == Screen::Battle {
            self.held.insert(c);
            self.tapped.insert(c);
        }
    }
    fn command(&mut self, side: usize, key: Key) {
        if self.game.party.is_none() && self.game.menu.walking() && matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
            return;
        }
        if let Some(party) = &mut self.game.party {
            if key == Key::Back {
                party.back();
            }
            return;
        }
        if side == 0 && self.game.menu.screen == Screen::Title && self.game.menu.title == 5 && matches!(key, Key::Start | Key::Button(0..=2)) {
            self.game.party = Some(Box::new(party::Party::new(&self.game.signal)));
            self.held.clear();
            self.tapped.clear();
            self.game.menu.idle = 0;
            return;
        }

        if side >= 2 {
            return;
        }
        let action = if self.game.menu.screen != Screen::Battle {
            self.game.menu.seed = self.game.tick;
            self.game.menu.input(side, key)
        } else {
            match key {
                Key::Back => {
                    self.game.menu.leave();
                    Action::None
                }
                _ if self.game.menu.mode == Mode::Demo => {
                    self.game.menu.leave();
                    Action::None
                }
                Key::Start if self.game.fight.ended > 0 => self.game.menu.result(self.game.fight.winner, self.game.fight.players.each_ref().map(|p| p.hp)),
                Key::Left | Key::Right if self.game.paused && self.game.menu.training() => {
                    self.game.menu.dummy = (self.game.menu.dummy + if key == Key::Left { 3 } else { 1 }) % 4;
                    return;
                }
                Key::Button(0) if self.game.paused && self.game.menu.training() => Action::Load,
                Key::Start => {
                    if self.game.countdown > 0 {
                        self.game.countdown = 0;
                    } else {
                        self.game.paused = !self.game.paused;
                    }
                    self.tapped.clear();
                    return;
                }
                _ => return,
            }
        };
        self.persist();
        self.game.paused = false;
        self.held.clear();
        self.tapped.clear();
        match action {
            Action::Exit => self.game_data = true,
            Action::Load | Action::Preview => {
                if let Err(e) = self.load_match() {
                    self.game_data = true;
                    self.message = Some(format!("Tobal 2 could not load the match. {e:#}"));
                }
            }
            Action::None => {}
        }
    }
    fn redraw(&mut self) -> Result<()> {
        let now = web_time::Instant::now();
        let dt = Duration::from_secs_f64(1. / 60.);
        self.elapsed += (now - self.clock).min(dt * 6);
        self.clock = now;
        while self.elapsed >= dt {
            self.elapsed -= dt;
            self.game.tick = self.game.tick.wrapping_add(1);
            if let Some(party) = &mut self.game.party {
                let keys = self.controls.t4_keyboard_pads(true, |c| self.held.contains(&c) || self.tapped.contains(&c));
                self.tapped.clear();
                let pads = self.pads.frame_pads(&self.controls);
                let input = std::array::from_fn(|i| crate::controls::merge(pads[i].unwrap_or_default(), keys.get(i).copied().unwrap_or_default()));
                party.update(&self.game.root, &self.game.menu, input, self.game.tick);
                if let (Some(audio), Some(guard)) = (&mut self.audio, party.sound()) {
                    audio.pcm(&self.game.impacts[usize::from(guard)]);
                }
                if party.exit {
                    self.game.party = None;
                    self.held.clear();
                    self.tapped.clear();
                }
                continue;
            }

            if self.game.menu.screen != Screen::Battle {
                if self.game.menu.screen == Screen::Explore {
                    let mut keys = self.controls.keyboard_pads(false, |c| self.held.contains(&c) || self.tapped.contains(&c))[0];
                    self.tapped.clear();
                    if let Some(p) = self.pads.frame_pads(&self.controls)[0] {
                        keys = crate::controls::merge(p, keys);
                    }
                    let action = self.game.menu.field_tick(keys);
                    if matches!(action, Action::Load | Action::Preview) {
                        self.load_match()?;
                        self.held.clear();
                    }
                    if self.game.menu.screen == Screen::Explore
                        && let Some(q) = &self.game.menu.progress.quest
                    {
                        self.game.fight.players[0].explore(glam::Vec2::from_array(q.face.map(|v| v as f32)), q.moving, self.game.tick);
                        self.game.fight.players[1].preview(self.game.tick);
                    }
                    self.persist();
                    continue;
                }
                if self.game.menu.attract(&self.game.root)? == Action::Load {
                    self.load_match()?;
                }
                if self.game.menu.screen == Screen::Select {
                    for (player, locked) in self.game.fight.players.iter_mut().zip(self.game.menu.locked) {
                        if locked {
                            player.preview(self.game.tick);
                        }
                    }
                }
                continue;
            }
            if self.game.countdown > 0 {
                self.game.countdown -= 1;
                self.tapped.clear();
                continue;
            }
            let keys = self.controls.keyboard_pads(self.game.menu.versus() || (self.game.menu.training() && self.game.menu.dummy == 3), |c| self.held.contains(&c) || self.tapped.contains(&c));
            self.tapped.clear();
            let pads = self.pads.frame_pads(&self.controls);
            if !self.game.paused {
                let input = std::array::from_fn(|i| pads[i].map_or(keys[i], |g| crate::controls::merge(g, keys[i])));
                self.game.round.step(&mut self.game.fight, &mut self.game.menu, input);
                self.persist();
                if self.game.fight.ended > 120 && matches!(self.game.menu.mode, Mode::Demo | Mode::Replay) {
                    self.game.menu.leave();
                }
                if let (Some(audio), Some((point, blocked, 10))) = (&mut self.audio, self.game.fight.flash) {
                    let cues = if self.game.menu.progress.mono { &self.game.impacts } else { &self.game.stereo[usize::from(point.x > 0.)] };
                    audio.pcm(&cues[usize::from(blocked)]);
                }
            }
        }
        if let (Some(r), Some(scene), Some(layer)) = (&mut self.renderer, &mut self.game.scene, &mut self.layer) {
            let size = r.size();
            let mut painted = Ok(());
            let mut overlay = layer.run(self.window.as_deref(), size, |ctx| {
                if let Some(party) = &self.game.party {
                    painted = scene.party(ctx, &self.game.root, party, &self.game.menu);
                } else {
                    scene.paint(ctx, &self.game.fight, &self.game.menu, self.game.paused, self.game.countdown == 0, self.game.tick);
                    if self.game.menu.screen == Screen::Battle {
                        hud::status(ctx, &self.game.menu, &self.game.round, &self.game.fight, self.game.paused);
                    }
                }
                #[cfg(target_os = "android")]
                crate::games::mobile::draw(&self.pads, ctx, size);
            });
            painted?;
            Scene::draw(r, &mut overlay)?;
        }
        Ok(())
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub fn headless(root: &Path, args: &[String]) -> Result<()> {
    let arg = |key: &str| args.windows(2).find(|a| a[0] == key).map(|a| a[1].as_str());
    let n = arg("--frames").unwrap_or("0").parse::<u32>()?;
    use kumite_game::tobal2::fight::{DEFAULT_MATCH, STARTERS};
    let flag = |key: &str| args.iter().any(|s| s == key);
    let mut menu = Menu::new(flag("--vs"));
    menu.roster = kumite_game::tobal2::fight::catalog(root)?;
    if !flag("--title") && !flag("--select") {
        menu.screen = Screen::Battle;
        menu.picks = DEFAULT_MATCH;
    } else if flag("--select") {
        menu.select()
    } else {
        menu.screen = Screen::Title;
    }
    for (i, key) in ["--p1", "--p2"].into_iter().enumerate() {
        if let Some(name) = arg(key) {
            menu.picks[i].slot = STARTERS.iter().position(|e| e.name.eq_ignore_ascii_case(name)).ok_or_else(|| anyhow::anyhow!("Unknown Tobal 2 fighter {name}"))?;
        }
        menu.picks[i].alternate = flag(&format!("{key}-alt"));
    }
    menu.first = menu.picks.map(|p| p.slot.saturating_sub(3));
    let mut fight = Fight::matchup(root, menu.picks)?;
    for _ in 0..n {
        fight.step([fight.cpu(0), fight.cpu(1)]);
    }
    log::info!("Tobal 2 hits {:?} health {:?} result {:?} ended {}", fight.hits, fight.players.each_ref().map(|p| p.hp), fight.winner, fight.ended);
    if let Some(path) = arg("--shot") {
        let mut r = Renderer::headless(640, 480)?;
        let mut scene = Scene::new(root, &fight)?;
        if let Some(name) = arg("--arena") {
            let id = name.parse::<usize>()?;
            anyhow::ensure!(kumite_game::tobal2::quest::STAGES.contains(&id), "Unknown battle arena {id}");
            scene.select(root, &fight, id)?;
        }
        let mut layer = EguiLayer::new(r.device(), r.overlay_format(), None);
        let mut hud = layer.run(None, r.size(), |ctx| scene.paint(ctx, &fight, &menu, false, true, n));
        Scene::draw(&mut r, &mut hud)?;
        crate::write_png(Path::new(path), &r.capture()?)?;
    }
    Ok(())
}
