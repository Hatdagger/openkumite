//! Controller access shared by the launcher, menu mappings and raw console layouts.
pub(crate) mod devices;
#[cfg_attr(target_arch = "wasm32", path = "web.rs")]
#[cfg_attr(target_os = "android", path = "android.rs")]
#[cfg_attr(not(any(target_arch = "wasm32", target_os = "android")), path = "desktop.rs")]
pub(crate) mod gamepad;
pub(crate) mod gamepads;
mod pad_layout;

/// Physical ports exposed by the current local modes. Network rosters use the negotiated size.
pub(crate) use kumite_catalog::MAX_PLAYERS as LOCAL_PORTS;

#[cfg(target_arch = "wasm32")]
fn browser_pads() -> Option<js_sys::Array> {
    web_sys::window()?.navigator().get_gamepads().ok()
}

/// The page can bind Start for a raw device. A negative value means the
/// browser is learning a button, so the press must not reach the game.
#[cfg(target_arch = "wasm32")]
fn browser_buttons(pad: &web_sys::Gamepad) -> Vec<bool> {
    use wasm_bindgen::JsCast;
    let mut buttons: Vec<_> = pad.buttons().iter().map(|b| b.dyn_into::<web_sys::GamepadButton>().is_ok_and(|b| b.pressed())).collect();
    if pad.mapping() != web_sys::GamepadMappingType::Standard
        && let Some(start) = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"__okRawStart".into()).ok()).and_then(|o| js_sys::Reflect::get_u32(&o, pad.index()).ok()).and_then(|b| b.as_f64())
    {
        pad_layout::map_raw_start(&mut buttons, start as i32);
    }
    buttons
}

#[cfg(not(target_arch = "wasm32"))]
type Hub = std::rc::Rc<std::cell::RefCell<Controllers>>;

#[cfg(not(target_arch = "wasm32"))]
struct Controllers {
    gilrs: Option<gilrs::Gilrs>,
    /// the user's `gamecontrollerdb.txt` and `SDL_GAMECONTROLLERCONFIG`, checked (which mapping a pad got)
    user: pad_layout::UserMappings,
    env: pad_layout::UserMappings,
    slots: devices::PadSlots<gilrs::GamepadId>,
}

// The active screen drains the event queue. Keep assignments while switching screens,
// and release the OS handle as soon as the last screen closes.
#[cfg(not(target_arch = "wasm32"))]
fn controllers() -> Hub {
    thread_local! {
        static HUB: std::cell::RefCell<std::rc::Weak<std::cell::RefCell<Controllers>>> = Default::default();
    }
    HUB.with(|cached| {
        if let Some(hub) = cached.borrow().upgrade() {
            return hub;
        }
        let path = kumite_assets::console::platform::storage::pad_mappings_path();
        let user = match kumite_assets::console::platform::storage::read_pad_mappings() {
            None => pad_layout::UserMappings::default(),
            Some(Err(e)) => {
                log::warn!("gamepads: could not read {}: {e}", path.display());
                pad_layout::UserMappings::default()
            }
            Some(Ok(text)) => {
                let m = pad_layout::UserMappings::parse(&text, pad_layout::SDL_PLATFORM);
                for (line, e) in &m.errors {
                    log::warn!("gamepads: {}:{line}: {e}; line not used", path.display());
                }
                log::info!("gamepads: {} mapping(s) for {} from {} ({} for other systems left out)", m.pads.len(), pad_layout::SDL_PLATFORM, path.display(), m.other_platforms);
                m
            }
        };
        let env = std::env::var("SDL_GAMECONTROLLERCONFIG").map(|t| pad_layout::UserMappings::parse(&t, pad_layout::SDL_PLATFORM)).unwrap_or_default();
        for (line, e) in &env.errors {
            log::warn!("gamepads: SDL_GAMECONTROLLERCONFIG line {line}: {e}; gilrs will not use it");
        }
        // gilrs adds its bundled database and then SDL_GAMECONTROLLERCONFIG over these: a line of the user's file
        // counts for the pads the database does not know
        let gilrs = gilrs::GilrsBuilder::new().add_mappings(&user.text).build().map_err(|e| log::warn!("gamepads unavailable: {e}")).ok();
        let hub = std::rc::Rc::new(std::cell::RefCell::new(Controllers { gilrs, user, env, slots: Default::default() }));
        *cached.borrow_mut() = std::rc::Rc::downgrade(&hub);
        hub
    })
}
