use super::raster::{Frame, Page};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect};
use kumite_game::tobal2::fight::{Fight, HEALTH, NAMES};
use ok_tobal2_converter::vram::Vram;
pub fn controls(ctx: &egui::Context, f: &Fight, vs: bool, paused: bool, ready: bool, r: Rect) {
    let s = (r.width() / 1280.).min(r.height() / 720.);
    let p = ctx.layer_painter(egui::LayerId::background());
    let c = r.center();
    let text = |x, y, align, label: &str, size, color| {
        p.text(pos2(x, y), align, label, FontId::proportional(size * s), color);
    };
    let white = Color32::WHITE;
    if !ready && vs {
        let y = r.top() + 198. * s;
        p.rect_filled(Rect::from_center_size(pos2(c.x, y), vec2(810. * s, 80. * s)), 6., Color32::from_black_alpha(190));
        text(c.x, y - 15. * s, Align2::CENTER_CENTER, "LOCAL VERSUS", 23., white);
        #[cfg(not(target_os = "android"))]
        text(c.x, y + 15. * s, Align2::CENTER_CENTER, "WASD   Move      F   Mid      G   High      V   Low      B   Guard      TAB   CPU / 2P", 17., white);
        return;
    }
    let label = if paused {
        "PAUSED".to_string()
    } else if f.ended > 75 || f.ring_out || f.ticks >= 3600 {
        let reason = if f.ring_out {
            "RING OUT"
        } else if f.ticks >= 3600 {
            "TIME"
        } else {
            "K.O."
        };
        f.winner.map_or("DRAW".to_string(), |i| format!("{reason}    {} WINS", NAMES[i]))
    } else {
        return;
    };
    p.rect_filled(Rect::from_center_size(c, vec2(r.width(), 126. * s)), 0., Color32::from_black_alpha(196));
    text(c.x, c.y - 17. * s, Align2::CENTER_CENTER, &label, 40., white);
    text(c.x, c.y + 30. * s, Align2::CENTER_CENTER, if paused { "START   Resume      BACK   Game data" } else { "START   Rematch      BACK   Game data" }, 19., white);
}

// The match atlas uses 4-bit pages at (768,256) and (832,256).
pub fn draw(out: &mut Frame, mem: &Vram, f: &Fight, ready: bool) {
    let letters = Page { page: 28, clut: 349 * 64 + 51 };
    let white = [128; 3];
    let atlas = |x: u16, y: u16| Page { page: 29, clut: y * 64 + x / 16 };
    for (i, player) in f.players.iter().enumerate() {
        let x = 22 + 270 * i;
        for j in 0..4 {
            out.rect([x + j, 50 + j, 198 - 2 * j, 1], [49; 3]);
            out.rect([x + j, 51 + j, 1, 18 - 2 * j], [99; 3]);
            out.rect([x + 197 - j, 51 + j, 1, 18 - 2 * j], [123; 3]);
            out.rect([x + j, 69 - j, 198 - 2 * j, 1], [206; 3]);
        }
        let x = x as i32 + 4;
        let health = player.hp.clamp(0, HEALTH) * 190 / HEALTH;
        // The PS1 repeats a 16-pixel texture window across each strip.
        let trail = (health + i32::from(player.stun)).min(190);
        for (width, u, clut) in [(trail, 96, 279), (health, 144, 276)] {
            let gap = if i == 1 { 0 } else { 190 - width };
            for dx in (0..width).step_by(16) {
                out.sprite(mem, atlas(880, clut), [x + gap + dx, 54], [u, 32], [16.min(width - dx), 12], white);
            }
        }
        for x in [[182, 200], [296, 314]][i] {
            out.sprite(mem, atlas(880, 288), [x, 72], [176, 0], [16, 16], white)
        }
        for (x, u, v, w) in [(0, 44, 40, 16), (17, 144, 75, 20), (32, 132, 56, 8), (38, 232, 56, 16)] {
            out.sprite(mem, letters, [160 + i as i32 * 140 + x, 34], [u, v], [w, 16], white)
        }
    }
    for (x, u, v) in [(26, 0, 56), (36, 88, 56), (47, 116, 75), (58, 140, 56), (68, 132, 56), (441, 32, 56), (452, 16, 75), (463, 0, 75), (474, 232, 56)] {
        out.sprite(mem, letters, [x, 72], [u, v], [if u == 132 { 8 } else { 16 }, 16], [255, 93, 13])
    }
    let time = 60_usize.saturating_sub(f.ticks as usize / 60);
    for (x, n) in [(226, time / 10), (258, time % 10)] {
        let uv = [[16, 48], [44, 48], [64, 48], [92, 48], [120, 48], [148, 48], [176, 48], [204, 48], [0, 88], [28, 88]][n];
        let w = if n == 1 { 20 } else { 28 };
        let x = x + (28 - w) / 2;
        for (dx, dy, tint) in [(1, 2, [157, 45, 49]), (0, 0, [255, 167, 0])] {
            out.sprite(mem, atlas(784, 349), [x + dx, 38 + dy], uv, [w, 40], tint);
        }
    }

    let caption: &[[i32; 5]] = if !ready {
        // READY
        &[[187, 29, 56, 212, 28], [215, 29, 0, 128, 28], [241, 29, 56, 88, 28], [269, 29, 212, 88, 28], [297, 28, 28, 0, 28]]
    } else if f.ended != 0 && f.ended <= 75 && !f.ring_out && f.ticks < 3600 {
        if f.players.iter().any(|p| p.hp == HEALTH) {
            // PERFECT
            &[[162, 29, 228, 168, 28], [190, 29, 0, 128, 28], [216, 29, 56, 212, 28], [244, 29, 40, 128, 28], [270, 29, 0, 128, 28], [296, 29, 184, 88, 28], [322, 29, 136, 212, 28]]
        } else {
            // K.O.
            &[[214, 29, 28, 168, 32], [246, 29, 104, 168, 12], [258, 29, 200, 168, 28], [286, 29, 104, 168, 12]]
        }
    } else {
        &[]
    };
    for &[x, page, u, v, w] in caption {
        out.sprite(mem, Page { page: page as u16, ..atlas(784, 349) }, [x, 216], [u as u8, v as u8], [w, 40], [55, 137, 255]);
    }
}

// The attack atlas stores a 16x16 spark. The disc draws multiple additive
// copies around contact. Use a stable spread so captures and replays agree.
pub fn impact(out: &mut Frame, mem: &Vram, x: i32, y: i32, blocked: bool, life: u8) {
    let age = 10 - life.min(10);
    for i in 0..32 {
        let angle = i as f32 * 2.39996;
        let r = (2. + f32::from(age) * 6.) * (0.35 + ((i * 17) % 11) as f32 * 0.065);
        let size = if i % 5 == 0 { 16 } else { 8 };
        let cx = x + (angle.cos() * r) as i32 - size / 2;
        let cy = y + (angle.sin() * r) as i32 - size / 2;
        let intensity = life.saturating_mul(12);
        let color = if blocked { [intensity / 2, intensity, intensity] } else { [intensity; 3] };
        out.spark(mem, [cx, cy], size, color);
    }
}
