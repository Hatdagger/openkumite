use egui::{pos2, vec2, Align2, Color32, FontId, Rect};
use kumite_game::tobal2::fight::{Fight, HEALTH, NAMES};
pub fn draw(ctx: &egui::Context, f: &Fight, vs: bool, paused: bool, ready: bool, cam: &kumite_render::Camera) {
    let r = ctx.content_rect();
    let s = (r.width() / 1280.).min(r.height() / 720.);
    let p = ctx.layer_painter(egui::LayerId::background());
    let c = r.center();
    if let Some((point, blocked, t)) = f.flash {
        let clip = cam.projection(r.aspect_ratio()) * cam.view() * (point * kumite_game::tobal2::rig::SCALE).extend(1.);
        if clip.w > 0. {
            let pos = c + vec2(clip.x * r.width(), -clip.y * r.height()) * (0.5 / clip.w);
            let age = 1. - t as f32 / 10.;
            let tint = if blocked { Color32::from_rgb(125, 216, 255) } else { Color32::from_rgb(255, 194, 60) };
            for i in 0..12 {
                let a = i as f32 * std::f32::consts::TAU / 12.;
                let dir = vec2(a.cos(), a.sin()) * s;
                let extent = if i % 2 == 0 { 72. } else { 46. };
                let head = pos + dir * (extent * (0.3 + age));
                let tail = pos + dir * (extent * age);
                p.line_segment([tail, head], egui::Stroke::new(5. * s * (1. - age), tint));
            }
            p.circle_filled(pos, 12. * s * (1. - age), Color32::WHITE);
        }
    }
    let y = r.top() + 48. * s;
    let text = |x, y, align, label: &str, size, color| {
        p.text(pos2(x, y), align, label, FontId::proportional(size * s), color);
    };
    let white = Color32::WHITE;
    let bg = Color32::from_rgb(26, 31, 46);
    for (i, player) in f.players.iter().enumerate() {
        let sign = if i == 0 { -1. } else { 1. };
        let x = c.x + sign * 319. * s;
        let bar = Rect::from_center_size(pos2(x, y), vec2(496. * s, 25. * s));
        p.rect_filled(bar.expand(2. * s), 3., white);
        p.rect_filled(bar, 2., bg);
        let w = bar.width() * player.hp as f32 / HEALTH as f32;
        let anchor = x + sign * (bar.width() - w) * 0.5;
        let color = if i == 0 { Color32::from_rgb(242, 99, 45) } else { Color32::from_rgb(16, 183, 190) };
        p.rect_filled(Rect::from_center_size(pos2(anchor, y), vec2(w, bar.height())), 0., color);
        let align = if i == 0 { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
        let label = format!(
            "{}    {}",
            NAMES[i],
            if i == 0 {
                "1P"
            } else if vs {
                "2P"
            } else {
                "CPU"
            }
        );
        let tx = x + sign * 248. * s;
        text(tx + s, y + 34. * s, align, &label, 21., bg);
        text(tx, y + 32. * s, align, &label, 21., white);
    }
    p.rect_filled(Rect::from_center_size(pos2(c.x, y), vec2(114. * s, 64. * s)), 5., bg);
    text(c.x, y, Align2::CENTER_CENTER, &format!("{:02}", 60 - f.ticks / 60), 40., white);
    if !ready {
        let y = r.bottom() - 55. * s;
        p.rect_filled(Rect::from_center_size(pos2(c.x, y), vec2(810. * s, 80. * s)), 6., Color32::from_black_alpha(190));
        text(c.x, y - 15. * s, Align2::CENTER_CENTER, if vs { "LOCAL VERSUS    ·    Move or attack to begin" } else { "Move or attack to begin    ·    P2 START to join" }, 23., white);
        #[cfg(not(target_os = "android"))]
        text(c.x, y + 15. * s, Align2::CENTER_CENTER, "WASD   Move      F   Mid      G   High      V   Low      B   Guard      TAB   CPU / 2P", 17., white);
        return;
    }
    let label = if paused {
        "PAUSED".to_string()
    } else if f.ended != 0 {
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
