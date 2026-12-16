//! One Beast session in OpenKumite's window. Each owns its completion queue so a load that
//! finishes after a switch cannot deliver an event to the next game.
use super::{br3, App, Config, UserEvent};
use crate::games::bloody_roar::assets::{br3::quick_check, Assets};
use crate::games::bloody_roar::render::ConsolePass;
use std::{
    path::Path,
    sync::{mpsc, Arc, Weak},
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

#[derive(Clone)]
pub(super) enum Proxy {
    Standalone(EventLoopProxy<UserEvent>),
    Hosted(mpsc::Sender<UserEvent>, Weak<Window>),
}
impl Proxy {
    pub(super) fn send_event(&self, ev: UserEvent) -> Result<(), ()> {
        match self {
            Self::Standalone(p) => p.send_event(ev).map_err(|_| ()),
            Self::Hosted(tx, window) => {
                tx.send(ev).map_err(|_| ())?;
                if let Some(w) = window.upgrade() {
                    w.request_redraw();
                }
                Ok(())
            }
        }
    }
}

enum Runtime {
    Ps1(Box<App>, mpsc::Receiver<UserEvent>),
    Ps2(Box<br3::Br3App>, Option<mpsc::Receiver<Result<ConsolePass, String>>>),
}

/// Lifecycle adapter. The application owns both the window and the event loop.
pub struct Player {
    runtime: Runtime,
    leave: bool,
    suspended: bool,
    #[cfg(target_os = "android")]
    devices: Vec<winit::event::DeviceId>,
    error: Option<String>,
    pub window: Arc<Window>,
}

impl Player {
    pub fn new(window: Arc<Window>, root: &Path, game: &str, args: &[String], renderer: &mut Option<kumite_render::Renderer>) -> Result<Self, String> {
        let locked = !crate::save::unlock_all_characters() || args.iter().any(|a| a == "--locked" || a == "locked=1");
        let runtime = if game == "br3" {
            let manifest = kumite_fs::read(&root.join("manifest.json")).map_err(|e| e.to_string())?;
            let (verdict, data) = quick_check(Some(&manifest), &|rel| {
                #[cfg(not(target_arch = "wasm32"))]
                return std::fs::metadata(root.join(rel)).ok().filter(|m| m.is_file()).map(|m| m.len());
                #[cfg(target_arch = "wasm32")]
                return kumite_fs::packed_size(&root.join(rel));
            });
            let data = data.ok_or_else(|| verdict.note())?;
            if !kumite_fs::exists(&root.join(data.program)) || !kumite_fs::exists(&root.join("game/image00/ISSHIKI/TITLE/TITLE.SEQ")) {
                return Err("Convert the original Bloody Roar 3 disc again to play.".into());
            }
            let cfg = br3::Br3Config { data_dir: root.into(), data, p1: None, p2: None, stage: None, locked };
            let mut app = Box::new(br3::create(cfg));
            if let Some(engine) = renderer.take() {
                app.attach(window.clone(), ConsolePass::attach(engine));
                Runtime::Ps2(app, None)
            } else {
                let (tx, rx) = mpsc::channel();
                let w = window.clone();
                let fut = async move {
                    let _ = tx.send(crate::graphics::console_pass(w.clone()).await);
                    w.request_redraw();
                };
                #[cfg(not(target_arch = "wasm32"))]
                pollster::block_on(fut);
                #[cfg(target_arch = "wasm32")]
                wasm_bindgen_futures::spawn_local(fut);
                Runtime::Ps2(app, Some(rx))
            }
        } else {
            #[cfg(target_arch = "wasm32")]
            let assets = Assets::new("assets/");
            #[cfg(not(target_arch = "wasm32"))]
            let assets = Assets::new(root);
            let br1 = game == "br1";
            if br1 && crate::games::bloody_roar::assets::manifest::br1_install_id(&assets).is_none() {
                return Err("Bloody Roar needs both Bloody Roar and Bloody Roar 2 data.".into());
            }
            let cfg = Config {
                assets,
                locked: locked && !br1,
                debug: args.iter().any(|a| a == "--debug"),
                perf: false,
                fight: None,
                #[cfg(not(target_arch = "wasm32"))]
                net: None,
                #[cfg(target_arch = "wasm32")]
                net: if br1 { None } else { super::browser_net(&web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default()) },
                replay: None,
                setup: None,
                own_data: false,
            };
            let (tx, rx) = mpsc::channel();
            let mut app = Box::new(super::build(cfg, Proxy::Hosted(tx, Arc::downgrade(&window))));
            if br1 {
                app.start.entry = crate::games::bloody_roar::session::Entry::BloodyRoar;
            }
            app.window = Some(window.clone());
            app.renderer = renderer.take().map(ConsolePass::attach);
            app.start_up();
            Runtime::Ps1(app, rx)
        };
        window.request_redraw();
        Ok(Self {
            runtime,
            window,
            #[cfg(target_os = "android")]
            devices: Vec::new(),
            leave: false,
            error: None,
            suspended: false,
        })
    }
    pub fn take_renderer(&mut self) -> Option<kumite_render::Renderer> {
        let pass = match &mut self.runtime {
            Runtime::Ps1(app, _) => app.renderer.take(),
            Runtime::Ps2(app, _) => app.renderer.take(),
        };
        pass.map(ConsolePass::into_renderer)
    }
    pub fn returning(&self) -> bool {
        self.leave || self.error.is_some()
    }
    pub fn message(&mut self) -> Option<String> {
        self.error.take()
    }
    fn drain(&mut self, el: &ActiveEventLoop) {
        if self.suspended || self.returning() {
            return;
        }
        match &mut self.runtime {
            Runtime::Ps1(app, rx) => {
                while let Ok(ev) = rx.try_recv() {
                    match ev {
                        UserEvent::Failed(e) | UserEvent::DataFailed(e) => {
                            self.error = Some(e);
                            break;
                        }
                        ev => app.user_event(el, ev),
                    }
                }
                self.leave = app.exit_req;
            }
            Runtime::Ps2(app, pending) => {
                if let Some(result) = pending.as_ref().and_then(|r| r.try_recv().ok()) {
                    *pending = None;
                    match result {
                        Ok(r) => app.attach(self.window.clone(), r),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
    }
}

impl ApplicationHandler for Player {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if !std::mem::take(&mut self.suspended) {
            return;
        }
        match &mut self.runtime {
            Runtime::Ps1(app, _) => app.resumed(el),
            Runtime::Ps2(app, None) => self.error = app.resume_host(self.window.clone()).err(),
            _ => {}
        }
        self.window.request_redraw();
    }
    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.suspended = true;
        match &mut self.runtime {
            Runtime::Ps1(app, _) => app.suspended(el),
            Runtime::Ps2(app, None) => app.suspend_host(),
            _ => {}
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.drain(el);
        if self.suspended || self.returning() {
            return;
        }
        if let WindowEvent::KeyboardInput { event: k, .. } = &event {
            let back = matches!(k.physical_key, PhysicalKey::Code(KeyCode::F10 | KeyCode::Escape));
            #[cfg(target_os = "android")]
            let back = back || k.physical_key == PhysicalKey::Unidentified(winit::keyboard::NativeKeyCode::Android(4));
            if back && k.state == ElementState::Pressed && !k.repeat {
                self.leave = true;
                return;
            }
        }
        #[cfg(target_os = "android")]
        if self.android_event(&event) {
            return;
        }
        match &mut self.runtime {
            Runtime::Ps1(app, _) => app.window_event(el, id, event),
            Runtime::Ps2(app, None) => app.window_event(el, id, event),
            Runtime::Ps2(_, Some(_)) => {
                if matches!(event, WindowEvent::CloseRequested) {
                    el.exit()
                }
            }
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.drain(el);
        if self.suspended || self.returning() {
            return;
        }
        match &mut self.runtime {
            Runtime::Ps1(app, _) => app.about_to_wait(el),
            Runtime::Ps2(app, None) => app.about_to_wait(el),
            Runtime::Ps2(_, Some(_)) => self.window.request_redraw(),
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Runtime::Ps1(app, _) = &mut self.runtime {
            app.net_close();
            #[cfg(not(target_arch = "wasm32"))]
            app.write_record();
            app.join_save();
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod card {
    use crate::games::bloody_roar::fight::br3::memcard::{CardEntry, CardStore, MemoryCard};
    const KEY: &str = "openkumite_br3_card";
    pub(crate) struct BrowserCard(MemoryCard);
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
    impl BrowserCard {
        pub(crate) fn load() -> Self {
            Self(storage().and_then(|s| s.get_item(KEY).ok().flatten()).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
        }
        fn update(&mut self, f: impl FnOnce(&mut MemoryCard) -> bool) -> bool {
            let mut next = self.0.clone();
            if !f(&mut next) {
                return false;
            }
            let Ok(text) = serde_json::to_string(&next) else { return false };
            if !storage().is_some_and(|s| s.set_item(KEY, &text).is_ok()) {
                return false;
            }
            self.0 = next;
            true
        }
    }
    impl CardStore for BrowserCard {
        fn list(&self, dir: &str) -> Option<Vec<CardEntry>> {
            self.0.list(dir)
        }
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.read(path)
        }
        fn write(&mut self, path: &str, data: &[u8]) -> bool {
            self.update(|c| c.write(path, data))
        }
        fn make_dir(&mut self, path: &str) -> bool {
            self.update(|c| c.make_dir(path))
        }
        fn remove(&mut self, path: &str) -> bool {
            self.update(|c| c.remove(path))
        }
    }
}
#[cfg(target_arch = "wasm32")]
pub(super) use card::BrowserCard;

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use crate::games::bloody_roar::fight::input::pad::*;
    use crate::games::bloody_roar::platform::android::{host_input, Input};
    use crate::games::bloody_roar::present::br3_scene::{text, text_width};
    use crate::games::bloody_roar::render::ps2::Rect;
    use winit::event::TouchPhase;
    use winit::keyboard::NativeKeyCode;

    impl Player {
        pub(super) fn android_event(&mut self, event: &WindowEvent) -> bool {
            match event {
                WindowEvent::Touch(t) => {
                    let phase = match t.phase {
                        TouchPhase::Started => 0,
                        TouchPhase::Moved => 1,
                        TouchPhase::Ended => 2,
                        TouchPhase::Cancelled => 3,
                    };
                    let (x, y) = (t.location.x as f32, t.location.y as f32);
                    match &mut self.runtime {
                        Runtime::Ps1(app, _) => {
                            host_input(Input::Touch { phase, id: t.id as i32, x, y });
                            app.android_input();
                        }
                        Runtime::Ps2(app, _) => {
                            let size = self.window.inner_size();
                            app.mobile.touch(t.id, phase, x, y, size.width as f32, size.height as f32);
                        }
                    }
                }
                WindowEvent::KeyboardInput { event: k, device_id, .. } => {
                    let code = match k.physical_key {
                        PhysicalKey::Code(KeyCode::ArrowUp) => 19,
                        PhysicalKey::Code(KeyCode::ArrowDown) => 20,
                        PhysicalKey::Code(KeyCode::ArrowLeft) => 21,
                        PhysicalKey::Code(KeyCode::ArrowRight) => 22,
                        PhysicalKey::Unidentified(NativeKeyCode::Android(n @ 96..=110)) => n as i32,
                        _ => return false,
                    };
                    let down = k.state == ElementState::Pressed;
                    let dev = match self.devices.iter().position(|id| id == device_id) {
                        Some(i) => i,
                        None if down && self.devices.len() < crate::input::LOCAL_PORTS => {
                            self.devices.push(*device_id);
                            self.devices.len() - 1
                        }
                        _ => return true,
                    };
                    match &mut self.runtime {
                        Runtime::Ps1(app, _) => {
                            host_input(Input::Key { code, down, pad: true, dev: dev as i32 });
                            app.android_input();
                        }
                        Runtime::Ps2(app, _) => {
                            let bit = super::super::devices::android_key_bit(code);
                            app.mobile.connected[dev] = true;
                            if down {
                                app.mobile.keys[dev] |= bit;
                            } else {
                                app.mobile.keys[dev] &= !bit;
                            }
                        }
                    }
                }
                _ => return false,
            }
            true
        }
    }

    /// Positions in the two lower corners plus the top shoulder buttons, in units of button widths.
    fn buttons(w: f32, h: f32) -> impl Iterator<Item = (u16, &'static str, f32, f32, f32)> {
        let s = (h * 0.145).min(w * 0.115);
        [
            (UP, "U", 1.65, 2.7),
            (DOWN, "D", 1.65, 0.7),
            (LEFT, "L", 0.65, 1.7),
            (RIGHT, "R", 2.65, 1.7),
            (TRIANGLE, "Y", -1.65, 2.7),
            (CROSS, "X", -1.65, 0.7),
            (SQUARE, "S", -2.65, 1.7),
            (CIRCLE, "O", -0.65, 1.7),
            (L1, "L1", 0.72, -0.7),
            (L2, "L2", 1.85, -0.7),
            (R1, "R1", -0.72, -0.7),
            (R2, "R2", -1.85, -0.7),
            (START, "START", -3.1, -0.7),
            (SELECT, "SELECT", 3.1, -0.7),
        ]
        .into_iter()
        .map(move |(bit, label, x, y)| (bit, label, if x < 0.0 { w + x * s } else { x * s }, if y < 0.0 { -y * s } else { h - y * s }, s))
    }

    #[derive(Default)]
    pub(crate) struct Mobile {
        pub connected: [bool; crate::input::LOCAL_PORTS],
        keys: [u16; crate::input::LOCAL_PORTS],
        fingers: std::collections::BTreeMap<u64, u16>,
    }
    impl Mobile {
        fn touch(&mut self, id: u64, phase: u8, x: f32, y: f32, w: f32, h: f32) {
            self.fingers.remove(&id);
            if phase >= 2 {
                return;
            }
            let mut pad = 0;
            for (bit, _, bx, by, s) in buttons(w, h) {
                if (x - bx).abs() <= s * 0.52 && (y - by).abs() <= s * 0.52 {
                    pad |= bit;
                }
            }
            self.fingers.insert(id, pad);
        }
        pub fn merge(&self, mut pads: [u16; crate::input::LOCAL_PORTS]) -> [u16; crate::input::LOCAL_PORTS] {
            for (pad, keys) in pads.iter_mut().zip(self.keys) {
                *pad |= keys;
            }
            for b in self.fingers.values() {
                pads[0] |= b;
            }
            pads
        }
        pub fn draw(&self, out: &mut Vec<Rect>, w: f32, h: f32) {
            let held = self.merge([0; crate::input::LOCAL_PORTS])[0];
            for (bit, label, x, y, s) in buttons(w, h) {
                let r = s * 0.44;
                let px = (s / (label.len().max(2) as f32 * 7.0)).max(1.);
                out.push(Rect { r: [x - r, y - r, x + r, y + r], col: if held & bit != 0 { [0.18, 0.53, 0.87, 0.8] } else { [0.06, 0.07, 0.13, 0.52] } });
                text(out, label, x - text_width(label, px) / 2., y - px * 3.5, px, [1., 1., 1., 0.84]);
            }
        }
    }
}
#[cfg(target_os = "android")]
pub(super) use android::Mobile;
