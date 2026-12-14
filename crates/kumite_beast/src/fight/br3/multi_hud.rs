//! The HUD of the 4-fighter fights (engine addition, `multi`): the game's HUD shows the fighters of slots 0 and 1
//! (the fight's script makes their gauges and plates); the fighters of slots 2 and 3 get the same pieces smaller,
//! under their side's (slot 2 under slot 0 on the left, slot 3 under slot 1 on the right):
//!
//! - the life bar and the beast meter: the game's gauge tasks (0x146ae8, op 21) copied for the other fighter, their
//!   records scaled about the side's corner (`HUD_SCALE`; the gauge's code moves a bar by its texture's offset, a
//!   copy marked `GAUGE_SCALED` scales that move too), so the game's own code sizes, colours and hides them;
//! - the name plate (its name's picture from the HUD's set, `NAMES`), and the beast meter's plate: drawn by the
//!   engine's task (`UPDATE_MULTI_HUD`, right after the copied life bar) where the game's own pieces of the side are,
//!   moved and scaled the same way, shown while they are;
//! - FREE FOR ALL: each fighter's round wins (`MultiState::wins`) as the game's round marks (its marks count the
//!   sides' wins, which here are the slots' own), the game's marks left out (`multi_hud_hides`); 2 VS 2 keeps the
//!   game's, per team.
//!
//! State: in the RAM (the copied gauges, the engine's task) and `MultiState` (which gauges were copied)

use super::Machine;
use super::multi::MultiMode;
use super::sprite::UPDATE_SPRITE;
use super::task;

/// The game's gauge task's update (`prog::w3d`).
const UPDATE_GAUGE: u32 = 0x0014_6ae8;
/// The engine's HUD task's update (not a program address: `Machine::update` runs `update_multi_hud`).
pub const UPDATE_MULTI_HUD: u32 = 0xe000_0001;
/// A gauge's flag (its +4) the engine sets on its copies: the bars' move by their texture offset scaled too
/// (0x146e5c).
pub(crate) const GAUGE_SCALED: u32 = 0x4000_0000;
/// The pool the gauges' records come from, the fighters' table, the screen's offset (x, y), the rounds to win.
const POOL: u32 = 0x001f_4e78;
const FIGHTERS: u32 = 0x001f_54f8;
const SCREEN_OFFSET: u32 = 0x001f_41b8;
const ROUNDS: u32 = 0x001f_52c2;

/// The size of slot 2's / 3's pieces against slot 0's / 1's.
const HUD_SCALE: f32 = 0.7;
/// The scale's fixed points (x left side, x right side, y), and where the y fixed point goes: the life bars' corner
/// (the frame's outer top corner) and the beast meters' (their plate's outer top corner).
const LIFE_ANCHOR: [f32; 4] = [20.0, 624.0, 36.0, 84.0];
const BEAST_ANCHOR: [f32; 4] = [22.0, 618.0, 380.0, 347.0];

/// The fighters' name plates in the HUD's set (its image 0) by the game's character number (1..=14): the pieces
/// (u, v, w, h) and their centres' x from the plate's (the HUD script's own names: one piece each, URANUS on two).
const NAMES: [&[(i32, i32, i32, i32, f32)]; 14] = [
    &[(0, 184, 48, 12, 0.0)],
    &[(0, 220, 72, 12, 0.0)],
    &[(0, 244, 80, 12, 0.0)],
    &[(48, 184, 40, 12, 0.0)],
    &[(80, 232, 48, 12, 0.0)],
    &[(64, 208, 40, 12, 0.0)],
    &[(80, 244, 48, 12, 0.0)],
    &[(0, 232, 80, 12, 0.0)],
    &[(72, 220, 40, 12, 0.0)],
    &[(0, 196, 40, 12, 0.0)],
    &[(88, 184, 48, 12, 0.0)],
    &[(40, 196, 40, 12, 0.0)],
    &[(160, 64, 62, 12, 0.0)],
    &[(224, 32, 32, 12, -15.0), (224, 44, 32, 12, 15.0)],
];
/// The plates' centres on the game's HUD (left, right; y 58).
const NAME_X: [f32; 2] = [64.0, 576.0];
const NAME_Y: f32 = 58.0;
/// The round marks: the dark one and the lit one's texture rectangles, their places (each side's first round mark
/// nearest the timer), y, the scale.
const MARK_UV: [i32; 2] = [160, 192];
const MARK_X: [[f32; 2]; 2] = [[266.0, 250.0], [374.0, 390.0]];
const MARK_Y: f32 = 70.0;
const MARK_SCALE: f32 = 0.5;
/// The beast meter's plate (u, v, w, h).
const BEAST_PLATE: [i32; 4] = [128, 152, 128, 16];

/// A sprite of the HUD the engine follows.
#[derive(Clone, Copy)]
struct HudSprite {
    x: f32,
    y: f32,
    visible: bool,
    rgba: u32,
    tex: u32,
}

impl Machine {
    /// The frame's end in a 4-fighter fight (after the tasks ran): the game's new gauges of slots 0 / 1 copied for
    /// slots 2 / 3, the copies of gauges gone ended, the engine's HUD task made once a life bar was copied.
    pub(super) fn multi_hud_frame(&mut self) {
        let Some(m) = self.multi.as_ref() else { return };
        let mut copied = m.hud_gauges.clone();
        let mut hud_task = m.hud_task;
        let gauges = self.tasks_of(UPDATE_GAUGE);
        // copies whose gauge is gone end with it
        copied.retain(|&(src, copy)| {
            if gauges.contains(&src) {
                return true;
            }
            if gauges.contains(&copy) {
                self.ram.w32(copy, 0xf0);
            }
            false
        });
        for &(src, copy) in &copied {
            self.multi_gauge_follow(src, copy);
        }
        for &g in &gauges {
            if self.ram.r32(g + 4) & GAUGE_SCALED != 0 || copied.iter().any(|&(s, _)| s == g) {
                continue;
            }
            let f = self.ram.r32(g + 0xc);
            let Some(slot) = (0..2u32).find(|&k| f != 0 && self.ram.r32(FIGHTERS + 4 * k) == f) else { continue };
            let other = self.ram.r32(FIGHTERS + 4 * (slot + 2));
            if other == 0 {
                continue;
            }
            let copy = self.multi_gauge_copy(g, other, slot as usize);
            if copy == 0 {
                continue;
            }
            copied.push((g, copy));
            if self.ram.r32(g + 4) & 1 != 0 && (hud_task == 0 || !self.tasks_of(UPDATE_MULTI_HUD).contains(&hud_task)) {
                hud_task = task::create_after(&mut self.ram, copy, UPDATE_MULTI_HUD, 4);
                if hud_task != 0 {
                    self.ram.w32(hud_task, 0);
                }
            }
        }
        if let Some(m) = self.multi.as_mut() {
            m.hud_gauges = copied;
            m.hud_task = hud_task;
        }
    }

    /// The data of every task running `update`.
    fn tasks_of(&self, update: u32) -> Vec<u32> {
        let head = super::ram_map::TASK_HEAD;
        let mut out = Vec::new();
        let mut node = self.ram.r32(head);
        let mut guard = 0;
        while node != head && guard < 100_000 {
            if self.ram.r32(node + 8) == update {
                out.push(node + 0x10);
            }
            node = self.ram.r32(node);
            guard += 1;
        }
        out
    }

    /// The scale's fixed points for a gauge (its flag 1 a life bar, else a beast meter) on `side`: (x, y, y's new
    /// place).
    fn hud_anchor(life: bool, side: usize) -> (f32, f32, f32) {
        let a = if life { LIFE_ANCHOR } else { BEAST_ANCHOR };
        (a[side], a[2], a[3])
    }

    /// A point of slot `side`'s HUD moved to the HUD of the slot under it.
    fn hud_point(life: bool, side: usize, x: f32, y: f32) -> (f32, f32) {
        let (ax, ay, ny) = Self::hud_anchor(life, side);
        (ax + (x - ax) * HUD_SCALE, ny + (y - ay) * HUD_SCALE)
    }

    /// The gauge task `g` (of the fighter of slot `side`) copied for the fighter `f` right after it: its data and
    /// records (from the gauges' pool) copied, the records' places, targets and steps moved and scaled (`hud_point`),
    /// marked `GAUGE_SCALED`; a life bar's values made the fighter's (its full value +0x34 the health +0x254, the
    /// value and the trailing value its damage +0x244, the recoverable +0x248). The copy's data, 0 when none.
    fn multi_gauge_copy(&mut self, g: u32, f: u32, side: usize) -> u32 {
        let c = task::create_after(&mut self.ram, g, UPDATE_GAUGE, 0x50);
        if c == 0 {
            return 0;
        }
        self.ram.copy(c, g, 0x50);
        self.ram.w32(c + 0xc, f);
        let flags = self.ram.r32(g + 4);
        self.ram.w32(c + 4, flags | GAUGE_SCALED);
        let life = flags & 1 != 0;
        for o in [0x10u32, 0x14, 0x18, 0x1c] {
            let r = self.ram.r32(g + o);
            if r == 0 {
                continue;
            }
            let n = self.f_123544(POOL, 0x70);
            if n == 0 {
                self.ram.w32(c + o, 0);
                continue;
            }
            self.ram.copy(n, r, 0x70);
            for p in [0x20u32, 0x30] {
                let (x, y) = Self::hud_point(life, side, self.ram.rf32(n + p), self.ram.rf32(n + p + 4));
                self.ram.wf32(n + p, x);
                self.ram.wf32(n + p + 4, y);
            }
            for p in [0x40u32, 0x44, 0x50, 0x54] {
                self.ram.wf32(n + p, self.ram.rf32(n + p) * HUD_SCALE);
            }
            self.ram.w32(c + o, n);
        }
        if life {
            self.ram.wf32(c + 0x34, self.ram.ri32(f + 0x254) as f32);
            self.ram.w32(c + 0x30, 0);
            let damage = self.ram.ri32(f + 0x244).max(0) as f32;
            self.ram.wf32(c + 0x38, damage);
            self.ram.wf32(c + 0x3c, damage);
            self.ram.wf32(c + 0x40, self.ram.ri32(f + 0x248) as f32);
        }
        c
    }

    /// A copied gauge kept with the game's: hidden with it (its flag 0x10, which the fight's script sets and
    /// clears) and its records where the game's are (moved and scaled: the script slides the gauges in and out).
    fn multi_gauge_follow(&mut self, src: u32, copy: u32) {
        let f = self.ram.r32(src + 0xc);
        let side = (f != 0 && self.ram.r32(FIGHTERS + 4) == f) as usize;
        let flags = self.ram.r32(src + 4);
        let c = self.ram.r32(copy + 4);
        self.ram.w32(copy + 4, (c & !0x10) | (flags & 0x10));
        let life = flags & 1 != 0;
        for o in [0x10u32, 0x14, 0x18, 0x1c] {
            let (r, n) = (self.ram.r32(src + o), self.ram.r32(copy + o));
            if r == 0 || n == 0 {
                continue;
            }
            let (x, y) = Self::hud_point(life, side, self.ram.rf32(r + 0x20), self.ram.rf32(r + 0x24));
            self.ram.wf32(n + 0x20, x);
            self.ram.wf32(n + 0x24, y);
            // (the copy's own steps off: it follows)
            self.ram.w32(n, self.ram.r32(n) & !4);
        }
    }

    /// The HUD's sprites the engine follows: the name plates (y 58, the left / right one), the dark round marks
    /// (`MARK_X`, by side and round), the beast meters' plates (`BEAST_PLATE`).
    fn hud_sprites(&self) -> ([Option<HudSprite>; 2], [[Option<HudSprite>; 2]; 2], [Option<HudSprite>; 2]) {
        let (mut names, mut marks, mut plates) = ([None; 2], [[None; 2]; 2], [None; 2]);
        for s in self.tasks_of(UPDATE_SPRITE) {
            if self.ram.r32(s) != 1 {
                continue;
            }
            let uvwh = [self.ram.ri32(s + 0x38), self.ram.ri32(s + 0x3c), self.ram.ri32(s + 0x40), self.ram.ri32(s + 0x44)];
            let sp = HudSprite {
                x: self.ram.rf32(s + 0x50),
                y: self.ram.rf32(s + 0x54),
                visible: self.ram.r32(s + 4) & 1 == 0,
                rgba: self.ram.r32(s + 0x78),
                tex: self.ram.r32(s + 0x10),
            };
            let side = (sp.x >= 320.0) as usize;
            if sp.y == NAME_Y && (uvwh[1] >= 184 || (uvwh[0] >= 160 && uvwh[1] < 64 + 12)) && uvwh[3] == 12 {
                // (URANUS has two pieces: the first one found stands for the plate)
                if names[side].is_none() {
                    names[side] = Some(sp);
                }
            } else if uvwh == [MARK_UV[0], 32, 32, 32] && sp.y == MARK_Y {
                if let Some(r) = MARK_X[side].iter().position(|&x| x == sp.x) {
                    marks[side][r] = Some(sp);
                }
            } else if uvwh == BEAST_PLATE {
                plates[side] = Some(sp);
            }
        }
        (names, marks, plates)
    }

    /// Whether the game's sprite `s` is left out of the frame (FREE FOR ALL: the game's round marks, the engine
    /// draws each fighter's).
    pub(super) fn multi_hud_hides(&self, s: u32) -> bool {
        if !self.multi.as_ref().is_some_and(|m| m.mode == MultiMode::FreeForAll) || self.ram.rf32(s + 0x54) != MARK_Y {
            return false;
        }
        let (u, v, w) = (self.ram.ri32(s + 0x38), self.ram.ri32(s + 0x3c), self.ram.ri32(s + 0x40));
        MARK_UV.contains(&u) && v == 32 && w == 32 && self.ram.rf32(s + 0x60) == MARK_SCALE
    }

    /// The engine's HUD task (`UPDATE_MULTI_HUD`): message bit 1 ends it; each frame the name plates and the beast
    /// meters' plates of slots 2 / 3 where the game's of slots 0 / 1 are (moved, scaled, shown while they are), and
    /// in FREE FOR ALL every fighter's round marks.
    pub fn update_multi_hud(&mut self, t: u32, msg: u32) -> bool {
        if msg != 0 {
            if msg & 1 != 0 {
                task::remove(&mut self.ram, t);
                return true;
            }
            return false;
        }
        let Some(m) = self.multi.as_ref() else { return false };
        let (mode, fighters, wins) = (m.mode, m.fighters, m.wins);
        let (names, marks, plates) = self.hud_sprites();
        let need = (self.ram.ri16(ROUNDS).max(1) as usize).min(2);
        for side in 0..2usize {
            let slot = side + 2;
            let present = self.ram.r32(FIGHTERS + 4 * slot as u32) != 0;
            if present
                && let (Some(n), Some((ch, _))) = (names[side], fighters[slot])
                && n.visible
                && (1..=14).contains(&ch)
            {
                for &(u, v, w, h, dx) in NAMES[ch as usize - 1] {
                    let (x, y) = Self::hud_point(true, side, NAME_X[side] + dx, NAME_Y);
                    self.hud_piece(n.tex, [u, v, w, h], x, y, HUD_SCALE, n.rgba);
                }
            }
            if present && let Some(p) = plates[side].filter(|p| p.visible) {
                let (x, y) = Self::hud_point(false, side, p.x, p.y);
                self.hud_piece(p.tex, BEAST_PLATE, x, y, HUD_SCALE, p.rgba);
            }
            if mode != MultiMode::FreeForAll {
                continue;
            }
            // each fighter's round marks: slot `side`'s where the game has them, slot 2 / 3's under it
            for (slot, under) in [(side, false), (slot, true)] {
                if self.ram.r32(FIGHTERS + 4 * slot as u32) == 0 {
                    continue;
                }
                for r in 0..need {
                    let Some(mk) = marks[side][r].filter(|m| m.visible) else { continue };
                    let (mut x, mut y, mut scale) = (MARK_X[side][r], MARK_Y, MARK_SCALE);
                    if under {
                        (x, y) = Self::hud_point(true, side, x, y);
                        scale *= HUD_SCALE;
                    }
                    self.hud_piece(mk.tex, [MARK_UV[0], 32, 32, 32], x, y, scale, mk.rgba);
                    if (wins[slot] as usize) > r {
                        self.hud_piece(mk.tex, [MARK_UV[1], 32, 32, 32], x, y, scale, 0x8080_8080);
                    }
                }
            }
        }
        false
    }

    /// One piece of the HUD's set drawn as the game's scaled sprites are (`sprite_draw`): centred on (x, y), its
    /// texture rectangle scaled, depth the HUD's.
    fn hud_piece(&mut self, tex: u32, uvwh: [i32; 4], x: f32, y: f32, scale: f32, rgba: u32) {
        let sx = self.ram.ri16(SCREEN_OFFSET) as i32;
        let sy = self.ram.ri16(SCREEN_OFFSET + 2) as i32;
        let (w, h) = ((uvwh[2] as f32 * scale).round() as i32, (uvwh[3] as f32 * scale).round() as i32);
        self.prim_scaled_uv(0, x.round() as i32 + sx, y.round() as i32 + sy, 0xff_ffff, w, h, rgba.to_le_bytes(), tex, uvwh);
    }
}
