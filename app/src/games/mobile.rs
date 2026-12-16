//! Window and pad events shared by the portable match hosts.
use winit::window::Window;

#[cfg(target_arch = "wasm32")]
pub fn page(window: Option<&Window>, previous: &mut [f64; 2]) {
    if let (Some(w), Some(page)) = (window, web_sys::window())
        && let (Some(cw), Some(ch)) = (page.inner_width().ok().and_then(|v| v.as_f64()), page.inner_height().ok().and_then(|v| v.as_f64()))
        && *previous != [cw, ch]
        && cw > 0.
        && ch > 0.
    {
        *previous = [cw, ch];
        let _ = w.request_inner_size(winit::dpi::LogicalSize::new(cw, ch));
    }
}

#[cfg(target_os = "android")]
pub fn input(pads: &mut crate::gamepad::Gamepads, w: Option<&Window>, event: &winit::event::WindowEvent) -> bool {
    use winit::event::{ElementState, WindowEvent};
    match event {
        WindowEvent::KeyboardInput { device_id, event, .. } if event.physical_key != crate::android::BACK => {
            pads.key(*device_id, event.physical_key, event.state == ElementState::Pressed, event.repeat)
        }
        WindowEvent::Touch(t) if w.is_some() => {
            let Some(w) = w else { return false };
            let size = w.inner_size();
            pads.finger(t.id, t.phase, t.location.x as f32, t.location.y as f32, size.width as f32, size.height as f32, w.scale_factor() as f32)
        }
        _ => false,
    }
}
#[cfg(target_os = "android")]
pub fn draw(pads: &crate::gamepad::Gamepads, ctx: &egui::Context, size: [u32; 2]) {
    if pads.touch.shown {
        pads.touch.draw(ctx, size[0] as f32, size[1] as f32);
    }
}
