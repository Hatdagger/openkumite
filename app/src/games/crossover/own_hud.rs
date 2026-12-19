//! Cross-fight halves drawn from Dead or Alive 2's and Virtua Fighter 4
//! Evolution's own HUD packs: each side's bar, portrait or face, name and
//! round marks, and the timer when the arena is theirs. Only presentation:
//! health, wins and time come from the shared match.
use super::*;
use crate::games::dead_or_alive::doa2hud;
use crate::games::virtua_fighter::vf4hud;
use crate::hud::{CrossStyle, CrossStyles};
use kumite_game::bloody_roar::fight::hud as br2_hud;
use kumite_game::dead_or_alive::doa2::hud as doa2_hud;
use std::cell::RefCell;
use std::collections::HashMap;

/// Bloody Roar 2's HUD primitives (512 x 480, anchored to the window's
/// edges) painted with egui, their texels decoded from the guest's VRAM.
#[derive(Default)]
struct PrimPainter {
    tex: RefCell<HashMap<(usize, Sheet, [u16; 4]), egui::TextureHandle>>,
}

use kumite_assets::console::output::layout::{to_quads, Fit, Viewport};
use kumite_assets::console::output::prim::Prim;
use kumite_assets::console::output::sprite::{Depth, Sheet};

/// A VRAM halfword as RGBA (0 transparent; the STP bit half alpha).
fn rgba(c: u16) -> [u8; 4] {
    if c == 0 {
        return [0; 4];
    }
    let ch = |s: u16| ((((c >> s) & 31) as u32 * 255 + 15) / 31) as u8;
    [ch(0), ch(5), ch(10), if c & 0x8000 != 0 { 128 } else { 255 }]
}

/// The texel (u, v) of `s` as the GPU fetches it from `vram` (1024 x 512 halfwords).
fn texel(vram: &[u16], s: &Sheet, u: u32, v: u32) -> u16 {
    let word = |x: u32, y: u32| vram.get(((y & 511) * 1024 + (x & 1023)) as usize).copied().unwrap_or(0);
    let (px, py, cx, cy) = (u32::from(s.page.x), u32::from(s.page.y), u32::from(s.pal.x), u32::from(s.pal.y));
    match s.page.depth {
        Depth::P4 => word(cx + ((word(px + u / 4, py + v) >> ((u & 3) * 4)) & 15) as u32, cy),
        Depth::P8 => word(cx + ((word(px + u / 2, py + v) >> ((u & 1) * 8)) & 255) as u32, cy),
        Depth::Direct => word(px + u, py + v),
    }
}

impl PrimPainter {
    fn draw(&self, painter: &egui::Painter, area: egui::Rect, prims: &[Prim], key: usize, vram: &[u16]) {
        let size = [area.width().max(1.).round() as u32, area.height().max(1.).round() as u32];
        let vp = Viewport::new(size, Fit::Fill);
        let at = |p: [f32; 4]| egui::pos2(area.left() + (p[0] + 1.) * 0.5 * area.width(), area.top() + (1. - p[1]) * 0.5 * area.height());
        for q in to_quads(prims, &vp) {
            let pos = q.pos.map(at);
            let (texture, uv, colour) = match (q.textured, q.sheet) {
                (true, Some(sheet)) => {
                    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
                    for t in q.uv {
                        for k in 0..2 {
                            (lo[k], hi[k]) = (lo[k].min(t[k]), hi[k].max(t[k]));
                        }
                    }
                    let r = [lo[0].floor().clamp(0., 255.) as u16, lo[1].floor().clamp(0., 255.) as u16];
                    let rect = [r[0], r[1], (hi[0].ceil().clamp(1., 256.) as u16).saturating_sub(r[0]).max(1), (hi[1].ceil().clamp(1., 256.) as u16).saturating_sub(r[1]).max(1)];
                    let id = self
                        .tex
                        .borrow_mut()
                        .entry((key, sheet, rect))
                        .or_insert_with(|| {
                            let [u0, v0, w, h] = rect.map(u32::from);
                            let px: Vec<u8> = (v0..v0 + h).flat_map(|v| (u0..u0 + w).map(move |u| (u, v))).flat_map(|(u, v)| rgba(texel(vram, &sheet, u & 255, v & 255))).collect();
                            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                            painter.ctx().load_texture(format!("br2_hud_{key}_{sheet:?}_{rect:?}"), image, egui::TextureOptions::NEAREST)
                        })
                        .id();
                    let uv = q.uv.map(|t| egui::pos2((t[0] - f32::from(rect[0])) / f32::from(rect[2]), (t[1] - f32::from(rect[1])) / f32::from(rect[3])));
                    (id, uv, [egui::Color32::WHITE; 4])
                }
                (true, None) => continue,
                _ => {
                    let a = if q.semi { 128 } else { 255 };
                    (egui::TextureId::default(), [egui::epaint::WHITE_UV; 4], q.rgb.map(|[r, g, b]| egui::Color32::from_rgba_unmultiplied(r, g, b, a)))
                }
            };
            let mut mesh = egui::Mesh::with_texture(texture);
            for k in 0..4 {
                mesh.vertices.push(egui::epaint::Vertex { pos: pos[k], uv: uv[k], color: colour[k] });
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 3, 2);
            painter.add(egui::Shape::mesh(mesh));
        }
    }
}

/// DOA2's red strip: it holds the health before a hit for 30 frames, then
/// drains 1/16 of the gap a frame (OpenKumite's; the game draws the combo's
/// damage).
#[derive(Clone, Copy, Default)]
struct Red {
    health: i32,
    red: f32,
    hold: u8,
}

impl Red {
    fn step(&mut self, hp: i32, reset: bool) {
        let hp = hp.clamp(0, 10000);
        if reset || hp > self.health {
            (self.red, self.hold) = (hp as f32, 0);
        } else if hp < self.health {
            if self.hold == 0 {
                self.red = self.health as f32;
            }
            self.hold = 30;
        }
        self.health = hp;
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.red += (hp as f32 - self.red) / 16.;
        }
    }
}

#[derive(Default)]
pub(super) struct OwnHud {
    styles: hud::CrossStyles,
    doa2: Option<RefCell<doa2hud::Hud>>,
    vf4: Option<RefCell<vf4hud::Hud>>,
    red: [Red; 2],
    /// Tekken Tag's front-end data and pictures.
    ttt: Option<(Arc<crate::ttt::Data>, crate::art::Art)>,
    /// Bloody Roar 2's halves and their painter.
    br2: RefCell<[br2_hud::CrossSide; 2]>,
    prims: PrimPainter,
    /// Soulcalibur's (Dreamcast) name page.
    sc1: Option<Sc1Page>,
    /// The rounds each side had won when this round started (the newest blinks).
    wins_at_start: [u32; 2],
    frame: u32,
}

impl OwnHud {
    /// Load the packs the styles in `own` need. A part whose pack is
    /// missing falls back to the shared HUD (its style cleared in `own`).
    pub fn load(ctx: &egui::Context, root: &Path, own: &mut overlay::Own, announcers: [Option<Title>; 2]) -> Self {
        // (the round calls' and results' texts follow their announcer's game, where this draws that game's)
        own.styles.calls = announcers.map(|t| match t {
            Some(Title::Ttt) => Some(CrossStyle::Ttt),
            Some(Title::Doa2) => Some(CrossStyle::Doa2),
            _ => None,
        });
        let wants = |style| own.styles.sides.contains(&Some(style)) || own.styles.centre == Some(style) || own.styles.calls.contains(&Some(style));
        let doa2 = wants(CrossStyle::Doa2).then(|| doa2hud::Hud::load(&load::assets(root, Title::Doa2), own.doa2_chr.map(|c| c.unwrap_or(0)))).flatten();
        let vf4 = wants(CrossStyle::Vf4).then(|| vf4hud::Hud::load(&load::assets(root, Title::Vf4), own.vf4_char.map(|c| c.unwrap_or(0)), false)).flatten();
        let ttt = wants(CrossStyle::Ttt).then(|| tag_art(ctx, root)).flatten();
        let sc1 = wants(CrossStyle::Sc1).then(|| Sc1Page::load(ctx, root)).flatten();
        let loaded = |s: Option<CrossStyle>| match s {
            // (without Tag's own pictures: Tekken 3's, as before)
            Some(CrossStyle::Ttt) if ttt.is_none() => Some(CrossStyle::Tekken3),
            Some(CrossStyle::Doa2) if doa2.is_none() => None,
            Some(CrossStyle::Vf4) if vf4.is_none() => None,
            Some(CrossStyle::Sc1) if sc1.is_none() => None,
            // (the HUD pages come with a Bloody Roar 2 fighter's data)
            Some(CrossStyle::Br2) if !own.br2_vram => None,
            s => s,
        };
        let call = |s: Option<CrossStyle>| match s {
            Some(CrossStyle::Ttt) if ttt.is_none() => None,
            Some(CrossStyle::Doa2) if doa2.is_none() => None,
            s => s,
        };
        own.styles = CrossStyles { sides: own.styles.sides.map(loaded), centre: loaded(own.styles.centre), calls: own.styles.calls.map(call) };
        Self { styles: own.styles, doa2: doa2.map(RefCell::new), vf4: vf4.map(RefCell::new), ttt, sc1, ..Default::default() }
    }

    pub fn step(&mut self, g: &Match) {
        self.frame += 1;
        let reset = g.phase == CrossPhase::Ready && g.phase_frame <= 1;
        if reset {
            self.wins_at_start = g.wins;
        }
        for (r, v) in self.red.iter_mut().zip(&g.views) {
            r.step(v.health, reset);
        }
        if let Some(v) = &self.vf4 {
            v.borrow_mut().cross_step(g.views.each_ref().map(|v| v.health));
        }
    }

    /// Draw this match's own parts (two-player fights, while the bars show).
    pub fn draw(&self, ctx: &egui::Context, g: &Match, paused: bool) {
        if !paused {
            self.draw_calls(ctx, g);
        }
        if !matches!(g.phase, CrossPhase::Fight | CrossPhase::Ready | CrossPhase::Ko) || g.training() {
            return;
        }
        let s = self.styles;
        if let Some(hud) = &self.doa2 {
            let mut sprites = Vec::new();
            for i in (0..2).filter(|&i| s.sides[i] == Some(CrossStyle::Doa2)) {
                let newest = g.wins[i] != self.wins_at_start[i] && self.frame & 8 != 0;
                sprites.extend(doa2_hud::cross_side(i, g.views[i].health as f32 / 10000., self.red[i].red / 10000., g.wins[i], g.rounds, newest));
            }
            if s.centre == Some(CrossStyle::Doa2) {
                sprites.extend(doa2_hud::cross_timer((g.clock <= 100 * 60).then_some(g.clock)));
            }
            if !sprites.is_empty() {
                hud.borrow_mut().draw(ctx, &sprites);
            }
        }
        if let Some((d, art)) = &self.ttt {
            let v = crate::art::Screen::fit_wide(ctx.content_rect());
            let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(v.clip());
            for i in (0..2).filter(|&i| s.sides[i] == Some(CrossStyle::Ttt)) {
                let Fighter::Tekken(_, t) = &g.fighters[i] else { continue };
                let character = t.fight.fighters[0].character.unwrap_or(0).max(0) as usize;
                let body = d.body(t.bodies[0].model_record, character);
                let blink = g.wins[i] != self.wins_at_start[i] && self.frame / 11 % 2 == 1;
                crate::ttt::cross_side(&painter, &v, art, d, i, [g.views[i].health, self.red[i].red as i32, 10000], body, (g.wins[i], g.rounds, blink));
            }
            if s.centre == Some(CrossStyle::Ttt) {
                crate::ttt::cross_timer(&painter, &v, art, d, (g.clock <= 100 * 60).then(|| g.clock / 60));
            }
        }
        if let Some(page) = &self.sc1 {
            let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(crate::hud::play_area(ctx));
            for i in (0..2).filter(|&i| s.sides[i] == Some(CrossStyle::Sc1)) {
                let Fighter::Soul1(f) = &g.fighters[i] else { continue };
                let newest = g.wins[i] != self.wins_at_start[i] && self.frame & 8 != 0;
                page.side(&painter, crate::hud::play_area(ctx), i, f.fighter.group, [g.views[i].health as f32 / 10000., self.red[i].red / 10000.], (g.wins[i], g.rounds, newest));
            }
        }
        if s.sides.contains(&Some(CrossStyle::Br2)) || s.centre == Some(CrossStyle::Br2) {
            self.draw_br2(ctx, g);
        }
        if let Some(hud) = &self.vf4 {
            let sides = [0, 1].map(|i| s.sides[i] == Some(CrossStyle::Vf4));
            hud.borrow_mut().draw_cross(ctx, sides, s.centre == Some(CrossStyle::Vf4), g.views.each_ref().map(|v| v.health), g.wins, g.rounds, g.clock.min(99 * 60 + 59));
        }
    }
}

/// Soulcalibur's (Dreamcast) in-fight name page from the pack's CINIT.DAT: each fighter's name lettering and the
/// rounded bar piece. The game draws its bars' frames with untextured polygons, which are not read from the disc:
/// this builds the half from the bar piece (gold over a dark track, the red trail behind) at the top of the screen.
struct Sc1Page {
    tex: egui::TextureHandle,
    names: HashMap<usize, [usize; 4]>,
    bar: [usize; 4],
}

impl Sc1Page {
    fn load(ctx: &egui::Context, root: &Path) -> Option<Self> {
        use kumite_game::soulcalibur1::common;
        let page = common::cinit(&load::assets(root, Title::Sc1)).and_then(|d| common::name_page(&d)).map_err(|e| log::warn!("Soulcalibur HUD: {e:#}")).ok()?;
        let bar = common::bar_box(&page)?;
        let names = (0..ok_soulcalibur_dc_converter::fighters::NAMES.len()).filter_map(|g| Some((g, common::name_box(&page, g)?))).collect();
        let image = egui::ColorImage::from_rgba_unmultiplied([common::PAGE; 2], &page);
        Some(Self { tex: ctx.load_texture("sc1_names", image, egui::TextureOptions::LINEAR), names, bar })
    }

    fn uv([x0, y0, x1, y1]: [usize; 4]) -> egui::Rect {
        let p = kumite_game::soulcalibur1::common::PAGE as f32;
        egui::Rect::from_min_max(egui::pos2(x0 as f32 / p, y0 as f32 / p), egui::pos2(x1 as f32 / p, y1 as f32 / p))
    }

    /// Side `i`'s half, laid out as the other Cross-fight halves are (a 640 x 448 screen fitted wide to `area`, each
    /// half kept to its own edge, the centre left to the timer): bar `[health, red trail]` (0-1) from the outer edge,
    /// the name under it on the outer side, a mark per round to win under its inner end.
    fn side(&self, painter: &egui::Painter, area: egui::Rect, i: usize, group: usize, [health, red]: [f32; 2], (wins, rounds, newest): (u32, u32, bool)) {
        use egui::{pos2, Color32, Rect};
        let screen = crate::art::Screen::fit_wide(area);
        let (r, wide) = (screen.rect, screen.wide);
        let k = r.height() / 448.;
        // (x from the side's own edge, as Dead or Alive 2's and the others' halves: clear of any game's timer)
        let x = |lx: f32| if i == 0 { r.left() - wide + lx * r.width() / 640. } else { r.right() + wide - lx * r.width() / 640. };
        let span = |l0: f32, l1: f32, y0: f32, y1: f32| {
            let (a, b) = (x(l0), x(l1));
            Rect::from_min_max(pos2(a.min(b), r.top() + y0 * k), pos2(a.max(b), r.top() + y1 * k))
        };
        let bar = Self::uv(self.bar);
        let piece = |r: Rect, tint: Color32| painter.image(self.tex.id(), r, bar, tint);
        let (outer, inner, top, bottom) = (14., 262., 19., 31.);
        let len = inner - outer;
        // track, red trail, health: each the bar piece tinted, the inner end cut back as health falls
        painter.rect_filled(span(outer - 3., inner + 3., top - 3., bottom + 3.), 4. * k, Color32::from_black_alpha(150));
        piece(span(outer, inner, top, bottom), Color32::from_rgb(70, 60, 50));
        let red = red.clamp(0., 1.).max(health);
        if red > 0. {
            piece(span(outer, outer + len * red, top, bottom), Color32::from_rgb(220, 40, 30));
        }
        if health > 0. {
            let low = health < 0.25;
            piece(span(outer, outer + len * health.clamp(0., 1.), top, bottom), if low { Color32::from_rgb(255, 120, 40) } else { Color32::from_rgb(255, 210, 60) });
        }
        if let Some(&n) = self.names.get(&group) {
            let h = 18.;
            let w = h * (n[2] - n[0]) as f32 / (n[3] - n[1]).max(1) as f32;
            painter.image(self.tex.id(), span(outer, outer + w, bottom + 5., bottom + 5. + h), Self::uv(n), Color32::WHITE);
        }
        for r in 0..rounds.min(5) {
            let won = r < wins && !(newest && r + 1 == wins);
            let at = inner - 14. - 18. * r as f32;
            piece(span(at, at + 14., bottom + 7., bottom + 15.), if won { Color32::from_rgb(255, 210, 60) } else { Color32::from_rgb(70, 60, 50) });
        }
    }
}

/// Tekken Tag's HUD data (its roster's front end) and pictures, None without them.
fn tag_art(ctx: &egui::Context, root: &Path) -> Option<(Arc<crate::ttt::Data>, crate::art::Art)> {
    let dir = load::assets(root, Title::Ttt);
    let roster: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&dir.join("gamedata/roster.json")).ok()?).ok()?;
    let data = crate::ttt::Data::load(&roster, &serde_json::Value::Null, &serde_json::json!({}), None, vec![], None, false, &serde_json::Value::Null)?;
    Some((data, crate::art::Art::load(ctx, &dir)))
}

/// The call or result shown this frame, as the shared HUD times them: ROUND n (or the final round) for the
/// Ready phase's first 30 frames then READY, FIGHT for 25 frames, the K.O.'s kind, DRAW.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Round(u32),
    FinalRound,
    Ready,
    Fight,
    End(kumite_game::tekken::bout::Announcement),
    RingOut,
    Draw,
}

fn shown(g: &Match) -> Option<Shown> {
    if g.training() {
        return None;
    }
    Some(match g.phase {
        CrossPhase::Ready if g.phase_frame < 30 && g.wins.iter().all(|&w| w + 1 >= g.rounds) => Shown::FinalRound,
        CrossPhase::Ready if g.phase_frame < 30 => Shown::Round(g.wins.iter().sum::<u32>() + 1),
        CrossPhase::Ready => Shown::Ready,
        CrossPhase::Fight if g.phase_frame < 25 => Shown::Fight,
        CrossPhase::Ko if g.ring_out.is_some() => Shown::RingOut,
        CrossPhase::Ko => Shown::End(g.announcement()),
        CrossPhase::Result | CrossPhase::Over if g.winner.is_none() => Shown::Draw,
        _ => return None,
    })
}

impl OwnHud {
    fn draw_calls(&self, ctx: &egui::Context, g: &Match) {
        use kumite_game::tekken::bout::Announcement as A;
        let Some(now) = shown(g) else { return };
        let pre = matches!(now, Shown::Round(_) | Shown::FinalRound | Shown::Ready | Shown::Fight);
        let Some(style) = self.styles.calls[usize::from(!pre)] else { return };
        match style {
            CrossStyle::Ttt => {
                let Some((d, art)) = &self.ttt else { return };
                let v = crate::art::Screen::fit_wide(ctx.content_rect());
                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cross_calls")));
                // (Tag has no FIGHT or RING OUT banner: the announcer says them)
                let (key, n) = match now {
                    Shown::Round(n) => ("round", n),
                    Shown::FinalRound => ("round", g.wins.iter().sum::<u32>() + 1),
                    Shown::Ready => ("ready", 0),
                    Shown::End(A::TimeUp) => ("time_up", 0),
                    Shown::End(A::Perfect) => ("perfect", 0),
                    Shown::End(A::DoubleKo) => ("double_ko", 0),
                    Shown::End(_) | Shown::RingOut => ("ko", 0),
                    Shown::Draw => ("draw", 0),
                    Shown::Fight => return,
                };
                crate::ttt::cross_banner(&painter, &v, art, d, key, n);
            }
            CrossStyle::Doa2 => {
                let Some(hud) = &self.doa2 else { return };
                let mut hud = hud.borrow_mut();
                let widths = hud.widths();
                let msg = match now {
                    Shown::Round(_) | Shown::FinalRound | Shown::Ready => 4,
                    Shown::Fight => 0x14,
                    Shown::End(A::DoubleKo) => 0xC,
                    Shown::End(A::Perfect) => 0xE,
                    Shown::End(A::TimeUp) => 7,
                    Shown::End(_) | Shown::RingOut => 5,
                    Shown::Draw => 0xB,
                };
                let sprites = doa2_hud::cross_message(msg, &|id| widths.get(usize::from(id)).copied().unwrap_or(0));
                hud.draw(ctx, &sprites);
            }
            _ => {}
        }
    }

    fn draw_br2(&self, ctx: &egui::Context, g: &Match) {
        let guest = |i: usize| match &g.fighters[i] {
            Fighter::Psx(b) if b.title == Title::Br2 => Some(&**b),
            _ => None,
        };
        let Some(vram_of) = (0..2).find_map(guest) else { return };
        let area = crate::hud::play_area(ctx);
        let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(area);
        let reset = g.phase == CrossPhase::Ready && g.phase_frame <= 1;
        let mut sides = self.br2.borrow_mut();
        for i in (0..2).filter(|&i| self.styles.sides[i] == Some(CrossStyle::Br2)) {
            let Some(b) = guest(i) else { continue };
            // (the guest's own fighter with the shared match's health)
            let mut f = b.sim.fighters[0].clone();
            f.o_ac = ((g.views[i].health.clamp(0, 10000) * i32::from(f.o_b0.max(1)) + 5000) / 10000) as i16;
            f.o_aa = f.o_ac;
            let prims = sides[i].frame(i, &f, g.wins[i].min(4) as u8, g.rounds.min(4) as u8, None, reset);
            self.prims.draw(&painter, area, &prims, i, &b.data.vram.words);
        }
        if self.styles.centre == Some(CrossStyle::Br2) {
            let prims = br2_hud::cross_timer(self.frame as i32, (g.clock <= 100 * 60).then_some(g.clock));
            self.prims.draw(&painter, area, &prims, 2, &vram_of.data.vram.words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{rgba, texel, Red};
    use kumite_assets::console::output::sprite::{Depth, Page, Pal, Sheet};

    #[test]
    fn texels_follow_the_palette() {
        let mut vram = vec![0u16; 1024 * 512];
        // a 4-bit page at (64, 0): texel 1 of row 0 is index 3; the palette at (0, 256), entry 3 pure red
        vram[64] = 0x0030;
        vram[256 * 1024 + 3] = 31;
        let s = Sheet { page: Page { x: 64, y: 0, depth: Depth::P4 }, pal: Pal { x: 0, y: 256 } };
        assert_eq!(rgba(texel(&vram, &s, 1, 0)), [255, 0, 0, 255]);
        assert_eq!(rgba(texel(&vram, &s, 0, 0)), [0; 4]);
    }

    #[test]
    fn red_holds_then_drains_and_resets() {
        let mut r = Red::default();
        r.step(10000, true);
        r.step(7000, false);
        for _ in 0..29 {
            r.step(7000, false);
        }
        assert_eq!(r.red, 10000.);
        r.step(7000, false);
        assert!(r.red < 10000. && r.red > 7000.);
        r.step(9000, true);
        assert_eq!(r.red, 9000.);
    }
}
