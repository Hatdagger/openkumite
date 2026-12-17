use super::{data, portrait, Game, Screen, MODES, STAGES};
use anyhow::{Context, Result};
use egui::{pos2, vec2, Align2, Color32 as C, ColorImage, FontId, Painter, Rect, TextureHandle, TextureOptions};
use kumite_game::soulcalibur2::{LIFE, LIMIT};
use ok_soulcalibur2_converter::{archive::sections, portrait_slot, texture};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub struct Art {
    images: BTreeMap<usize, TextureHandle>,
    rendered: BTreeMap<usize, TextureHandle>,
}
impl Art {
    fn face(&mut self, root: &Path, ctx: &egui::Context, index: usize) -> Result<(egui::TextureId, Rect)> {
        let uv = |bottom| Rect::from_min_max(pos2(0., 0.), pos2(1., bottom));
        if let Some(slot) = portrait_slot(index) {
            return Ok((self.image(root, ctx, slot)?, uv(0.75)));
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = self.rendered.entry(index) {
            let bytes = data::record(root, 4, ok_soulcalibur2_converter::fighter_slot(index))?;
            let pixels = portrait::portrait(&bytes)?;
            let image = ColorImage::from_rgba_unmultiplied([portrait::W, portrait::H], &pixels);
            entry.insert(ctx.load_texture(format!("sc2/model/{index}"), image, TextureOptions::LINEAR));
        }
        Ok((self.rendered[&index].id(), uv(1.)))
    }

    fn image(&mut self, root: &Path, ctx: &egui::Context, slot: usize) -> Result<egui::TextureId> {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.images.entry(slot) {
            let b = data::record(root, 2, slot)?;
            let data = sections(&b);
            let bank = texture::textures(data.first().context("interface data")?)?;
            let t = bank.first().context("interface texture")?;
            let image = ColorImage::from_rgba_unmultiplied([t.w as usize, t.h as usize], &t.decode());
            entry.insert(ctx.load_texture(format!("sc2/{slot}"), image, TextureOptions::LINEAR));
        }
        Ok(self.images[&slot].id())
    }
}
const GOLD: C = C::from_rgb(255, 216, 134);
const EDGE: C = C::from_rgb(167, 117, 56);
const INK: C = C::from_rgb(13, 17, 31);
const TEAM: [C; 2] = [C::from_rgb(125, 209, 255), C::from_rgb(255, 124, 95)];
fn text(p: &Painter, center: egui::Pos2, size: f32, msg: &str, color: C) {
    let font = FontId::proportional(size);
    p.text(center + vec2(1.5, 1.5), Align2::CENTER_CENTER, msg, font.clone(), C::BLACK);
    p.text(center, Align2::CENTER_CENTER, msg, font, color);
}
pub fn paint(game: &mut Game, ctx: &egui::Context) -> Result<()> {
    let screen = ctx.content_rect();
    let w = screen.width().min(screen.height() * 1.9);
    let s = (w / 1280.).min(screen.height() / 720.);
    let p = ctx.layer_painter(egui::LayerId::background());
    let center = screen.center();
    let at = |x: f32, y: f32| center + vec2(x - 640., y - 360.) * s;
    let rect = |x, y, w, h| Rect::from_center_size(at(x, y), vec2(w, h) * s);
    let label = |x, y, sz, m: &str, col| text(&p, at(x, y), sz * s, m, col);
    let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    if let Some(fight) = &game.fight {
        if fight.training {
            let panel = rect(295., 103., 364., 120.);
            p.rect_filled(panel, 1., C::from_black_alpha(160));
            p.rect_stroke(panel, 1., egui::Stroke::new(2. * s, C::from_gray(210)), egui::StrokeKind::Inside);
            label(257., 67., 23., "ATTACK DATA", GOLD);
            for (y, name, value) in [(104., "DAMAGE", fight.last_damage), (137., "TOTAL", fight.combo_damage)] {
                label(213., y, 22., name, C::from_rgb(64, 229, 231));
                label(356., y, 23., &value.to_string(), C::WHITE);
            }
            label(1010., 56., 26., "PRACTICE", C::WHITE);
            label(840., 100., 21., "FREE STYLE", GOLD);
            label(878., 134., 23., "STAND NORMAL", C::WHITE);
        } else {
            for (i, player) in fight.actors.iter().enumerate() {
                let x = if i == 0 { 348. } else { 932. };
                let edge = rect(x, 64., 476., 28.);
                p.rect_filled(edge, 3., INK);
                p.rect_filled(edge.shrink(2. * s), 2., EDGE);
                let inner = edge.shrink(4. * s);
                p.rect_filled(inner, 1., C::from_rgb(83, 19, 30));
                let width = inner.width() * player.life as f32 / LIFE as f32;
                let mut bar = inner;
                if i == 0 {
                    bar.min.x = bar.max.x - width
                } else {
                    bar.max.x = bar.min.x + width
                }
                p.rect_filled(bar, 1., C::from_rgb(56, 175, 140));
                p.rect_filled(Rect::from_min_max(bar.min, bar.right_center()), 1., C::from_rgb(134, 236, 190));
                label(if i == 0 { 205. } else { 1075. }, 94., 22., &game.names[player.slot], C::WHITE);
                for j in 0..2 {
                    let pos = at(if i == 0 { 571. - j as f32 * 19. } else { 709. + j as f32 * 19. }, 92.);
                    p.circle_filled(pos, s * 8., EDGE);
                    p.circle_filled(pos, s * 6., if fight.wins[i] > j { GOLD } else { INK });
                }
            }
            p.circle_filled(at(640., 64.), 47. * s, EDGE);
            p.circle_filled(at(640., 64.), 44. * s, INK);
            label(640., 64., 47., &format!("{:02}", LIMIT.saturating_sub(fight.time).div_ceil(60)), GOLD);
        }
        if let Some((id, guard, n)) = fight.flash {
            let pos = at(if id == 0 { 525. } else { 755. }, 338.);
            let col = if guard { TEAM[0] } else { GOLD };
            for i in 0..10 {
                let dir = egui::Vec2::angled(i as f32 * 0.6283 + n as f32 * 0.07);
                let a = pos + dir * (11 - n) as f32 * 3. * s;
                p.line_segment([a, a + dir * n as f32 * 4. * s], egui::Stroke::new(2. * s, col));
            }
        }
        if game.paused {
            label(640., 340., 56., "PAUSE", GOLD)
        } else if let Some(winner) = fight.result {
            let msg = if winner == 2 {
                "DRAW"
            } else if fight.ring_out[1 - winner] {
                "RING OUT"
            } else if fight.time >= LIMIT {
                "TIME UP"
            } else {
                "K.O."
            };
            label(640., 324., 74., msg, GOLD);
            if fight.wins.contains(&2) {
                label(640., 404., 27., "Press Start to continue", C::WHITE);
            }
        }
        return Ok(());
    }
    if game.screen != Screen::Arena {
        p.rect_filled(screen, 0., INK);
        let background = match game.screen {
            Screen::Title => 12,
            Screen::Mode => 21,
            _ => 20,
        };
        let image = game.art.image(&game.root, ctx, background)?;
        let area = if game.screen == Screen::Title { rect(640., 360., 960., 720.) } else { screen };
        p.image(image, area, uv, C::WHITE);
    }
    match game.screen {
        Screen::Title => {
            if game.tick % 90 < 74 {
                label(640., 475., 32., "PRESS START", GOLD)
            }
        }
        Screen::Mode => {
            label(640., 95., 38., "MODE SELECT", GOLD);
            for (i, mode) in MODES.iter().enumerate() {
                let y = 238. + i as f32 * 73.;
                let sel = i == game.mode;
                if sel {
                    p.rect_filled(rect(640., y, 465., 62.), 2., EDGE);
                }
                p.rect_filled(rect(640., y, 461., 58.), 1., if sel { C::from_rgb(31, 76, 135) } else { C::from_black_alpha(165) });
                label(640., y, 30., mode, if sel { GOLD } else { C::WHITE });
            }
            label(640., 634., 22., ["Single player · Eight opponents", "Two players · Local match", "Practice · Unlimited time", "Watch two CPU opponents"][game.mode], C::WHITE);
        }
        Screen::Roster => {
            label(640., 68., 38., "CHARACTER SELECT", GOLD);
            for (i, name) in game.names.iter().enumerate() {
                let x = 255. + (i % 6) as f32 * 154.;
                let y = 190. + (i / 6) as f32 * 116.;
                let frame = rect(x, y, 148., 111.);
                p.rect_filled(frame, 2., EDGE);
                p.rect_filled(frame.shrink(2. * s), 1., INK);
                let (img, crop) = game.art.face(&game.root, ctx, i)?;
                p.image(img, frame.shrink(3. * s), crop, C::WHITE);
                p.rect_filled(rect(x, y + 40., 144., 26.), 1., C::from_black_alpha(210));
                label(x, y + 40., 16., name, C::WHITE);
                for (seat, &color) in TEAM.iter().enumerate() {
                    if game.picks[seat] == i {
                        let dx = if seat == 0 { -48. } else { 48. };
                        p.rect_stroke(frame.shrink(seat as f32 * 4. * s), 1., egui::Stroke::new(4. * s, color), egui::StrokeKind::Inside);
                        label(x + dx, y - 34., 20., if seat == 0 { "1P" } else { "2P" }, color);
                    }
                }
            }
            for (i, &slot) in game.picks.iter().enumerate() {
                label(if i == 0 { 341. } else { 939. }, 632., 27., &format!("{}   ·   {}   {}", game.names[slot], game.outfits[i] + 1, if game.ready[i] { "READY" } else { "" }), TEAM[i]);
            }
            label(640., 681., 19., "Square / first attack   Change costume      ·      Start   Confirm", C::WHITE);
        }
        Screen::Arena => {
            p.rect_filled(rect(640., 57., 1280., 114.), 0., C::from_black_alpha(185));
            label(640., 43., 35., "STAGE SELECT", GOLD);
            label(640., 86., 22., &format!("{}    VS    {}", game.names[game.picks[0]], game.names[game.picks[1]]), C::WHITE);
            p.rect_filled(rect(640., 655., 1280., 130.), 0., C::from_black_alpha(185));
            label(640., 630., 38., &format!("‹   ARENA {:02} / {}   ›", game.stage + 1, STAGES.len()), GOLD);
            label(640., 681., 22., "Choose arena and press Start", C::WHITE);
        }
        Screen::Fight => {}
    }
    Ok(())
}
