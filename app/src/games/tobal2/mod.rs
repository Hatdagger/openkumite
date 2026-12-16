//! Tobal 2 standalone match, sharing the launcher, renderer and pad layouts.
mod hud;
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
    versus: bool,
    paused: bool,
    ready: bool,
    audio: Option<kumite_audio::Audio>,
    impacts: [Arc<[f32]>; 2],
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
            controls: crate::save::Records::load(&[], &[]).controls,
            pads: Gamepads::new(),
            held: HashSet::new(),
            tapped: HashSet::new(),
            clock: web_time::Instant::now(),
            elapsed: Duration::ZERO,
            versus: args.iter().any(|s| s == "--vs"),
            paused: false,
            ready: false,
            audio: kumite_audio::Audio::new(),
            impacts: [impact(false), impact(true)],
        })
    }
    pub fn attach(&mut self, w: Arc<Window>, mut r: Renderer) {
        let size = w.inner_size();
        r.resize(size.width.max(1), size.height.max(1));
        self.layer = Some(EguiLayer::new(r.device(), r.overlay_format(), Some(&w)));
        self.scene = match Scene::new(&r, &self.root) {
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
    fn start(&mut self, side: usize) {
        if self.fight.ended > 0 || (side == 1 && !self.versus) {
            if side == 1 {
                self.versus = true
            }
            match Fight::load(&self.root) {
                Ok(f) => self.fight = f,
                Err(e) => {
                    self.game_data = true;
                    self.message = Some(e.to_string());
                }
            }
            self.ready = true;
            self.paused = false;
        } else if !self.ready {
            self.ready = true;
            self.paused = false;
        } else {
            self.paused = !self.paused;
        }
        self.tapped.clear();
    }
    fn redraw(&mut self) -> Result<()> {
        let now = web_time::Instant::now();
        let dt = Duration::from_secs_f64(1. / 60.);
        self.elapsed += (now - self.clock).min(dt * 6);
        self.clock = now;
        while self.elapsed >= dt {
            self.elapsed -= dt;
            let keys = self.controls.keyboard_pads(self.versus, |c| self.held.contains(&c) || self.tapped.contains(&c));
            self.tapped.clear();
            let pads = self.pads.frame_pads(&self.controls);
            if !self.paused {
                let mut input = std::array::from_fn(|i| pads[i].map_or(keys[i], |g| crate::controls::merge(g, keys[i])));
                self.ready |= input.iter().take(if self.versus { 2 } else { 1 }).any(|p| p.left || p.right || p.up || p.down || p.buttons & 15 != 0);
                if !self.ready {
                    continue;
                }
                if !self.versus {
                    input[1] = self.fight.cpu(1);
                }
                self.fight.step(input);
                if let (Some(audio), Some((_, blocked, 10))) = (&mut self.audio, self.fight.flash) {
                    audio.pcm(&self.impacts[usize::from(blocked)]);
                }
            }
        }
        if let (Some(r), Some(scene), Some(layer)) = (&mut self.renderer, &mut self.scene, &mut self.layer) {
            let size = r.size();
            let cam = scene.camera(&self.fight, size);
            let mut overlay = layer.run(self.window.as_deref(), size, |ctx| {
                hud::draw(ctx, &self.fight, self.versus, self.paused, self.ready, &cam);
                #[cfg(target_os = "android")]
                crate::games::mobile::draw(&self.pads, ctx, size);
            });
            scene.draw(r, &self.fight, &cam, &mut overlay)?;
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
                self.paused = self.ready && self.fight.ended == 0;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                #[cfg(target_os = "android")]
                if event.physical_key == crate::android::BACK {
                    self.game_data = true;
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
                if c == KeyCode::KeyM {
                    if let Some(audio) = &mut self.audio {
                        audio.toggle_mute();
                    }
                } else if c == KeyCode::Escape {
                    self.game_data = true;
                } else if c == KeyCode::Tab {
                    self.versus = !self.versus;
                    self.tapped.clear();
                } else if let Some((side, Key::Start)) = self.controls.menu_key(c) {
                    self.start(side);
                } else {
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
            match key {
                Some(Key::Back) => self.game_data = true,
                Some(Key::Start) if i < 2 => self.start(i),
                _ => {}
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
    let mut fight = Fight::load(root)?;
    for _ in 0..n {
        fight.step([fight.cpu(0), fight.cpu(1)]);
    }
    log::info!("Tobal 2 hits {:?} health {:?} result {:?} ended {}", fight.hits, fight.players.each_ref().map(|p| p.hp), fight.winner, fight.ended);
    if let Some(path) = arg("--shot") {
        let mut r = Renderer::headless(1280, 720)?;
        let mut scene = Scene::new(&r, root)?;
        let mut layer = EguiLayer::new(r.device(), r.overlay_format(), None);
        let cam = scene.camera(&fight, r.size());
        let mut hud = layer.run(None, r.size(), |ctx| hud::draw(ctx, &fight, false, false, true, &cam));
        scene.draw(&mut r, &fight, &cam, &mut hud)?;
        crate::write_png(Path::new(path), &r.capture()?)?;
    }
    Ok(())
}
