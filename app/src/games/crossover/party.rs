//! Shared framing and individually labelled meters for local group matches.
use super::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect};

pub(super) fn camera(cam: &mut Camera, party: &Party, g: &Match, aspect: f32) {
    let x = g.screen_right;
    let z = x.cross(Vec3::Y);
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for i in 0..party.count() {
        if party.out[i] {
            continue;
        }
        let v = party.view(g, i);
        let at = v.position;
        let local = Vec3::new(at.dot(x), at.y, at.dot(z));
        lo = lo.min(local);
        hi = hi.max(local);
    }
    if lo.x > hi.x {
        return;
    }
    let mid = lo.lerp(hi, 0.5);
    let span = hi - lo;
    let half = (0.5 * cam.fov_y).tan();
    let focus = x * mid.x + Vec3::Y * (mid.y + 1.19) + z * mid.z;
    let dist = (1.71 + span.y * 0.5 + span.z * 0.16).max((span.x * 0.5 + 1.05) / aspect.max(0.1)) / half + span.z * 0.5;
    cam.eye = focus + (z + Vec3::Y * 0.32).normalize() * dist.max(4.7);
    cam.target = focus;
    cam.cutaway = Some(([focus - x * (0.5 * span.x), focus + x * (0.5 * span.x)], 0.6));
    cam.cutaway_all = true;
}
pub(super) fn hud(ctx: &egui::Context, g: &Match, party: &Party, names: &[String; 2], guests: &[(Body, String)], paused: bool) {
    let screen = crate::hud::play_area(ctx);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("party-bars")));
    let s = (screen.width() / 640.).min(screen.height() / 360.);
    let center = screen.center().x;
    let gold = Color32::from_rgb(255, 210, 82);
    let bg = Color32::from_black_alpha(205);
    let top = screen.top() + 10. * s;
    let text = |x, y, where_, label: String, size, col| {
        p.text(pos2(x, y), where_, label, FontId::proportional(size * s), col);
    };
    let bar_w = screen.width() * 0.41;
    for i in 0..party.count() {
        let name = if i < 2 { &names[i] } else { &guests[i - 2].1 };
        let health = party.health(g, i);
        let c = if health == 0 { Color32::GRAY } else { crate::gamedata::cross::color(i) };
        let left = i % 2 == 0;
        let y = top + 36. * s * (i / 2) as f32;
        let x = if left { center - 29. * s - bar_w } else { center + 29. * s };
        let bar = |w: f32, h: f32, dy: f32| Rect::from_min_size(pos2(if left { x } else { x + bar_w * (1. - w) }, y + dy * s), vec2(bar_w * w, h * s));
        p.rect_filled(bar(1., 32., 0.), 3., bg);
        p.rect_filled(bar(1., 8., 16.), 0., Color32::from_rgb(65, 34, 43));
        p.rect_filled(bar(health as f32 / 10000., 8., 16.), 0., c);
        let side = party.rules.side(i);
        let label = if party.rules == Rules::Teams {
            if side == 0 {
                "A  "
            } else {
                "B  "
            }
        } else {
            ""
        };
        text(x + 4. * s, y + 8. * s, Align2::LEFT_CENTER, format!("{label}P{}   {name}", i + 1), 10., c);
        text(x + bar_w - 4. * s, y + 8. * s, Align2::RIGHT_CENTER, if health == 0 { "OUT".into() } else { format!("{} / {}", party.wins[side], g.rounds) }, 9., Color32::WHITE);
        let gauge = match party.fighter(g, i) {
            Fighter::Psx(b) => Some(f32::from(b.gauge()) / 15360.),
            Fighter::BloodyRoar(b) => Some(b.energy() as f32 / kumite_game::crossover::br3::FULL as f32),
            _ => None,
        };
        if let Some(f) = gauge {
            p.rect_filled(bar(1., 4., 26.), 0., Color32::DARK_GRAY);
            p.rect_filled(bar(f.clamp(0., 1.), 4., 26.), 0., gold);
        }
    }
    p.rect_filled(Rect::from_center_size(pos2(center, top + 17. * s), vec2(49., 34.) * s), 3., bg);
    text(center, top + 16. * s, Align2::CENTER_CENTER, g.clock.div_ceil(60).to_string(), 23., gold);
    let title = if paused {
        "PAUSED".to_owned()
    } else {
        match g.phase {
            CrossPhase::Ready => "READY".to_owned(),
            CrossPhase::Fight if g.phase_frame < 30 => "FIGHT".to_owned(),
            CrossPhase::Ko | CrossPhase::Over => match party.winner {
                None => "DRAW".into(),
                Some(side) if party.rules == Rules::Teams => format!("TEAM {} WINS", if side == 0 { "A" } else { "B" }),
                Some(seat) => format!("P{} WINS", seat + 1),
            },
            _ => return,
        }
    };
    text(center, screen.center().y, Align2::CENTER_CENTER, title, 30., gold);
    if g.phase == CrossPhase::Over {
        text(center, screen.center().y + 32. * s, Align2::CENTER_CENTER, "START   Rematch       SELECT   Fighters".into(), 12., Color32::WHITE)
    }
}
