//! Tag battle and team battle presentation: the benched fighters' skins and names, who controls each side, and the
//! strip of benched fighters under the life bars.
use super::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect};
use kumite_game::crossover::squad::{Format, Squad, Swap};

pub(super) struct Seats {
    pub squad: Squad,
    /// Skins of the benched squad seats (`None` for the two in the match, whose skins are `Runtime::bodies`).
    pub bodies: [Option<Body>; MAX],
    /// Every squad seat's name.
    pub names: [String; MAX],
    /// Every squad seat's player (controls, CPU and script): itself, but P3 plays seat 3 (P2's partner) when P1
    /// fights alone.
    pub player: [usize; MAX],
}

impl Seats {
    pub fn new(squad: Squad, bench: Vec<(Body, String)>, names: &[String; 2], solo_left: bool) -> Self {
        let mut bodies: [Option<Body>; MAX] = Default::default();
        let mut all: [String; MAX] = Default::default();
        all[..2].clone_from_slice(names);
        let first = if solo_left { 3 } else { 2 };
        for (i, (body, name)) in bench.into_iter().enumerate() {
            bodies[first + i] = Some(body);
            all[first + i] = name;
        }
        let player = if solo_left { [0, 1, 3, 2] } else { [0, 1, 2, 3] };
        Self { squad, bodies, names: all, player }
    }
    /// The side a player's controls are on.
    pub fn side_of_player(&self, player: usize) -> usize {
        self.player.iter().position(|&p| p == player).map_or(player % 2, |seat| seat % 2)
    }
}

/// Per side: the squad seat whose controls drive the side's fighter, and whether the CPU plays it. A human member
/// plays their own fighter. A side with one human plays every member's fighter with that human's controls (as in
/// Tekken Tag's single player). The CPU plays only a side with no human.
/// Returned seats are squad seats; `ai` is per squad seat.
pub(super) fn controls(squad: &Squad, ai: &[bool; MAX]) -> [(usize, bool); 2] {
    std::array::from_fn(|side| control(squad.active[side], squad.members(side), ai))
}

fn control(active: usize, mut members: impl Iterator<Item = usize>, ai: &[bool; MAX]) -> (usize, bool) {
    if !ai[active] {
        (active, false)
    } else if let Some(human) = members.find(|&s| !ai[s]) {
        (human, false)
    } else {
        (active, true)
    }
}

impl Runtime {
    /// Follow the squad's fighter changes: the skin, the name and the render caches move with the fighter.
    pub(super) fn apply_swaps(&mut self, swaps: Vec<Swap>) {
        let Some(seats) = self.squad.as_mut() else { return };
        for s in swaps {
            let Some(incoming) = seats.bodies[s.incoming].take() else { continue };
            seats.bodies[s.outgoing] = Some(std::mem::replace(&mut self.bodies[s.side], incoming));
            self.names[s.side] = seats.names[s.incoming].clone();
            self.overlay.rename(s.side, &self.names[s.side]);
            self.sway[s.side] = Default::default();
            self.feet.forget(s.side);
        }
    }
}

/// Under each side's life bar: its other members, with their health (tag battle) or whether they are out (team).
pub(super) fn hud(ctx: &egui::Context, g: &Match, seats: &Seats) {
    if !matches!(g.phase, CrossPhase::Fight | CrossPhase::Ready | CrossPhase::Ko) {
        return;
    }
    let squad = &seats.squad;
    let screen = crate::hud::play_area(ctx);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("squad-bench")));
    let s = (screen.width() / 640.).min(screen.height() / 360.);
    let center = screen.center().x;
    let bg = Color32::from_black_alpha(190);
    let w = 92. * s;
    for side in 0..2 {
        let left = side == 0;
        let mut row = 0.;
        if squad.solo(side) {
            let y = screen.top() + 46. * s;
            let x = if left { center - 34. * s } else { center + 34. * s };
            let align = if left { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
            p.text(pos2(x, y), align, "SOLO  ·  TAKES 2/3 DAMAGE", FontId::proportional(8. * s), Color32::WHITE);
            row += 1.;
        }
        for seat in squad.members(side).filter(|&k| !squad.is_active(k)) {
            let y = screen.top() + 46. * s + row * 15. * s;
            row += 1.;
            let x = if left { center - 34. * s - w } else { center + 34. * s };
            let health = squad.health(g, seat);
            let out = squad.out[seat] || health == 0;
            let col = if out { Color32::GRAY } else { crate::gamedata::cross::color(seats.player[seat]) };
            p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, 13. * s)), 2., bg);
            if squad.format == Format::Tag {
                let fill = w * health as f32 / 10000.;
                let at = if left { x + w - fill } else { x };
                p.rect_filled(Rect::from_min_size(pos2(at, y + 10. * s), vec2(fill, 3. * s)), 0., col);
            }
            let player = seats.player[seat] + 1;
            let label = if out { format!("P{player}  {}  OUT", seats.names[seat]) } else { format!("P{player}  {}", seats.names[seat]) };
            let (at, align) = if left { (pos2(x + w - 3. * s, y + 5. * s), Align2::RIGHT_CENTER) } else { (pos2(x + 3. * s, y + 5. * s), Align2::LEFT_CENTER) };
            p.text(at, align, label, FontId::proportional(8. * s), col);
        }
        if squad.format == Format::Team {
            let won = squad.bouts.iter().filter(|&&w| w == side).count();
            let y = screen.top() + 46. * s + row * 15. * s;
            let x = if left { center - 34. * s } else { center + 34. * s };
            let align = if left { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
            p.text(pos2(x, y), align, format!("BOUTS WON {won}"), FontId::proportional(8. * s), Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_human_plays_both_members() {
        let ai = [false, true, true, true];
        // P1 human with a CPU partner: P1's controls play P3's fighter too.
        assert_eq!(control(2, [0, 2].into_iter(), &ai), (0, false));
        assert_eq!(control(0, [0, 2].into_iter(), &ai), (0, false));
        // Two CPUs: the CPU plays.
        assert_eq!(control(3, [1, 3].into_iter(), &ai), (3, true));
        // Two humans: each plays their own.
        let ai = [false, false, false, false];
        assert_eq!(control(2, [0, 2].into_iter(), &ai), (2, false));
    }
}
