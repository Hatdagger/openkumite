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
use crate::{controls::Controls, debug::EguiLayer, gamepad::Gamepads, menu::Key};
use anyhow::Result;
use kumite_game::tobal2::fight::Fight;
use kumite_render::Renderer;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use view::Scene;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

pub struct Play {
    pub window: Option<Arc<Window>>,
    pub renderer: Option<Renderer>,
    pub game_data: bool,
    pub message: Option<String>,
    #[cfg(target_os = "android")]
    pub suspended: bool,
    #[cfg(target_arch = "wasm32")]
    pending: std::rc::Rc<std::cell::RefCell<Option<Result<Renderer>>>>,
    #[cfg(target_arch = "wasm32")]
    page: [f64; 2],
    #[cfg(not(target_arch = "wasm32"))]
    error: Option<anyhow::Error>,
    root: PathBuf,
    layer: Option<EguiLayer>,
    scene: Option<Scene>,
    fight: Fight,
    controls: Controls,
    pads: Gamepads,
    held: HashSet<KeyCode>,
    tapped: HashSet<KeyCode>,
    clock: web_time::Instant,
    elapsed: Duration,
    party: Option<Box<party::Party>>,
    signal: String,
    menu: Menu,
    round: session::Round,
    records: crate::save::Records,
    tick: u32,
    paused: bool,
    countdown: u8,
    audio: Option<kumite_audio::Audio>,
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
        Ok(Self {
            fight: Fight::load(root)?,
            root: root.to_owned(),
            game_data: false,
            message: None,
            window: None,
            renderer: None,
            #[cfg(target_os = "android")]
            suspended: false,
            #[cfg(target_arch = "wasm32")]
            pending: Default::default(),
            #[cfg(target_arch = "wasm32")]
            page: [0.; 2],
            #[cfg(not(target_arch = "wasm32"))]
            error: None,
            layer: None,
            scene: None,
            party: None,
            signal: args.windows(2).find(|p| p[0] == "--signal").map_or_else(|| kumite_net::online::DEFAULT_SIGNAL.to_owned(), |p| p[1].clone()),
            controls: records.controls.clone(),
            records,
            round: session::Round::default(),
            pads: Gamepads::new(),
            held: HashSet::new(),
            tapped: HashSet::new(),
            clock: web_time::Instant::now(),
            elapsed: Duration::ZERO,
            menu,
            tick: 0,
            paused: false,
            countdown: 0,
            audio: kumite_audio::Audio::new(),
            impacts,
            stereo,
        })
    }
    pub fn attach(&mut self, w: Arc<Window>, mut r: Renderer) {
        let size = w.inner_size();
        r.resize(size.width.max(1), size.height.max(1));
        self.layer = Some(EguiLayer::new(r.device(), r.overlay_format(), Some(&w)));
        self.scene = match Scene::new(&self.root, &self.fight) {
            Ok(scene) => Some(scene),
            Err(e) => {
                self.message = Some(format!("Tobal 2 could not start. {e:#}"));
                self.game_data = true;
                None
            }
        };
        w.set_title("OpenKumite · Tobal 2");
        self.window = Some(w);
        self.renderer = Some(r);
        self.clock = web_time::Instant::now();
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn result(&mut self) -> Result<()> {
        self.error.take().map_or(Ok(()), Err)
    }
    fn command(&mut self, side: usize, key: Key) {
        if let Some(party) = &mut self.party {
            if key == Key::Back {
                party.back();
            }
            return;
        }
        if side == 0 && self.menu.screen == Screen::Title && self.menu.title == 5 && matches!(key, Key::Start | Key::Button(0..=2)) {
            self.party = Some(Box::new(party::Party::new(&self.signal)));
            self.held.clear();
            self.tapped.clear();
            self.menu.idle = 0;
            return;
        }

        if side >= 2 {
            return;
        }
        let action = if self.menu.screen != Screen::Battle {
            self.menu.seed = self.tick;
            self.menu.input(side, key)
        } else {
            match key {
                Key::Back => {
                    self.menu.leave();
                    Action::None
                }
                _ if self.menu.mode == Mode::Demo => {
                    self.menu.leave();
                    Action::None
                }
                Key::Start if self.fight.ended > 0 => self.menu.result(self.fight.winner, self.fight.players.each_ref().map(|p| p.hp)),
                Key::Left | Key::Right if self.paused && self.menu.training() => {
                    self.menu.dummy = (self.menu.dummy + if key == Key::Left { 3 } else { 1 }) % 4;
                    return;
                }
                Key::Button(0) if self.paused && self.menu.training() => Action::Load,
                Key::Start => {
                    if self.countdown > 0 {
                        self.countdown = 0;
                    } else {
                        self.paused = !self.paused;
                    }
                    self.tapped.clear();
                    return;
                }
                _ => return,
            }
        };
        self.persist();
        self.paused = false;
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
    fn persist(&mut self) {
        if std::mem::take(&mut self.menu.dirty) {
            self.records.tobal2 = Some(std::mem::take(&mut self.menu.progress));
            self.records.save_tobal2();
            self.menu.progress = self.records.tobal2.take().unwrap_or_default();
        }
    }
    fn load_match(&mut self) -> Result<()> {
        let mut fight = Fight::matchup(&self.root, self.menu.picks)?;
        self.round.start(&mut fight, &self.menu);
        if let Some(scene) = &mut self.scene {
            scene.select(&self.root, &fight, self.menu.arena)?;
            scene.field(&self.root, &self.menu)?;
        }
        self.fight = fight;
        self.countdown = if self.menu.training() { 0 } else { 45 };
        self.elapsed = Duration::ZERO;
        self.clock = web_time::Instant::now();
        Ok(())
    }
    fn redraw(&mut self) -> Result<()> {
        let now = web_time::Instant::now();
        let dt = Duration::from_secs_f64(1. / 60.);
        self.elapsed += (now - self.clock).min(dt * 6);
        self.clock = now;
        while self.elapsed >= dt {
            self.elapsed -= dt;
            self.tick = self.tick.wrapping_add(1);
            if let Some(party) = &mut self.party {
                let keys = self.controls.t4_keyboard_pads(true, |c| self.held.contains(&c) || self.tapped.contains(&c));
                self.tapped.clear();
                let pads = self.pads.frame_pads(&self.controls);
                let input = std::array::from_fn(|i| crate::controls::merge(pads[i].unwrap_or_default(), keys.get(i).copied().unwrap_or_default()));
                party.update(&self.root, &self.menu, input, self.tick);
                if let (Some(audio), Some(guard)) = (&mut self.audio, party.sound()) {
                    audio.pcm(&self.impacts[usize::from(guard)]);
                }
                if party.exit {
                    self.party = None;
                    self.held.clear();
                    self.tapped.clear();
                }
                continue;
            }

            if self.menu.screen != Screen::Battle {
                if self.menu.screen == Screen::Explore {
                    let mut keys = self.controls.keyboard_pads(false, |c| self.held.contains(&c) || self.tapped.contains(&c))[0];
                    self.tapped.clear();
                    if let Some(p) = self.pads.frame_pads(&self.controls)[0] {
                        keys = crate::controls::merge(p, keys);
                    }
                    let action = self.menu.field_tick(keys);
                    if matches!(action, Action::Load | Action::Preview) {
                        self.load_match()?;
                        self.held.clear();
                    }
                    if self.menu.screen == Screen::Explore
                        && let Some(q) = &self.menu.progress.quest
                    {
                        self.fight.players[0].explore(glam::Vec2::from_array(q.face.map(|v| v as f32)), q.moving, self.tick);
                        self.fight.players[1].preview(self.tick);
                    }
                    self.persist();
                    continue;
                }
                if self.menu.attract(&self.root)? == Action::Load {
                    self.load_match()?;
                }
                if self.menu.screen == Screen::Select {
                    for (player, locked) in self.fight.players.iter_mut().zip(self.menu.locked) {
                        if locked {
                            player.preview(self.tick);
                        }
                    }
                }
                continue;
            }
            if self.countdown > 0 {
                self.countdown -= 1;
                self.tapped.clear();
                continue;
            }
            let keys = self.controls.keyboard_pads(self.menu.versus() || (self.menu.training() && self.menu.dummy == 3), |c| self.held.contains(&c) || self.tapped.contains(&c));
            self.tapped.clear();
            let pads = self.pads.frame_pads(&self.controls);
            if !self.paused {
                let input = std::array::from_fn(|i| pads[i].map_or(keys[i], |g| crate::controls::merge(g, keys[i])));
                self.round.step(&mut self.fight, &mut self.menu, input);
                self.persist();
                if self.fight.ended > 120 && matches!(self.menu.mode, Mode::Demo | Mode::Replay) {
                    self.menu.leave();
                }
                if let (Some(audio), Some((point, blocked, 10))) = (&mut self.audio, self.fight.flash) {
                    let cues = if self.menu.progress.mono { &self.impacts } else { &self.stereo[usize::from(point.x > 0.)] };
                    audio.pcm(&cues[usize::from(blocked)]);
                }
            }
        }
        if let (Some(r), Some(scene), Some(layer)) = (&mut self.renderer, &mut self.scene, &mut self.layer) {
            let size = r.size();
            let mut painted = Ok(());
            let mut overlay = layer.run(self.window.as_deref(), size, |ctx| {
                if let Some(party) = &self.party {
                    painted = scene.party(ctx, &self.root, party, &self.menu);
                } else {
                    scene.paint(ctx, &self.fight, &self.menu, self.paused, self.countdown == 0, self.tick);
                    if self.menu.screen == Screen::Battle {
                        hud::status(ctx, &self.menu, &self.round, &self.fight, self.paused);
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
impl ApplicationHandler for Play {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(w) = self.window.clone() {
            #[cfg(target_os = "android")]
            if std::mem::take(&mut self.suspended) {
                let size = w.inner_size();
                if let Some(r) = &mut self.renderer
                    && let Err(e) = r.set_surface(Some(w.into()), size.width.max(1), size.height.max(1))
                {
                    self.error = Some(e);
                    el.exit();
                }
                self.clock = web_time::Instant::now();
            }
            #[cfg(not(target_os = "android"))]
            let _ = w;
            return;
        }
        let made = (|| -> Result<()> {
            let attrs = Window::default_attributes().with_title("OpenKumite · Tobal 2").with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
            #[cfg(target_arch = "wasm32")]
            let attrs = winit::platform::web::WindowAttributesExtWebSys::with_append(attrs, true);
            let window = Arc::new(el.create_window(attrs)?);
            let size = window.inner_size();
            #[cfg(not(target_arch = "wasm32"))]
            self.attach(window.clone(), Renderer::new(window, size.width.max(1), size.height.max(1))?);
            #[cfg(target_arch = "wasm32")]
            {
                self.window = Some(window.clone());
                let pending = self.pending.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = Renderer::new_async(window.clone(), size.width.max(1), size.height.max(1)).await;
                    *pending.borrow_mut() = Some(result);
                    window.request_redraw();
                });
            }
            Ok(())
        })();
        if let Err(e) = made {
            #[cfg(target_arch = "wasm32")]
            crate::page_error(&format!("Tobal 2 {e:#}"));
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.error = Some(e);
            }
            el.exit();
        }
    }
    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspended = true;
        self.held.clear();
        self.pads.release_all();
        self.tapped.clear();
        if let Some(r) = &mut self.renderer {
            let _ = r.set_surface(None, 0, 0);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        #[cfg(target_os = "android")]
        if crate::games::mobile::input(&mut self.pads, self.window.as_deref(), &event) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(s.width.max(1), s.height.max(1));
                }
            }
            WindowEvent::Focused(false) => {
                self.held.clear();
                self.tapped.clear();
                self.paused = self.menu.screen == Screen::Battle && self.countdown == 0 && self.fight.ended == 0;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                #[cfg(target_os = "android")]
                if event.physical_key == crate::android::BACK {
                    if event.state == ElementState::Pressed && !event.repeat {
                        self.command(0, Key::Back);
                    }
                    return;
                }
                let PhysicalKey::Code(c) = event.physical_key else {
                    return;
                };
                if event.state == ElementState::Released {
                    self.held.remove(&c);
                    return;
                }
                if event.repeat {
                    return;
                }
                if let Some(party) = &mut self.party {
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
                    && (self.menu.screen != Screen::Battle || self.menu.mode == Mode::Demo || (self.menu.training() && self.paused) || matches!(key, Key::Start | Key::Back))
                {
                    if self.menu.walking() && matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
                        self.held.insert(c);
                        self.tapped.insert(c);
                        return;
                    }
                    // Both keyboard layouts steer 1P outside versus.
                    let player = if !self.menu.versus() && matches!(key, Key::Up | Key::Down | Key::Left | Key::Right) { 0 } else { side };
                    self.command(player, key);
                    return;
                }
                if self.menu.screen == Screen::Battle {
                    self.held.insert(c);
                    self.tapped.insert(c);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.message = Some(e.to_string());
                    self.game_data = true;
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        if self.suspended {
            el.set_control_flow(ControlFlow::Wait);
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::games::mobile::page(self.window.as_deref(), &mut self.page);
            let arrived = self.pending.borrow_mut().take();
            if let Some(result) = arrived {
                match (result, self.window.clone()) {
                    (Ok(renderer), Some(window)) => self.attach(window, renderer),
                    (Err(e), _) => {
                        crate::page_error(&format!("Tobal 2 {e:#}"));
                        el.exit();
                        return;
                    }
                    _ => return,
                }
            }
            if crate::gamedata::web::open_asked() {
                self.game_data = true;
            }
        }
        for (i, _, key) in self.pads.poll(&self.controls) {
            if let Some(key) = key {
                if self.menu.walking() && matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
                    continue;
                }
                self.command(i, key);
            }
        }
        el.set_control_flow(ControlFlow::Poll);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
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
