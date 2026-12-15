//! One interface for a fighter's part of a crossover tick. A seat borrows
//! its live game, including the setup tables that its own simulation needs.
//! Both sides read the last complete frame before either publishes a new view.
use super::*;
use kumite_sim::crossover::Sweep;

enum Fighter<'a> {
    Tag(&'a mut Game),
    Tekken4(&'a mut tekken::t4::T4Fight),
    Virtua(&'a mut Fight, &'a Setup),
    Doa(&'a mut doa2::action::crossover::Cross),
    BloodyRoar(&'a mut br3::Fighter),
}

#[derive(Clone, Copy)]
struct Input {
    pad: Pad,
    actions: Buttons,
}

fn inputs((p, b): (Pad, Buttons)) -> [Input; 2] {
    let actions = Buttons { left: p.left, right: p.right, up: p.up, down: p.down, g: p.buttons & 1 != 0, p: p.buttons & 2 != 0, k: p.buttons & 4 != 0 };
    let pad = Pad { left: b.left, right: b.right, up: b.up, down: b.down, buttons: u8::from(b.g) | (u8::from(b.p) << 1) | (u8::from(b.k) << 2), ..Default::default() };
    [Input { pad: p, actions }, Input { pad, actions: b }]
}

impl Fighter<'_> {
    fn advance(&mut self, input: Input, other: &View, axis: Vec3, phase: Phase) {
        let b = input.actions;
        match self {
            Self::Tag(game) => game.crossover_step(input.pad, other),
            Self::Tekken4(game) => game.crossover_step(input.pad, other, axis),
            Self::Virtua(game, setup) => game.crossover_step(setup, b, other, axis),
            Self::Doa(game) => game.step([b.g, b.p, b.k], [b.left, b.right, b.up, b.down], other, axis),
            Self::BloodyRoar(game) => game.step(b, other, axis, phase),
        }
    }
    fn view(&self) -> View {
        match self {
            Self::Tag(g) => g.fight.crossover_view(&g.spheres()[0]),
            Self::Tekken4(g) => g.crossover_view(0),
            Self::Virtua(g, s) => g.crossover_view(s),
            Self::Doa(g) => g.view(),
            Self::BloodyRoar(g) => g.view(),
        }
    }
    fn body(&self) -> Vec<Sweep> {
        match self {
            Self::Tag(g) => g.spheres()[0].push.iter().map(|s| Sweep { from: s.centre / 1000., to: s.centre / 1000., radius: s.radius / 1000. }).collect(),
            Self::Tekken4(g) => g.crossover_body(),
            Self::Virtua(g, _) => g.crossover_body(),
            Self::Doa(g) => g.body(),
            Self::BloodyRoar(g) => g.body(),
        }
    }
    fn shift(&mut self, delta: Vec3) {
        match self {
            Self::Tag(g) => g.fight.fighters[0].position += delta * 1000.,
            Self::Tekken4(g) => g.crossover_shift(0, delta),
            Self::Virtua(g, _) => g.crossover_shift(delta),
            Self::Doa(g) => g.shift(delta),
            Self::BloodyRoar(g) => g.state.position += delta,
        }
    }
    fn confirm(&mut self, h: &mut Contact) {
        match self {
            Self::Tag(g) => g.fight.crossover_connected(h.blocked, h.counter),
            Self::Tekken4(g) => g.fight.p[0].crossover_connected(h.blocked, h.counter),
            Self::Virtua(g, s) => g.crossover_connected(s, h.blocked, h.counter),
            Self::Doa(g) => g.connected(),
            Self::BloodyRoar(g) => g.connected(h),
        }
    }
    fn receive(&mut self, h: &Contact, source: &View) {
        match self {
            Self::Tag(g) => g.fight.crossover_hit(h, source.position),
            Self::Tekken4(g) => g.crossover_hit(0, h),
            Self::Virtua(g, s) => g.crossover_hit(s, h, source.position),
            Self::Doa(g) => g.hit(h, source),
            Self::BloodyRoar(g) => g.hit(h, source),
        }
    }
}

pub(super) struct Participants<'a> {
    fighters: [Fighter<'a>; 2],
    views: &'a [View; 2],
    hits: &'a mut [Contact],
    axis: Vec3,
    phase: Phase,
}

impl Match {
    // Resolve the supported line-ups once here. No controller owns either
    // the other game's input layout or the other game's reaction code.
    pub(super) fn participants(&mut self) -> Participants<'_> {
        let tekken = self.t4.as_mut().map_or_else(|| Fighter::Tag(&mut self.tekken), Fighter::Tekken4);
        let fighters = match (&mut self.doa2, &mut self.br3) {
            (Some(d), Some(b)) => [Fighter::Doa(d), Fighter::BloodyRoar(b)],
            (None, Some(b)) => [tekken, Fighter::BloodyRoar(b)],
            (Some(d), None) => [tekken, Fighter::Doa(d)],
            (None, None) => [tekken, Fighter::Virtua(&mut self.virtua, &self.setup)],
        };
        Participants { fighters, views: &self.views, hits: &mut self.hits, axis: self.screen_right, phase: self.phase }
    }

    pub(super) fn shift(&mut self, seat: usize, delta: Vec3) {
        self.participants().fighters[seat].shift(delta);
    }
    pub(super) fn refresh(&mut self) {
        self.views = self.participants().fighters.each_ref().map(Fighter::view);
        self.pair_view();
    }
}

impl Participants<'_> {
    pub(super) fn advance(&mut self, pads: (Pad, Buttons)) {
        for (i, (f, input)) in self.fighters.iter_mut().zip(inputs(pads)).enumerate() {
            f.advance(input, &self.views[1 - i], self.axis, self.phase);
        }
    }
    pub(super) fn pair_step(&mut self, seat: usize, pads: (Pad, Buttons)) {
        self.fighters[seat].advance(inputs(pads)[seat], &self.views[1 - seat], self.axis, self.phase);
    }
    pub(super) fn bodies(&self) -> [Vec<Sweep>; 2] {
        self.fighters.each_ref().map(Fighter::body)
    }
    pub(super) fn resolve(&mut self) {
        // A trade confirms both moves before a reaction can interrupt either.
        for h in self.hits.iter_mut() {
            self.fighters[h.attacker].confirm(h);
        }
        for h in self.hits.iter() {
            // Tekken 4 keeps an internal partner for native combo decisions.
            if let Fighter::Tekken4(g) = &mut self.fighters[h.attacker] {
                g.crossover_hit(1, h);
            }
            self.fighters[1 - h.attacker].receive(h, &self.views[h.attacker]);
        }
    }
}
