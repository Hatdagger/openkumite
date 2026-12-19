//! Cross-fight halves drawn from Dead or Alive 2's and Virtua Fighter 4
//! Evolution's own HUD packs: each side's bar, portrait or face, name and
//! round marks, and the timer when the arena is theirs. Only presentation:
//! health, wins and time come from the shared match.
use super::*;
use crate::games::dead_or_alive::doa2hud;
use crate::games::virtua_fighter::vf4hud;
use crate::hud::{CrossStyle, CrossStyles};
use kumite_game::dead_or_alive::doa2::hud as doa2_hud;
use std::cell::RefCell;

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
    /// The rounds each side had won when this round started (the newest blinks).
    wins_at_start: [u32; 2],
    frame: u32,
}

impl OwnHud {
    /// Load the packs the styles in `own` need. A part whose pack is
    /// missing falls back to the shared HUD (its style cleared in `own`).
    pub fn load(root: &Path, own: &mut overlay::Own) -> Self {
        let wants = |style| own.styles.sides.contains(&Some(style)) || own.styles.centre == Some(style);
        let doa2 = wants(CrossStyle::Doa2).then(|| doa2hud::Hud::load(&load::assets(root, Title::Doa2), own.doa2_chr.map(|c| c.unwrap_or(0)))).flatten();
        let vf4 = wants(CrossStyle::Vf4).then(|| vf4hud::Hud::load(&load::assets(root, Title::Vf4), own.vf4_char.map(|c| c.unwrap_or(0)), false)).flatten();
        let loaded = |s: Option<CrossStyle>| match s {
            Some(CrossStyle::Doa2) if doa2.is_none() => None,
            Some(CrossStyle::Vf4) if vf4.is_none() => None,
            s => s,
        };
        own.styles = CrossStyles { sides: own.styles.sides.map(loaded), centre: loaded(own.styles.centre) };
        Self { styles: own.styles, doa2: doa2.map(RefCell::new), vf4: vf4.map(RefCell::new), ..Default::default() }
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
    pub fn draw(&self, ctx: &egui::Context, g: &Match) {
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
        if let Some(hud) = &self.vf4 {
            let sides = [0, 1].map(|i| s.sides[i] == Some(CrossStyle::Vf4));
            hud.borrow_mut().draw_cross(ctx, sides, s.centre == Some(CrossStyle::Vf4), g.views.each_ref().map(|v| v.health), g.wins, g.rounds, g.clock.min(99 * 60 + 59));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Red;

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
