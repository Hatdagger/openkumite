//! One active game session, shared by desktop, browser and Android.
//! Platform launchers retain their own disc pickers and Game data screens.

pub mod bloody_roar;
pub(crate) mod crossover;
pub(crate) mod dead_or_alive;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub(crate) mod mobile;
mod native;
pub(crate) mod soulcalibur2;
pub(crate) mod tekken;
pub(crate) mod tobal2;
mod versus;
pub(crate) mod virtua_fighter;

use crate::gamepad::Gamepads;
use anyhow::Result;
use kumite_catalog::{Family, Game};
use kumite_render::Renderer;
use std::{path::PathBuf, sync::Arc};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

/// Borrow the launcher's resources so a failed load can give them back.
pub(crate) struct Launcher<'a> {
    pub event_loop: &'a ActiveEventLoop,
    pub window: &'a mut Option<Arc<Window>>,
    pub renderer: &'a mut Option<Renderer>,
    pub gamepads: &'a mut Option<Gamepads>,
}

impl Launcher<'_> {
    /// Keep the window in Game data until the new session owns a complete surface.
    fn surface(&mut self) -> Result<(Arc<Window>, Renderer)> {
        let window = self.window.as_ref().ok_or_else(|| anyhow::anyhow!("The game window is unavailable"))?;
        let renderer = self.renderer.take().ok_or_else(|| anyhow::anyhow!("The renderer is not ready"))?;
        Ok((window.clone(), renderer))
    }
}

pub(crate) struct ReturnToData {
    pub window: Option<Arc<Window>>,
    pub renderer: Option<Renderer>,
    pub message: Option<String>,
    #[cfg(target_os = "android")]
    pub suspended: bool,
}

pub(crate) enum Session {
    Tekken(Box<crate::App>),
    BloodyRoar(Box<bloody_roar::Play>),
    VirtuaFighter(Box<virtua_fighter::vf4front::Play>),
    DeadOrAlive(Box<dead_or_alive::doa2play::Play>),
    Tobal(Box<tobal2::Play>),
    Soulcalibur(Box<soulcalibur2::Play>),
}

// Keep each game's large temporary values out of the other games' startup
// stacks. Tekken's first render also needs room for the shader compiler.
#[inline(never)]
fn start_native<G>(launcher: Option<Launcher<'_>>, create: impl FnOnce() -> Result<native::Host<G>>) -> Result<Box<native::Host<G>>>
where
    native::Host<G>: native::Runtime,
{
    let mut app = Box::new(create()?);
    if let Some(mut l) = launcher {
        let (w, r) = l.surface()?;
        app.attach(w, r);
    }
    Ok(app)
}

impl Session {
    /// Cold start and Play use the same selection. A completed batch command returns None.
    pub fn start(game: Game, root: PathBuf, args: &[String], launcher: Option<Launcher<'_>>) -> Result<Option<Self>> {
        let session = match game.family() {
            Family::Tekken => {
                let Some(mut app) = crate::new_tekken(game, root, args.to_vec())? else { return Ok(None) };
                if let Some(mut l) = launcher {
                    let (w, r) = l.surface()?;
                    w.set_title("OpenKumite");
                    app.start(l.event_loop, w, r);
                    app.take_window();
                }
                Self::Tekken(app)
            }
            Family::BloodyRoar => {
                let mut play = Box::new(bloody_roar::Play::new(game, root, args.to_vec()));
                if let Some(mut l) = launcher {
                    let (w, r) = l.surface()?;
                    play.window = Some(w);
                    play.renderer = Some(r);
                    play.resumed(l.event_loop);
                }
                Self::BloodyRoar(play)
            }
            Family::VirtuaFighter => {
                use virtua_fighter::vf4front::Play;
                let play = if let Some(mut l) = launcher {
                    let (w, r) = l.surface()?;
                    // Keep device order and consume the held Play press before the title screen.
                    let mut pads = l.gamepads.take().unwrap_or_else(Gamepads::new);
                    pads.frame_pads(&Default::default());
                    let mut app = Box::new(Play::with_gamepads(&root, args, pads));
                    if let Err(e) = app.attach(w, r) {
                        *l.gamepads = Some(app.gamepads);
                        *l.renderer = app.renderer.take();
                        return Err(e);
                    }
                    app
                } else {
                    Box::new(Play::new(&root, args))
                };
                Self::VirtuaFighter(play)
            }
            Family::DeadOrAlive => {
                let mut app = Box::new(dead_or_alive::doa2play::Play::new(&root, args));
                if let Some(mut l) = launcher {
                    let (w, r) = l.surface()?;
                    app.attach(w, r);
                }
                Self::DeadOrAlive(app)
            }
            Family::Tobal => Self::Tobal(start_native(launcher, || tobal2::Play::new(&root, args))?),
            Family::Soulcalibur => Self::Soulcalibur(start_native(launcher, || soulcalibur2::Play::new(&root, args))?),
        };
        Ok(Some(session))
    }

    pub fn return_to_data(&mut self) -> Option<ReturnToData> {
        match self {
            Self::Tekken(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.renderer.take(),
                message: app.data_message.take(),
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),
            Self::BloodyRoar(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.take_renderer(),
                message: app.message.take(),
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),
            Self::VirtuaFighter(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.renderer.take(),
                message: None,
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),
            Self::DeadOrAlive(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.renderer.take(),
                message: app.message.take(),
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),
            Self::Tobal(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.renderer.take(),
                message: app.message.take(),
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),

            Self::Soulcalibur(app) if app.game_data => Some(ReturnToData {
                window: app.window.take(),
                renderer: app.renderer.take(),
                message: app.message.take(),
                #[cfg(target_os = "android")]
                suspended: app.suspended,
            }),
            _ => None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn result(&mut self) -> Result<()> {
        match self {
            Self::VirtuaFighter(app) => app.result(),
            Self::DeadOrAlive(app) => app.result(),
            Self::Tobal(app) => app.result(),
            Self::Soulcalibur(app) => app.result(),
            _ => Ok(()),
        }
    }

    fn handler(&mut self) -> &mut dyn ApplicationHandler {
        match self {
            Self::Tekken(app) => app.as_mut(),
            Self::BloodyRoar(app) => app.as_mut(),
            Self::VirtuaFighter(app) => app.as_mut(),
            Self::DeadOrAlive(app) => app.as_mut(),
            Self::Tobal(app) => app.as_mut(),
            Self::Soulcalibur(app) => app.as_mut(),
        }
    }
}

impl ApplicationHandler for Session {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.handler().resumed(el);
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.handler().suspended(el);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.handler().window_event(el, id, event);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.handler().about_to_wait(el);
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.handler().exiting(el);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tekken_entries_finish_batch_commands_without_opening_a_window() -> Result<()> {
        let args = ["openkumite".into(), "--help".into()];
        for game in [Game::T3, Game::Ttt, Game::T4] {
            assert!(Session::start(game, PathBuf::new(), &args, None)?.is_none());
        }
        Ok(())
    }
}
