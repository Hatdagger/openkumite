//! VF4's three-button touch pad. Finger ownership is retained until release;
//! moving or cancelling one finger never releases another finger's button.
use std::collections::{HashMap, HashSet};
use winit::{event::TouchPhase, keyboard::KeyCode};

#[derive(Default)]
pub struct Pad {
    fingers: HashMap<u64, Vec<KeyCode>>,
}

fn controls(w: f32, h: f32, data: bool) -> Vec<(egui::Rect, &'static str, KeyCode)> {
    use egui::{pos2, vec2, Rect};
    use KeyCode::*;
    let unit = (h / 7.5).min(w / 13.0);
    let at = |x, y| Rect::from_center_size(pos2(x, y), vec2(unit * 0.92, unit * 0.92));
    let (x, y) = (unit * 2.0, h - unit * 2.0);
    let mut out = vec![
        (at(x - unit, y), "◀", ArrowLeft),
        (at(x + unit, y), "▶", ArrowRight),
        (at(x, y - unit), "▲", ArrowUp),
        (at(x, y + unit), "▼", ArrowDown),
        (at(w - unit * 3.5, y), "G", KeyJ),
        (at(w - unit * 2.3, y - unit), "P", KeyK),
        (at(w - unit * 1.1, y), "K", KeyL),
        (Rect::from_center_size(pos2(w * 0.5, h - unit * 0.65), vec2(unit * 2.0, unit * 0.65)), "START", Enter),
    ];
    if data {
        out.push((Rect::from_center_size(pos2(w * 0.5, unit * 0.5), vec2(unit * 2.0, unit * 0.65)), "GAME DATA", F10));
    }
    out
}

impl Pad {
    pub fn clear(&mut self) {
        self.fingers.clear();
    }
    fn held(&self) -> HashSet<KeyCode> {
        self.fingers.values().flatten().copied().collect()
    }
    pub fn finger(&mut self, id: u64, phase: TouchPhase, point: egui::Pos2, size: [f32; 2], data: bool) -> Vec<(KeyCode, bool)> {
        let before = self.held();
        match phase {
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.fingers.remove(&id);
            }
            TouchPhase::Started | TouchPhase::Moved => {
                let keys = controls(size[0], size[1], data).into_iter().filter(|(r, _, _)| r.contains(point)).map(|(_, _, k)| k).collect();
                self.fingers.insert(id, keys);
            }
        }
        let after = self.held();
        before.difference(&after).map(|&k| (k, false)).chain(after.difference(&before).map(|&k| (k, true))).collect()
    }
    pub fn draw(ctx: &egui::Context, data: bool) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("vf4_touch")));
        for (r, label, key) in controls(screen.width(), screen.height(), data) {
            p.rect_filled(r, 8.0, egui::Color32::from_black_alpha(100));
            p.rect_stroke(r, 8.0, egui::Stroke::new(1.5, egui::Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
            let angle = match key {
                KeyCode::ArrowRight => Some(0.0_f32),
                KeyCode::ArrowDown => Some(std::f32::consts::FRAC_PI_2),
                KeyCode::ArrowLeft => Some(std::f32::consts::PI),
                KeyCode::ArrowUp => Some(-std::f32::consts::FRAC_PI_2),
                _ => None,
            };
            if let Some(a) = angle {
                let points = [[0.22, 0.0], [-0.16, 0.22], [-0.16, -0.22]].map(|[x, y]| r.center() + egui::vec2(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos()) * r.height());
                p.add(egui::Shape::convex_polygon(points.to_vec(), egui::Color32::WHITE, egui::Stroke::NONE));
            } else {
                p.text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(r.height() * 0.32), egui::Color32::WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelling_one_finger_preserves_another_on_the_same_button() {
        let mut p = Pad::default();
        let r = controls(960.0, 720.0, false).into_iter().find(|(_, _, k)| *k == KeyCode::KeyK).unwrap().0;
        let touch = |p: &mut Pad, id, phase| p.finger(id, phase, r.center(), [960.0, 720.0], false);
        assert_eq!(touch(&mut p, 1, TouchPhase::Started), vec![(KeyCode::KeyK, true)]);
        assert!(touch(&mut p, 2, TouchPhase::Started).is_empty());
        assert!(touch(&mut p, 1, TouchPhase::Cancelled).is_empty());
        assert_eq!(touch(&mut p, 2, TouchPhase::Ended), vec![(KeyCode::KeyK, false)]);
    }
}
