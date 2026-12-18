//! Window and input lifecycle shared by native game sessions on all platforms.
use crate::{controls::Controls, debug::EguiLayer, gamepad::Gamepads, menu::Key};
use anyhow::Result;
use kumite_render::Renderer;
use std::{collections::HashSet, sync::Arc, time::Duration};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

pub(crate) trait Runtime {
    const TITLE: &'static str;
    fn prepare(&mut self);
    fn blur(&mut self);
    fn pressed(&mut self, code: KeyCode, event: KeyEvent);
    fn command(&mut self, side: usize, key: Key);
    fn redraw(&mut self) -> Result<()>;
}

pub(crate) struct Host<G> {
    pub game: G,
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
    pub layer: Option<EguiLayer>,
    pub controls: Controls,
    pub pads: Gamepads,
    pub held: HashSet<KeyCode>,
    pub tapped: HashSet<KeyCode>,
    pub clock: web_time::Instant,
    pub elapsed: Duration,
    pub audio: Option<kumite_audio::Audio>,
}
impl<G> Drop for Host<G> {
    fn drop(&mut self) {
        if let Some(audio) = &mut self.audio {
            audio.music(None);
        }
    }
}
impl<G> Host<G>
where
    Self: Runtime,
{
    pub fn create(game: G, controls: Controls) -> Self {
        Self {
            game,
            controls,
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
            pads: Gamepads::new(),
            held: HashSet::new(),
            tapped: HashSet::new(),
            clock: web_time::Instant::now(),
            elapsed: Duration::ZERO,

            audio: kumite_audio::Audio::new(),
        }
    }
    pub fn attach(&mut self, w: Arc<Window>, mut r: Renderer) {
        let size = w.inner_size();
        r.resize(size.width.max(1), size.height.max(1));
        self.layer = Some(EguiLayer::new(r.device(), r.overlay_format(), Some(&w)));
        self.prepare();
        w.set_title(Self::TITLE);
        self.window = Some(w);
        self.renderer = Some(r);
        self.clock = web_time::Instant::now();
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn result(&mut self) -> Result<()> {
        self.error.take().map_or(Ok(()), Err)
    }
}
impl<G> ApplicationHandler for Host<G>
where
    Self: Runtime,
{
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
            let attrs = Window::default_attributes().with_title(Self::TITLE).with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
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
            crate::page_error(&format!("{} {e:#}", Self::TITLE));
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
        self.blur();
        self.held.clear();
        self.pads.release_all();
        self.tapped.clear();
        if let Some(r) = &mut self.renderer {
            let _ = r.set_surface(None, 0, 0);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        #[cfg(target_os = "android")]
        {
            // Android can deliver a pending redraw after TerminateWindow.
            // The renderer has no target until resumed() installs a new surface.
            if self.suspended && !matches!(event, WindowEvent::CloseRequested) {
                return;
            }
            if crate::games::mobile::input(&mut self.pads, self.window.as_deref(), &event) {
                return;
            }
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
                self.blur();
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
                self.pressed(c, event);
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
                        crate::page_error(&format!("{} {e:#}", Self::TITLE));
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
                self.command(i, key);
            }
        }
        el.set_control_flow(ControlFlow::Poll);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}
