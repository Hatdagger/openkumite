//! Action File dialogs reuse the converted LibWindow font and artwork.
use super::*;
use kumite_game::virtua_fighter::vf4::training_files::{Files, Page};

impl Front {
    pub(super) fn draw_action_files(&mut self, ctx: &egui::Context, files: &Files) {
        let screen = crate::art::Screen::fit(ctx.content_rect()).rect;
        let at = |x, y| pos2(screen.left() + x * screen.width() / 512.0, screen.top() + y * screen.height() / 448.0);
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(100));
        if files.page == Page::Comment {
            self.window(ctx, [50.0, 92.0, 494.0, 299.0]);
            self.window(ctx, [50.0, 299.0, 494.0, 407.0]);
            for (y, row) in files.keyboard.iter().enumerate() {
                for (x, &c) in row.iter().enumerate() {
                    if c == '　' {
                        continue;
                    }
                    let label = match c {
                        '￥' => "BS".into(),
                        '£' => "CLR".into(),
                        '→' => "SPC".into(),
                        '〒' => "END".into(),
                        c => c.to_string(),
                    };
                    let (left, top) = (72.0 + x as f32 * 19.0, 122.0 + y as f32 * 22.0);
                    let chosen = files.key == [x, y];
                    if chosen {
                        painter.rect_filled(Rect::from_min_max(at(left - 2.0, top), at(left + if x == 18 { 44.0 } else { 20.0 }, top + 22.0)), 0.0, Color32::WHITE);
                    }
                    self.font_text_at(ctx, if x == 18 { "uf_message" } else { "kanji_com" }, &label, [left, top], 0.0, if chosen { Color32::BLACK } else { Color32::WHITE });
                }
            }
            painter.line_segment([at(58.0, 254.0), at(486.0, 254.0)], egui::Stroke::new(2.0, Color32::WHITE));
            self.font_text_at(ctx, "kanji_com", &files.comment, [72.0, 264.0], 0.0, Color32::WHITE);
            self.font_line(ctx, "uf_message", 103, [66.0, 313.0], 0.0, Color32::WHITE);
        } else if files.page == Page::Overwrite {
            self.window(ctx, [110.0, 150.0, 446.0, 271.0]);
            let message = self.personal_text["strings"][145].as_str().unwrap_or("Overwrite %s?").replacen("%s", "", 1).replacen("%s", "Action File", 1);
            self.font_text_at(ctx, "uf_message", &message, [278.0, 164.0], 0.5, Color32::WHITE);
            for (i, text) in ["Yes", "No"].iter().enumerate() {
                let y = 192.0 + i as f32 * 22.0;
                if files.selected == i {
                    painter.rect_filled(Rect::from_min_max(at(122.0, y), at(434.0, y + 22.0)), 0.0, Color32::from_white_alpha(170));
                }
                self.font_text_at(ctx, "uf_message", text, [278.0, y], 0.5, if files.selected == i { Color32::BLACK } else { Color32::WHITE });
            }
        } else {
            self.window(ctx, [82.0, 92.0, 450.0, 200.0]);
            self.window(ctx, [82.0, 200.0, 450.0, 299.0]);
            self.window(ctx, [82.0, 299.0, 450.0, 407.0]);
            let save = files.page == Page::Save;
            let count = files.saved.len() + usize::from(save);
            let start = files.selected.saturating_sub(2).min(count.saturating_sub(3));
            for index in start..count.min(start + 3) {
                let y = 108.0 + (index - start) as f32 * 22.0;
                let selected = index == files.selected;
                if selected {
                    painter.rect_filled(Rect::from_min_max(at(94.0, y), at(438.0, y + 22.0)), 0.0, Color32::from_white_alpha(170));
                }
                let enabled = files.enabled(index);
                let color = if !enabled {
                    Color32::from_gray(105)
                } else if selected {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                };
                if save && index == 0 {
                    self.font_line(ctx, "uf_message", 65, [98.0, y], 0.0, color);
                } else if let Some(file) = files.saved.get(index - usize::from(save)) {
                    self.font_text_at(ctx, "kanji_com", &file.comment, [98.0, y], 0.0, color);
                }
            }
            if files.saved.is_empty() {
                self.font_line(ctx, "uf_message", 99, [98.0, if save { 130.0 } else { 108.0 }], 0.0, Color32::WHITE);
            }
            if save && files.selected == 0 {
                self.font_line(ctx, "uf_message", 80, [98.0, 216.0], 0.0, Color32::WHITE);
            } else if let Some(file) = files.selected.checked_sub(usize::from(save)).and_then(|i| files.saved.get(i)) {
                let name = self.training_text["strings"][252 + file.clip.character].as_str().unwrap_or("").to_owned();
                self.font_text_at(ctx, "trn_free", &name, [98.0, 216.0], 0.0, Color32::WHITE);
            }
            let message =
                if save { self.personal_text["strings"][114].as_str().unwrap_or("Select a %s to overwrite.").replace("%s", "Action File") } else { "Select an Action File to load.".to_owned() };
            self.font_text_at(ctx, "uf_message", &message, [98.0, 313.0], 0.0, Color32::WHITE);
        }
    }
}
