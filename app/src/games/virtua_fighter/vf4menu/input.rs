//! Original training input artwork; clocks live in the VF4 simulation.
use super::*;
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::training_input::{direction, Display, History};

impl Front {
    pub(super) fn draw_training_record_status(&mut self, ctx: &egui::Context, recorder: &vf4::training_record::Recorder) {
        use kumite_game::virtua_fighter::vf4::training_record::Mode;
        if recorder.mode == Mode::Idle {
            return;
        }
        // ltdReqTrainingSprite bank 4, REC/PLAY 2/3. Same _TRA_FREE
        // atlas as the training HUD; original anchor (384, 48).
        if recorder.elapsed & 0x30 != 0 {
            let v = if recorder.mode == Mode::Recording { 0.0 } else { 32.0 };
            self.image_tint(ctx, "ui/scroll/_tra_free.png", [128.0, v, 208.0, v + 32.0], [384.0, 48.0, 464.0, 80.0], Color32::WHITE);
        }
        if recorder.mode == Mode::Recording {
            let seconds = 1200u16.saturating_sub(recorder.elapsed) / 60;
            for (i, d) in format!("{seconds:2}").bytes().enumerate().filter(|(_, d)| d.is_ascii_digit()) {
                let d = d - b'0';
                let (u, v) = ((d % 8 * 16) as f32, (d / 8 * 16) as f32);
                let x = 464.0 + i as f32 * 8.0;
                self.image_tint(ctx, "ui/scroll/_tra_free.png", [u, v, u + 16.0, v + 16.0], [x, 55.0, x + 16.0, 71.0], Color32::WHITE);
            }
        }
    }

    fn input_sprite(&mut self, ctx: &egui::Context, controller: bool, index: usize, origin: [f32; 2], scale: [f32; 2], tint: Color32) {
        let key = if controller { "controller_sprites" } else { "command_sprites" };
        let Some(r) = self.training_input[key][index].as_array().filter(|r| r.len() == 4) else { return };
        let r: [f32; 4] = std::array::from_fn(|i| r[i].as_f64().unwrap_or(0.0) as f32);
        let path = if controller { "ui/scroll/_tra_com_lever.png" } else { "ui/scroll/_tra_com_pkg.png" };
        let mut uv = [r[0], r[1], r[0] + r[2], r[1] + r[3]];
        let mut dst = [origin[0], origin[1], origin[0] + r[2] * scale[0], origin[1] + r[3] * scale[1]];
        // Negative scales flip a sprite around its authored anchor.
        for (i, scale) in scale.into_iter().enumerate() {
            if scale < 0.0 {
                dst.swap(i, i + 2);
                uv.swap(i, i + 2);
            }
        }
        self.image_tint(ctx, path, uv, dst, tint);
    }

    pub(super) fn draw_training_input(&mut self, ctx: &egui::Context, display: Display, history: &History, free: bool) {
        if display == Display::Off || self.training_input.is_null() {
            return;
        }
        let icon = |pad| match direction(pad) {
            1 => 3,
            2 => 4,
            3 => 5,
            4 => 6,
            6 => 7,
            7 => 8,
            8 => 9,
            9 => 10,
            _ => 11,
        };
        match display {
            Display::Events => {
                let bottom = if free { 360.0 } else { 285.0 };
                for (i, event) in history.events.iter().enumerate() {
                    let y = bottom - i as f32 * 24.0;
                    if direction(event.pad) != 5 {
                        self.input_sprite(ctx, false, icon(event.pad), [0.0, y], [1.0; 2], Color32::WHITE);
                    }
                    let mut x = 24.0;
                    for (bit, sprite) in [(2, 0), (4, 1), (1, 2)] {
                        if event.pad & bit != 0 {
                            self.input_sprite(ctx, false, sprite, [x, y], [1.0; 2], Color32::WHITE);
                            x += 24.0;
                        }
                    }
                    self.training_frame_number(ctx, event.frames, [96.0, y]);
                }
                self.training_frame_number(ctx, history.elapsed, [96.0, bottom + 24.0]);
            }
            Display::Timeline => {
                let y = if free { 300.0 } else { 256.0 };
                for (i, (pad, before)) in history.timeline().enumerate() {
                    let x = 10.0 + i as f32 * 10.0;
                    for (bit, sprite, row, color) in [(2, 0, 0.0, [34, 170, 234]), (4, 1, 20.0, [224, 24, 118]), (1, 2, 40.0, [54, 228, 62])] {
                        if pad & bit == 0 {
                            continue;
                        }
                        if before & bit != 0 {
                            self.input_sprite(ctx, false, 13, [x, y + row + 6.0], [1.25, 0.5], Color32::from_rgb(color[0], color[1], color[2]));
                        } else {
                            self.input_sprite(ctx, false, sprite, [x, y + row], [5.0 / 6.0; 2], Color32::WHITE);
                        }
                    }
                    if direction(pad) != 5 {
                        if pad & 0xf0 == before & 0xf0 {
                            self.input_sprite(ctx, false, 13, [x, y + 66.0], [1.25, 0.5], Color32::WHITE);
                        } else {
                            self.input_sprite(ctx, false, icon(pad), [x, y + 60.0], [5.0 / 6.0; 2], Color32::WHITE);
                        }
                    }
                }
            }
            Display::Controller => self.draw_training_controller(ctx, history, if free { 308.0 } else { 220.0 }),
            Display::Off => {}
        }
    }

    fn training_frame_number(&mut self, ctx: &egui::Context, frames: u16, origin: [f32; 2]) {
        // trnAsciiPrintf uses ASCII font 2 (8 x 16), minimum advance 8,
        // the format ": %d", grey text and a two-pixel black shadow.
        for (offset, tint) in [(2.0, Color32::BLACK), (0.0, Color32::from_gray(192))] {
            for (i, ch) in format!(": {frames}").bytes().enumerate() {
                let d = ch - b' ';
                let (u, v) = ((d % 32 * 8) as f32, (d / 32 * 16) as f32);
                let (x, y) = (origin[0] + i as f32 * 8.0 + offset, origin[1] + offset);
                // The PS2 sprite's inclusive far UV is not a texture boundary
                // for egui. Keep filtering inside this glyph's 8 x 16 cell.
                self.image_tint(ctx, "ui/scroll/_asc_font.png", [u + 0.5, v + 1.5, u + 7.5, v + 15.5], [x, y + 1.0, x + 8.0, y + 16.0], tint);
            }
        }
    }

    fn draw_training_controller(&mut self, ctx: &egui::Context, h: &History, y: f32) {
        let screen = crate::art::Screen::fit(ctx.content_rect()).rect;
        let at = |x, y| pos2(screen.left() + x * screen.width() / 512.0, screen.top() + y * screen.height() / 448.0);
        ctx.layer_painter(egui::LayerId::background()).rect_filled(Rect::from_min_max(at(20.0, y), at(236.0, y + 120.0)), 0.0, Color32::from_black_alpha(112));
        let bright = |rgb: [u8; 3], alpha: u8| crate::art::additive(Color32::from_rgb(rgb[0], rgb[1], rgb[2]).gamma_multiply(f32::from(alpha) / 128.0));
        self.input_sprite(ctx, true, 18, [39.0, y + 21.0], [1.0; 2], bright([255; 3], (h.pulse * 128.0) as u8));
        let dir = direction(h.pad);
        let offset = |value: &Value, key: &str, dir: usize| -> [f32; 2] { std::array::from_fn(|i| value[key][dir - 1][i].as_f64().unwrap_or(0.0) as f32) };
        let o = offset(&self.training_input, "stick_offsets", dir);
        self.input_sprite(ctx, true, dir - 1, [60.0 + o[0], y + 42.0 + o[1]], [1.0; 2], Color32::WHITE);
        if dir != h.previous_direction {
            let a = offset(&self.training_input, "stick_centers", dir);
            let b = offset(&self.training_input, "stick_centers", h.previous_direction);
            self.input_sprite(ctx, true, 4, [60.0 + (a[0] + b[0]) * 0.5, y + 42.0 + (a[1] + b[1]) * 0.5], [1.0; 2], Color32::from_white_alpha(192));
        }
        for (i, left) in h.directions.iter().copied().enumerate().filter(|(_, n)| *n > 0) {
            let row = &self.training_input["direction_effects"][i];
            let v: [f32; 5] = std::array::from_fn(|j| row[j].as_f64().unwrap_or(0.0) as f32);
            let radius = 0.75 * (64 - left) as f32 * if i % 2 == 0 { 0.7 } else { 1.0 };
            let alpha = self.training_input["pulse_alpha"][left as usize].as_u64().unwrap_or(0) as u8;
            self.input_sprite(
                ctx,
                true,
                v[0] as usize,
                [77.0 + v[1] * radius + v[3], y + 59.0 + v[2] * radius + v[4]],
                [if v[1] > 0.0 { -1.0 } else { 1.0 }, if v[2] < 0.0 { -1.0 } else { 1.0 }],
                bright([255; 3], alpha),
            );
        }
        for i in 0..3 {
            let button = &self.training_input["buttons"][i];
            let bit = button["mask"].as_u64().unwrap_or(0) as u16;
            let sprite = button[if h.pad & bit != 0 { "pressed" } else { "released" }].as_u64().unwrap_or(0) as usize;
            let x = button["x"].as_f64().unwrap_or(0.0) as f32;
            let by = y + [73.0, 36.0, 14.0][i];
            self.input_sprite(ctx, true, sprite, [x, by], [1.0; 2], Color32::WHITE);
            if h.press[i] > 0 {
                let scale = 0.1 + 0.05 * (16 - h.press[i]) as f32;
                let alpha = self.training_input["pulse_alpha"][h.press[i] as usize].as_u64().unwrap_or(0) as u8;
                self.input_sprite(ctx, true, 19, [x + 14.0 - 36.0 * scale, by + 16.0 - 36.0 * scale], [scale; 2], bright([[0, 255, 0], [0, 0, 255], [255, 0, 0]][i], alpha));
            }
            if h.held[i] > 0 {
                let alpha = self.training_input["pulse_alpha"][h.held[i] as usize].as_u64().unwrap_or(0) as u8;
                self.input_sprite(ctx, true, 17, [x, by - 0.75 * h.held[i] as f32], [1.0; 2], bright([255; 3], alpha));
            }
        }
    }
}
