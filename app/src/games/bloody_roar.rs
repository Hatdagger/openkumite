//! The three Bloody Roar entries share OpenKumite's window, winit event loop and Game data screen.
//! Bloody Roar creates its own graphics surface only after the launcher has released its surface.
use kumite_catalog::Game;
use kumite_game::bloody_roar;
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

pub struct Play {
    game: Game,
    root: PathBuf,
    args: Vec<String>,
    pub window: Option<Arc<Window>>,
    pub message: Option<String>,
    player: Option<bloody_roar::Player>,
    #[cfg(target_os = "android")]
    pub suspended: bool,
    pub game_data: bool,
}
impl Play {
    pub fn new(game: Game, root: PathBuf, args: Vec<String>) -> Self {
        Self {
            game,
            root,
            args,
            #[cfg(target_os = "android")]
            suspended: false,
            window: None,
            message: None,
            player: None,
            game_data: false,
        }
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
        #[cfg(target_os = "android")]
        {
            self.suspended = false;
        }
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
        let part = self.game.part();
        w.set_title(&format!("OpenKumite · {}", part.name()));
        // Keep the original save directory for existing players.
        #[cfg(not(target_arch = "wasm32"))]
        bloody_roar::platform::storage::set_host_dir(crate::save::save_dir().join("beast"));
        match bloody_roar::Player::new(w, &self.root, part.kind(), &self.args) {
            Ok(p) => self.player = Some(p),
            Err(e) => {
                self.message = Some(e);
                self.game_data = true;
            }
        }
    }
    fn suspended(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        {
            self.suspended = true;
        }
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

#[cfg(test)]
mod tests {
    use super::super::Session;
    use super::*;

    #[test]
    fn selected_title_survives_until_resume_and_errors_return_to_game_data() -> anyhow::Result<()> {
        for game in [Game::Br1, Game::Br2, Game::Br3] {
            let mut session = Session::start(game, "packs".into(), &[], None)?.ok_or_else(|| anyhow::anyhow!("missing player"))?;
            assert!(session.return_to_data().is_none());
            let Session::BloodyRoar(play) = &mut session else { anyhow::bail!("wrong session for {game:?}") };
            assert_eq!(play.game, game);
            play.game_data = true;
            play.message = Some("missing pack".into());
            let back = session.return_to_data().ok_or_else(|| anyhow::anyhow!("lost return request"))?;
            assert!(back.renderer.is_none());
            assert_eq!(back.message.as_deref(), Some("missing pack"));
        }
        Ok(())
    }
}
