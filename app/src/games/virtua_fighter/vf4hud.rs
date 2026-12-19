//! Virtua Fighter 4 Evolution's fight HUD from the pack's ui/ layouts and atlases, drawn as the game draws it on its
//! 512 x 448 screen (shown 4:3): the in-game console (`Console_InGame_*` 0x2538b0.., DSP_INGAME_1EVO) in a fight,
//! Training FREE's COMBO / DAMAGE plates and damage gauge (`frtrTrainingDamageInfo` 0x32eb20) in training.

use egui::{pos2, Color32, Rect, TextureHandle};
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::fight::{Fight, Phase, MAX_HP};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `sInGame_DamageEffect` 0x7554e0 (one a side, 0x14 bytes): the white flash of the last hit and the red of the combo
/// behind the life bar (`Console_InGame_DrawEnergy` 0x254240)
#[derive(Clone, Copy, Default)]
struct Trail {
    /// +0: frames since the last hit, to 30 (the white's fade)
    since: i32,
    /// +4: frames the red has been draining
    drain: i32,
    /// +8: the health last seen
    last: f32,
    /// +0xc: the last hit's damage (white)
    hit: f32,
    /// +0x10: the combo's damage (red)
    combo: f32,
}

impl Trail {
    /// One frame: the side's health and its combo count (F+0x242).
    fn step(&mut self, hp: f32, combo: i32) {
        if hp < self.last {
            (self.since, self.drain, self.hit, self.last) = (0, 0, self.last - hp, hp);
            // (F+0x242 < 2: a new combo)
            if combo < 2 {
                self.combo = 0.0;
            }
            self.combo += self.hit;
        } else if hp > self.last {
            // (a new round)
            *self = Trail { last: hp, ..Default::default() };
        }
        self.since = (self.since + 1).min(30);
        // the red drains by drain / 100 a frame once the combo is over (F+0x242 0)
        if self.combo > 0.0 && combo == 0 {
            self.combo = (self.combo - (self.drain / 100) as f32).max(0.0);
            self.hit = self.hit.min(self.combo);
            self.drain += 1;
        }
    }
}

/// Training's numbers: the dummy's combo and damage (now / best), the gauge's red (`frtrDamageGaugeDisp` 0x32ebb0)
#[derive(Clone, Copy, Default)]
struct TrainingCount {
    combo_max: i32,
    damage: i32,
    damage_max: i32,
    red: i32,
    last_damage: u64,
}

pub struct Hud {
    pub arcade: Option<vf4::arcade::State>,
    /// The wide HUD (OpenKumite's): each side's half out to the window's edges, the middle kept.
    pub wide: bool,
    root: PathBuf,
    ingame: serde_json::Value,
    message: serde_json::Value,
    /// gameplay/hud.json (the converter's reading of the console and message code)
    hud: serde_json::Value,
    training: Option<TrainingCount>,
    trail: [Trail; 2],
    /// each fighter's `face_ofs` 0x54fea0 frame (by character id)
    faces: [usize; 2],
    char_ids: [usize; 2],
    tex: HashMap<String, Option<TextureHandle>>,
}

/// How far the wide HUD (`wide` window pixels a side) moves what is centred at x of the 512-wide screen `screen`.
fn side(screen: Rect, wide: f32, x: f32) -> f32 {
    crate::art::Screen { rect: screen, wide }.side(x * crate::art::SCREEN_W / 512.0).rect.left() - screen.left()
}

/// `face_ofs` 0x54fea0: the gam_con_face layouts' frame for each character id (AKI SAR LAU SHN JEF PAI JAK KAG LIO WLF
/// AOI LEI VAN DUR GOH BRD)
const FACE_OFS: [usize; 16] = [0, 12, 8, 13, 6, 11, 5, 7, 10, 15, 1, 9, 14, 3, 4, 2];
/// `game_match_max` (rounds to win) as the fight plays it
const MATCH_MAX: usize = 2;

impl Hud {
    /// The HUD of `root`'s pack (None without its ui/dsp_ingame_1evo.json); `training`: Training FREE's.
    pub fn load(root: &Path, char_ids: [usize; 2], training: bool) -> Option<Self> {
        let ingame = kumite_fs::read(&root.join("ui/dsp_ingame_1evo.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if ingame.is_none() {
            log::warn!("no ui/dsp_ingame_1evo.json in the pack: no HUD");
        }
        let message = kumite_fs::read(&root.join("ui/dsp_message.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let hud = kumite_fs::read(&root.join("gameplay/hud.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let faces = char_ids.map(|c| FACE_OFS.get(c).copied().unwrap_or(0));
        let last = MAX_HP as f32;
        let trail = [Trail { last, ..Default::default() }; 2];
        let training = training.then(TrainingCount::default);
        Some(Self { root: root.to_path_buf(), ingame: ingame?, message, hud, training, trail, faces, char_ids, tex: HashMap::new(), arcade: None, wide: true })
    }

    /// One frame of the trails (DrawEnergy's first loops; it runs once a frame).
    pub fn step(&mut self, fight: &Fight) {
        for (t, f) in self.trail.iter_mut().zip(&fight.f) {
            t.step(f.hp as f32, f.combo);
        }
        if let Some(c) = &mut self.training {
            let d = &fight.f[1];
            c.damage = d.combo_damage;
            if d.damage_taken > c.last_damage {
                c.red = c.damage;
            } else if d.combo == 0 {
                // (PCSX2 Training: the plates show 000 now and keep the best once the combo is over)
                c.damage = 0;
                c.red = (c.red - 1).max(0);
            }
            c.last_damage = d.damage_taken;
            c.combo_max = c.combo_max.max(d.combo);
            c.damage_max = c.damage_max.max(c.damage);
        }
    }

    /// The window's room beside the 4:3 screen, each side, the wide HUD's (0: none).
    fn wide_room(&self, ctx: &egui::Context) -> f32 {
        if self.wide {
            crate::art::Screen::fit_wide(ctx.content_rect()).wide
        } else {
            0.0
        }
    }

    fn texture(&mut self, ctx: &egui::Context, file: &str) -> Option<TextureHandle> {
        let root = &self.root;
        self.tex
            .entry(file.to_string())
            .or_insert_with(|| match crate::art::load_png(&root.join(file)) {
                Ok(img) => Some(ctx.load_texture(file, img, egui::TextureOptions::LINEAR)),
                Err(e) => {
                    log::warn!("{file}: {e:#}");
                    None
                }
            })
            .clone()
    }

    /// Draw the HUD over the 4:3 picture `screen` of the window.
    pub fn draw(&mut self, ctx: &egui::Context, fight: &Fight) {
        self.draw_drinks(ctx, fight, false);
        let screen = crate::art::Screen::fit(ctx.content_rect()).rect;
        let painter = ctx.layer_painter(egui::LayerId::background());
        let at = |x: f32, y: f32| pos2(screen.left() + x * screen.width() / 512.0, screen.top() + y * screen.height() / 448.0);
        // (the wide HUD: a cel moved out by its middle's side; the round messages stay whole)
        let wide = std::cell::Cell::new(self.wide_room(ctx));
        let mut put = |hud: &mut Self, file: &str, uv: [f32; 4], xy: [f32; 4], alpha: f32| {
            let Some(t) = hud.texture(ctx, file) else { return };
            let [w, h] = t.resolution().map(|s| s.max(1) as f32);
            let (a, b) = (at(xy[0], xy[1]), at(xy[2], xy[3]));
            // (a mirrored cel: its corners the other way round)
            let rect = Rect::from_two_pos(a, b).translate(egui::vec2(side(screen, wide.get(), (xy[0] + xy[2]) / 2.0), 0.0));
            let (mut u0, mut v0, mut u1, mut v1) = (uv[0] / w, uv[1] / h, uv[2] / w, uv[3] / h);
            if xy[0] > xy[2] {
                (u0, u1) = (u1, u0);
            }
            if xy[1] > xy[3] {
                (v0, v1) = (v1, v0);
            }
            let mut mesh = egui::Mesh::with_texture(t.id());
            mesh.add_rect_with_uv(rect, Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)), Color32::from_white_alpha((alpha * 255.0) as u8));
            painter.add(egui::Shape::mesh(mesh));
        };
        if let Some(c) = self.training {
            self.draw_training(&mut put, fight, c);
            return;
        }
        let frame = |hud: &mut Self, put: &mut dyn FnMut(&mut Self, &str, [f32; 4], [f32; 4], f32), l: usize, f: usize, c: (f32, f32), sx: f32| {
            for (file, uv, xy) in hud.cels("dsp_ingame_1evo", l, f, c, sx, |_| true) {
                put(hud, &file, uv, xy, 1.0);
            }
        };
        // the life bars: sprites of 1-texel columns of gam_con_black / gam_con_bar (black, green 0, red 8, white 16),
        // 200 pixels for full health; 1P's right-aligned at 224, 2P's from 290 (DrawEnergy, VF4 gauge)
        let (black, bar) = ("ui/dsp_ingame_1evo/gam_con_black.png", "ui/dsp_ingame_1evo/gam_con_bar.png");
        for (i, f) in fight.f.iter().enumerate() {
            let px = |v: f32| (200.0 * v / MAX_HP as f32) as i32 as f32;
            let life = if f.hp == 1 { px(1.0).max(1.0) } else { px(f.hp as f32) };
            let t = self.trail[i];
            let (hit, combo) = (px(t.hit), px(t.combo));
            let (top, bottom) = (38.0, 51.0);
            put(self, black, [0.0, 0.0, 1.0, 13.0], if i == 0 { [22.0, 36.0, 224.0, 51.0] } else { [291.0, 36.0, 493.0, 51.0] }, 1.0);
            let fade = 1.0 - 0.7 * t.since as f32 / 30.0;
            if i == 0 {
                let left = 222.0 - life;
                put(self, bar, [8.0, 0.0, 9.0, 13.0], [left - combo, top, left + 1.0, bottom], 1.0);
                put(self, bar, [16.0, 0.0, 17.0, 13.0], [left - hit, top, left + 1.0, bottom], fade);
                put(self, bar, [0.0, 0.0, 1.0, 13.0], [left, top, left + life + 2.0, bottom], 1.0);
            } else {
                let right = 292.0 + life;
                put(self, bar, [8.0, 0.0, 9.0, 13.0], [right - 1.0, top, right + combo, bottom], 1.0);
                put(self, bar, [16.0, 0.0, 17.0, 13.0], [right - 1.0, top, right + hit, bottom], fade);
                put(self, bar, [0.0, 0.0, 1.0, 13.0], [290.0, top, right, bottom], 1.0);
            }
        }
        // inGameInitPrioGauge 0x256c40: the console (layout 1 frame 0), its middle pieces stretched 21 times from 32 and
        // 312, the timer's digits (layout 9), the lens over them (layout 1 frame 3), the win marks' slots (layout 6 frame
        // game_match_max - 1); the faces and names (layouts 2, 3 at 8 / 392, 54: Console_InGame_Init)
        frame(self, &mut put, 1, 0, (256.0, 224.0), 1.0);
        frame(self, &mut put, 1, 2, (32.0, 32.0), 21.0);
        frame(self, &mut put, 1, 2, (312.0, 32.0), 21.0);
        // Console_InGame_Update 0x255430: game_timer's seconds big (frames 11.., red 22.. under 4 s), hundredths small
        let t = fight.time.max(0);
        let (sec, cs) = (t / 60, t % 60 * 100 / 60);
        let (tens, units) = (sec / 10, sec % 10);
        let units_frame = if tens == 0 && units < 4 { units + 22 } else { units + 11 };
        if t >= 600 {
            frame(self, &mut put, 9, (tens + 11) as usize, (235.0, 27.0), 1.0);
        }
        frame(self, &mut put, 9, units_frame as usize, (if t >= 600 { 248.0 } else { 243.0 }, 27.0), 1.0);
        frame(self, &mut put, 9, (cs / 10) as usize, (248.0, 57.0), 1.0);
        frame(self, &mut put, 9, (cs % 10) as usize, (256.0, 57.0), 1.0);
        frame(self, &mut put, 1, 3, (256.0, 224.0), 1.0);
        frame(self, &mut put, 6, MATCH_MAX - 1, (256.0, 224.0), 1.0);
        // cns_win_mark_disp 0x21df80: per round to win, 1P's at 207 - 15 i, 2P's at 307 + 15 i, y 68: lit (layout 8 frame 0)
        // for the rounds won, else dark (layout 6 frame 5)
        for i in 0..MATCH_MAX {
            for (side, x) in [(0, 207.0 - 15.0 * i as f32), (1, 307.0 + 15.0 * i as f32)] {
                let won = (fight.f[side].wins as usize) > i;
                frame(self, &mut put, if won { 8 } else { 6 }, if won { 0 } else { 5 }, (x, 68.0), 1.0);
            }
        }
        // (a face frame's first cel is the face: PCSX2 shows it though its flags are 0, the name cel's 1) shortcut: the
        // shown bit the game sets on it not found
        let faces = self.faces;
        for (l, f, c) in [(2, faces[0], (8.0, 54.0)), (3, faces[1], (392.0, 54.0))] {
            for (file, uv, xy) in self.face_cel(l, f, c).into_iter().chain(self.cels("dsp_ingame_1evo", l, f, c, 1.0, |_| true)) {
                put(self, &file, uv, xy, 1.0);
            }
        }
        // the round messages (gameplay/hud.json's `messages`: Console_Message_Request_TBL's letters on DSP_MESSAGE, each a
        // layout frame centred at its place; console_round_disp: Round and the round's digit from the intro's timer 149,
        // Ready from 60; the judge (K.O. 1, time over 3, draw 0) for the K.O.'s 2.7 s in the fight camera, sub mode 12)
        // shortcut: the intro's timer from our Ready phase (100 frames for its 149); effect_1's rotation not drawn
        let shown: Vec<(usize, i32)> = match fight.phase {
            Phase::Ready => {
                let t = 149 - fight.pt * 149 / 100;
                let mut v = vec![(17, 149 - t), (18 + (fight.round as usize) % 10, 149 - t)];
                if t < 60 {
                    v.push((33, 60 - t));
                }
                v
            }
            Phase::Ko if fight.pt < 162 => vec![([0, 1, 2, 3, 34][fight.judge()], fight.pt)],
            _ => vec![],
        };
        // Continue uses the original message and numeral atlas. Its original
        // letter effects and the ending/credits presentation remain separate.
        let shown = match self.arcade {
            Some(vf4::arcade::State::Continue { frames }) => vec![(4, 180), (5 + (frames / 60).min(9) as usize, 180)],
            Some(vf4::arcade::State::Cleared) => vec![(31, 180)],
            Some(vf4::arcade::State::GameOver) => vec![(15, 180)],
            _ => shown,
        };
        wide.set(0.0);
        for (id, since) in shown {
            for (i, (c, cels)) in self.message_letters(id).into_iter().enumerate() {
                // effect_1: 3 steps of 4 frames every letter at 0.6 + 0.2 (1 - t / 4), then letter i from t = since - 12 - 4 i:
                // 0.6 for 3 frames, then 0.6 + 1.4 (t - 3) / 9 for 9, then 1
                let t = since - 12 - 4 * i as i32;
                let k = match (since, t) {
                    (..12, _) => 0.6 + 0.2 * (1.0 - (since % 4) as f32 / 4.0),
                    (_, ..3) => 0.6,
                    (_, ..12) => 0.6 + 1.4 * (t - 3) as f32 / 9.0,
                    _ => 1.0,
                };
                for (file, uv, r) in cels {
                    let r = [c.0 + (r[0] - c.0) * k, c.1 + (r[1] - c.1) * k, c.0 + (r[2] - c.0) * k, c.1 + (r[3] - c.1) * k];
                    put(self, &file, uv, r, 1.0);
                }
            }
        }
    }

    /// Cross-fight: one frame of the trails from the shared match's health (0..10000 a side).
    pub fn cross_step(&mut self, health: [i32; 2]) {
        for (t, h) in self.trail.iter_mut().zip(health) {
            t.step((h.clamp(0, 10000) as f32 * MAX_HP as f32 / 10000.0).round(), 0);
        }
    }

    /// Cross-fight: the console's halves for the sides in `sides` (bar, face, name and win marks) and, with
    /// `centre`, its middle (timer and lens). A side alone is cut where its half of the console meets the timer.
    pub fn draw_cross(&mut self, ctx: &egui::Context, sides: [bool; 2], centre: bool, health: [i32; 2], wins: [u32; 2], rounds: u32, time: u32) {
        let screen = crate::art::Screen::fit(ctx.content_rect()).rect;
        let window = crate::hud::play_area(ctx);
        let wide_room = self.wide_room(ctx);
        let at = |x: f32, y: f32| pos2(screen.left() + x * screen.width() / 512.0, screen.top() + y * screen.height() / 448.0);
        // (each half's clip: from its window edge to where the timer's box starts)
        let half = |i: usize| {
            let cut = |x: f32| at(x, 0.0).x + side(screen, wide_room, x);
            if i == 0 {
                Rect::from_min_max(window.left_top(), pos2(cut(205.0), window.bottom()))
            } else {
                Rect::from_min_max(pos2(cut(307.0), window.top()), window.right_bottom())
            }
        };
        let clip = match (sides, centre) {
            (_, true) | ([true, true], _) => window,
            ([true, false], _) => half(0),
            ([false, true], _) => half(1),
            _ => return,
        };
        let painter = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(clip);
        let put = |hud: &mut Self, file: &str, uv: [f32; 4], xy: [f32; 4], alpha: f32| {
            let Some(t) = hud.texture(ctx, file) else { return };
            let [w, h] = t.resolution().map(|s| s.max(1) as f32);
            let rect = Rect::from_two_pos(at(xy[0], xy[1]), at(xy[2], xy[3])).translate(egui::vec2(side(screen, wide_room, (xy[0] + xy[2]) / 2.0), 0.0));
            let (mut u0, mut v0, mut u1, mut v1) = (uv[0] / w, uv[1] / h, uv[2] / w, uv[3] / h);
            if xy[0] > xy[2] {
                (u0, u1) = (u1, u0);
            }
            if xy[1] > xy[3] {
                (v0, v1) = (v1, v0);
            }
            let mut mesh = egui::Mesh::with_texture(t.id());
            mesh.add_rect_with_uv(rect, Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)), Color32::from_white_alpha((alpha * 255.0) as u8));
            painter.add(egui::Shape::mesh(mesh));
        };
        let frame = |hud: &mut Self, l: usize, f: usize, c: (f32, f32), sx: f32| {
            for (file, uv, xy) in hud.cels("dsp_ingame_1evo", l, f, c, sx, |_| true) {
                put(hud, &file, uv, xy, 1.0);
            }
        };
        // the life bars as `draw` lays them out (200 pixels for full health)
        let (black, bar) = ("ui/dsp_ingame_1evo/gam_con_black.png", "ui/dsp_ingame_1evo/gam_con_bar.png");
        for i in (0..2).filter(|&i| sides[i]) {
            let px = |v: f32| (200.0 * v / MAX_HP as f32) as i32 as f32;
            let hp = health[i].clamp(0, 10000) as f32 * MAX_HP as f32 / 10000.0;
            let life = if hp > 0.0 && hp < 1.0 { 1.0 } else { px(hp) };
            let t = self.trail[i];
            let (hit, combo) = (px(t.hit), px(t.combo));
            let (top, bottom) = (38.0, 51.0);
            put(self, black, [0.0, 0.0, 1.0, 13.0], if i == 0 { [22.0, 36.0, 224.0, 51.0] } else { [291.0, 36.0, 493.0, 51.0] }, 1.0);
            let fade = 1.0 - 0.7 * t.since as f32 / 30.0;
            if i == 0 {
                let left = 222.0 - life;
                put(self, bar, [8.0, 0.0, 9.0, 13.0], [left - combo, top, left + 1.0, bottom], 1.0);
                put(self, bar, [16.0, 0.0, 17.0, 13.0], [left - hit, top, left + 1.0, bottom], fade);
                put(self, bar, [0.0, 0.0, 1.0, 13.0], [left, top, left + life + 2.0, bottom], 1.0);
            } else {
                let right = 292.0 + life;
                put(self, bar, [8.0, 0.0, 9.0, 13.0], [right - 1.0, top, right + combo, bottom], 1.0);
                put(self, bar, [16.0, 0.0, 17.0, 13.0], [right - 1.0, top, right + hit, bottom], fade);
                put(self, bar, [0.0, 0.0, 1.0, 13.0], [290.0, top, right, bottom], 1.0);
            }
        }
        frame(self, 1, 0, (256.0, 224.0), 1.0);
        if sides[0] {
            frame(self, 1, 2, (32.0, 32.0), 21.0);
        }
        if sides[1] {
            frame(self, 1, 2, (312.0, 32.0), 21.0);
        }
        if centre {
            let t = time as i32;
            let (sec, cs) = ((t / 60).min(99), t % 60 * 100 / 60);
            let (tens, units) = (sec / 10, sec % 10);
            let units_frame = if tens == 0 && units < 4 { units + 22 } else { units + 11 };
            if sec >= 10 {
                frame(self, 9, (tens + 11) as usize, (235.0, 27.0), 1.0);
            }
            frame(self, 9, units_frame as usize, (if sec >= 10 { 248.0 } else { 243.0 }, 27.0), 1.0);
            frame(self, 9, (cs / 10) as usize, (248.0, 57.0), 1.0);
            frame(self, 9, (cs % 10) as usize, (256.0, 57.0), 1.0);
            frame(self, 1, 3, (256.0, 224.0), 1.0);
        }
        // the win marks' slots exist for one to five rounds to win (layout 6 frames 0..4)
        let rounds = rounds.clamp(1, 5) as usize;
        frame(self, 6, rounds - 1, (256.0, 224.0), 1.0);
        for i in 0..rounds {
            for (s, x) in [(0, 207.0 - 15.0 * i as f32), (1, 307.0 + 15.0 * i as f32)] {
                if sides[s] {
                    let won = wins[s] as usize > i;
                    frame(self, if won { 8 } else { 6 }, if won { 0 } else { 5 }, (x, 68.0), 1.0);
                }
            }
        }
        let faces = self.faces;
        for (s, l, f, c) in [(0, 2, faces[0], (8.0, 54.0)), (1, 3, faces[1], (392.0, 54.0))] {
            if !sides[s] {
                continue;
            }
            for (file, uv, xy) in self.face_cel(l, f, c).into_iter().chain(self.cels("dsp_ingame_1evo", l, f, c, 1.0, |_| true)) {
                put(self, &file, uv, xy, 1.0);
            }
        }
    }

    /// Console_InGame_Update 0x2561a0: gourd and earned drink count.
    /// Command Training hides Dural's counter and moves Shun's below its panel.
    pub fn draw_drinks(&mut self, ctx: &egui::Context, fight: &Fight, command: bool) {
        let char_ids = self.char_ids;
        let training = self.training.is_some();
        let screen = crate::art::Screen::fit(ctx.content_rect()).rect;
        let at = |x, y| pos2(screen.left() + x * screen.width() / 512.0, screen.top() + y * screen.height() / 448.0);
        let painter = ctx.layer_painter(egui::LayerId::background());
        // (Command Training's counter by its 4:3 panel)
        let wide = if command { 0.0 } else { self.wide_room(ctx) };
        let mut put = |file: &str, uv: [f32; 4], xy: [f32; 4], color| {
            let Some(tex) = self.texture(ctx, file) else { return };
            let [w, h] = tex.resolution().map(|v| v as f32);
            let rect = Rect::from_min_max(at(xy[0], xy[1]), at(xy[2], xy[3])).translate(egui::vec2(side(screen, wide, (xy[0] + xy[2]) / 2.0), 0.0));
            painter.image(tex.id(), rect, Rect::from_min_max(pos2(uv[0] / w, uv[1] / h), pos2(uv[2] / w, uv[3] / h)), color);
        };
        for (side, id) in char_ids.into_iter().enumerate() {
            if id != 3 && (id != 13 || command) {
                continue;
            }
            let (x, y) = (if side == 0 { 16.0 } else { 448.0 }, if training || command { 142.0 } else { 92.0 });
            put("ui/dsp_ingame_1evo/gam_lever.png", [112.0, 0.0, 128.0, 16.0], [x, y, x + 16.0, y + 16.0], Color32::WHITE);
            let count = fight.f[side].drinks;
            let mut glyphs = vec![(b'x', x + 16.0), (b'0' + count % 10, x + 40.0)];
            if count >= 10 {
                glyphs.push((b'0' + count / 10, x + 28.0));
            }
            // Ascii_FontType(2), shadow then white at the original offsets.
            for (offset, color) in [(1.0, Color32::BLACK), (0.0, Color32::WHITE)] {
                for &(c, gx) in &glyphs {
                    let code = usize::from(c - 32);
                    let (u, v) = ((code % 32 * 8) as f32, (code / 32 * 16) as f32);
                    // Keep linear sampling inside this cell; the PS2 UV
                    // endpoints otherwise sample the next glyph in egui.
                    put("ui/scroll/_asc_font.png", [u + 0.5, v + 1.5, u + 7.5, v + 15.5], [gx + offset, y + 1.0 + offset, gx + 8.0 + offset, y + 16.0 + offset], color);
                }
            }
        }
    }

    /// Message `id`'s letters (hud.json `messages.list`): each its place and its layout frame's cels there; the digits
    /// (layout 11, frames 3665..: ids 5..14 moved by (-88, -4), 18..28 by (-72, -4)).
    fn message_letters(&self, id: usize) -> Vec<((f32, f32), Vec<(String, [f32; 4], [f32; 4])>)> {
        let m = &self.hud["messages"]["list"][id];
        let Some(l) = m["layout"].as_u64().map(|l| l as usize) else { return Vec::new() };
        let shift = match id {
            5..=14 => (-88.0, -4.0),
            18..=28 => (-72.0, -4.0),
            _ => (0.0, 0.0),
        };
        m["letters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let (x, y, f) = (e[0].as_f64()? as f32 + shift.0, e[1].as_f64()? as f32 + shift.1, e[2].as_f64()? as usize);
                let f = if f >= 3665 { f - 3665 } else { f };
                Some(((x, y), self.cels("dsp_message", l, f, (x, y), 1.0, |_| true)))
            })
            .collect()
    }

    /// A face frame's face: the hidden first cel (the pack keeps shown cels only), the part named as the frame's name cel
    /// (`gam_con_na_1goh.pic` -> `gam_con_face_1goh.pic`) at the Dsp's centre.
    fn face_cel(&self, l: usize, f: usize, c: (f32, f32)) -> Option<(String, [f32; 4], [f32; 4])> {
        let layout = &self.ingame["layouts"][l];
        let parts = layout["parts"].as_array()?;
        let name = layout["frames"][f]["sprites"].as_array()?.iter().find_map(|s| parts.get(s["part"].as_u64()? as usize)?["name"].as_str().filter(|n| n.contains("_na_")))?;
        let face = parts.iter().find(|p| p["name"].as_str() == Some(&name.replace("_na_", "_face_")))?;
        let r: Vec<f32> = face["rect"].as_array()?.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect();
        let [u, v, w, h] = r[..] else { return None };
        let tex = face["tex"].as_str()?.trim_start_matches('_').trim_end_matches(".gs").to_lowercase();
        Some((format!("ui/dsp_ingame_1evo/{tex}.png"), [u, v, u + w, v + h], [c.0, c.1, c.0 + w, c.1 + h]))
    }

    /// A layout's frame of `set` (ui/<set>.json) at a Dsp's centre `c` (+0x24, +0x28; Dsp_Init 0x2c9a10: the screen's
    /// middle) stretched `sx` across about it: its shown cels (parts `keep`), each (atlas file, texels, screen corners).
    fn cels(&self, set: &str, l: usize, f: usize, c: (f32, f32), sx: f32, keep: impl Fn(usize) -> bool) -> Vec<(String, [f32; 4], [f32; 4])> {
        let layout = if set == "dsp_message" { &self.message["layouts"][l] } else { &self.ingame["layouts"][l] };
        let n = |v: &serde_json::Value| -> Option<[f32; 4]> { Some([v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32, v[3].as_f64()? as f32]) };
        layout["frames"][f]["sprites"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["flags"].as_u64().unwrap_or(0) & 1 != 0)
            .filter_map(|s| {
                let p = s["part"].as_u64()? as usize;
                let tex = layout["parts"][p]["tex"].as_str()?.trim_start_matches('_').trim_end_matches(".gs").to_lowercase();
                let d = n(&s["dst"])?;
                keep(p).then(|| (format!("ui/{set}/{tex}.png"), n(&s["src"]), [c.0 + d[0] * sx, c.1 + d[1], c.0 + d[2] * sx, c.1 + d[3]]))
            })
            .filter_map(|(file, uv, xy)| Some((file, uv?, xy)))
            .collect()
    }

    /// Training FREE: lttsDispComboPlate 0x320460 at (8, 26), lttsDispDamagePlate 0x320310 at (8, 48) (`frest` 0x544050's
    /// sprites on _TRA_FREE: caps 4 / 6, the middle 5 stretched, COMBO 7 / DAMAGE 8, digits 20.. 10 apart, "/" 8), the
    /// dummy's gauge at 264..496, y 24 (frtrDamageGaugeDisp: _TRA_COM_BAR's caps 0 / 4, middle 5 x 25, the health left
    /// green 1, the red 2 after it).
    fn draw_training(&mut self, put: &mut dyn FnMut(&mut Self, &str, [f32; 4], [f32; 4], f32), fight: &Fight, c: TrainingCount) {
        let free = "ui/scroll/_tra_free.png";
        let sprite = |hud: &mut Self, put: &mut dyn FnMut(&mut Self, &str, [f32; 4], [f32; 4], f32), (u, v, w, h): (f32, f32, f32, f32), x: f32, y: f32, sx: f32| {
            put(hud, free, [u, v, u + w, v + h], [x, y, x + w * sx, y + h], 1.0);
        };
        let digits = |hud: &mut Self, put: &mut dyn FnMut(&mut Self, &str, [f32; 4], [f32; 4], f32), s: &str, mut x: f32, y: f32| {
            for ch in s.chars() {
                match ch {
                    '0'..='9' => {
                        let d = ch as u32 - '0' as u32;
                        sprite(hud, put, ((d % 8 * 16) as f32, (d / 8 * 16) as f32, 16.0, 16.0), x, y, 1.0);
                        x += 10.0;
                    }
                    _ => {
                        sprite(hud, put, (32.0, 16.0, 16.0, 16.0), x + 1.0, y, 1.0);
                        x += 8.0;
                    }
                }
            }
        };
        for (y, label, mid, right, number, now, best) in
            [(26.0, (0.0, 88.0, 48.0, 16.0), 8.25, 130.0, 68.0, fight.f[1].combo, c.combo_max), (48.0, (48.0, 88.0, 64.0, 16.0), 8.5625, 135.0, 73.0, c.damage, c.damage_max)]
        {
            let x = 8.0;
            sprite(self, put, (208.0, 0.0, 16.0, 24.0), x + 2.0, y, 1.0);
            sprite(self, put, (224.0, 0.0, 16.0, 24.0), x + 8.0, y, mid);
            sprite(self, put, (240.0, 0.0, 16.0, 24.0), x + right, y, 1.0);
            sprite(self, put, label, x + 14.0, y + 5.0, 1.0);
            digits(self, put, &format!("{:03}/{:03}", now.min(999), best.min(999)), x + number, y + 5.0);
        }
        let bar = "ui/scroll/_tra_com_bar.png";
        let red = c.red.clamp(0, 255) as f32;
        let left = (200.0 - red).max(0.0);
        put(self, bar, [0.0, 0.0, 24.0, 24.0], [264.0, 24.0, 288.0, 48.0], 1.0);
        put(self, bar, [24.0, 0.0, 32.0, 24.0], [280.0, 24.0, 480.0, 48.0], 1.0);
        put(self, bar, [32.0, 0.0, 56.0, 24.0], [472.0, 24.0, 496.0, 48.0], 1.0);
        put(self, bar, [40.0, 24.0, 48.0, 40.0], [280.0, 30.0, 280.0 + left, 46.0], 1.0);
        put(self, bar, [32.0, 24.0, 40.0, 40.0], [280.0 + left, 30.0, 280.0 + left + red, 46.0], 1.0);
    }
}

#[cfg(test)]
mod tests {
    /// DrawEnergy's trail: a hit leaves its damage white and red; the red waits 100 frames after the combo, then
    /// drains a little faster each 100 frames.
    #[test]
    fn a_hits_trail_drains_after_the_combo() {
        let mut t = super::Trail { last: 201.0, ..Default::default() };
        t.step(181.0, 1);
        t.step(171.0, 2);
        assert_eq!((t.hit, t.combo), (10.0, 30.0));
        // (the combo over: 100 frames at 0, then 1 a frame)
        for _ in 0..100 {
            t.step(171.0, 0);
        }
        assert_eq!(t.combo, 30.0);
        t.step(171.0, 0);
        assert_eq!((t.combo, t.hit), (29.0, 10.0));
        // (a new round's full health clears it)
        t.step(201.0, 0);
        assert_eq!((t.combo, t.hit), (0.0, 0.0));
    }
}
