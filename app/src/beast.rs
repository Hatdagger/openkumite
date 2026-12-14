//! The three Bloody Roar entries share OpenKumite's window, winit event loop and Game data screen.
//! Beast creates its own graphics surface only after the launcher has released its surface.
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

pub fn selected() -> bool {
    matches!(crate::save::main_game().as_deref(), Some("br1" | "br2" | "br3"))
}

pub struct Play {
    root: PathBuf,
    args: Vec<String>,
    pub window: Option<Arc<Window>>,
    pub message: Option<String>,
    player: Option<kumite_beast::Player>,
    pub game_data: bool,
}
impl Play {
    pub fn new(root: PathBuf, args: Vec<String>) -> Self {
        Self { root, args, window: None, message: None, player: None, game_data: false }
    }
    fn sync(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if crate::gamedata::web::open_asked() {
            self.game_data = true;
        }
        if let Some(p) = &mut self.player {
            if p.returning() {
                self.game_data = true;
                self.message = p.message();
            }
        }
    }
}

impl ApplicationHandler for Play {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(player) = &mut self.player {
            player.resumed(el);
            return;
        }
        let w = match &self.window {
            Some(w) => w.clone(),
            None => {
                let attrs = Window::default_attributes().with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
                #[cfg(target_arch = "wasm32")]
                let attrs = winit::platform::web::WindowAttributesExtWebSys::with_append(attrs, true);
                match el.create_window(attrs) {
                    Ok(w) => Arc::new(w),
                    Err(e) => {
                        log::error!("No window: {e}");
                        el.exit();
                        return;
                    }
                }
            }
        };
        self.window = Some(w.clone());
        let game = crate::save::main_game().unwrap_or_default();
        w.set_title(match game.as_str() {
            "br1" => "OpenKumite · Bloody Roar",
            "br3" => "OpenKumite · Bloody Roar 3",
            _ => "OpenKumite · Bloody Roar 2",
        });
        #[cfg(not(target_arch = "wasm32"))]
        kumite_beast::platform::storage::set_host_dir(crate::save::save_dir().join("beast"));
        match kumite_beast::Player::new(w, &self.root, &game, &self.args) {
            Ok(p) => self.player = Some(p),
            Err(e) => {
                self.message = Some(e);
                self.game_data = true;
            }
        }
    }
    fn suspended(&mut self, el: &ActiveEventLoop) {
        if let Some(p) = &mut self.player {
            p.suspended(el);
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(p) = &mut self.player {
            p.window_event(el, id, event);
        }
        self.sync();
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(p) = &mut self.player {
            p.about_to_wait(el);
        }
        self.sync();
    }
}
