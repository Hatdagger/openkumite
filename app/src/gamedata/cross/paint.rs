use super::*;
/// The select screen's geometry, shared by painting and input so paging matches what is on screen.
/// Each player's fighters are a list of names on their own outer edge (P1 and P3 left, P2 and P4 right);
/// the large portraits fill the middle, or the top on a tall screen.
pub(super) struct Layout {
    pub cols: usize,
    /// Rows of faces each seat's strip shows.
    pub rows: [usize; MAX],
    pub stage_cols: usize,
    pub strips: [Rect; MAX],
    pub heroes: [Rect; MAX],
}
/// The seats on each side: left P1 (P3), right P2 (P4).
pub(super) fn sides(n: usize) -> [Vec<usize>; 2] {
    [(0..n).filter(|i| i % 2 == 0).collect(), (0..n).filter(|i| i % 2 == 1).collect()]
}
pub(super) fn strip_parts(r: Rect, unit: f32) -> [Rect; 4] {
    let pad = (7. * unit).max(4.);
    let inner = r.shrink(pad);
    let head = (inner.height() * 0.085).clamp(26., 50. * unit.max(0.8));
    let pages = head * 0.62;
    let top = Rect::from_min_size(inner.min, vec2(inner.width(), head));
    let line = Rect::from_min_size(pos2(inner.left(), top.bottom()), vec2(inner.width(), pages));
    let foot = Rect::from_min_max(pos2(inner.left(), inner.bottom() - head), inner.max);
    let grid = Rect::from_min_max(pos2(inner.left(), line.bottom() + pad * 0.5), pos2(inner.right(), foot.top() - pad));
    [top, line, grid, foot]
}
impl Layout {
    pub fn new(screen: Rect, n: usize) -> Self {
        let r = screen;
        let portrait = r.height() > r.width() * 1.08;
        let unit = (r.width() / 1400.).min(r.height() / 810.).max(0.60);
        let bar = if portrait { 0.065 } else { 0.087 };
        let body = rect(r, 0., bar, 1., 1. - 2. * bar);
        let (heroes, left, right) = if portrait {
            let h = if n > 2 { 0.44 } else { 0.40 };
            (rect(body, 0., 0., 1., h), rect(body, 0., h, 0.5, 1. - h), rect(body, 0.5, h, 0.5, 1. - h))
        } else {
            let w = if n == 2 { 0.2 } else { 0.18 };
            (rect(body, w, 0., 1. - 2. * w, 1.), rect(body, 0., 0., w, 1.), rect(body, 1. - w, 0., w, 1.))
        };
        let mut strips = [Rect::NOTHING; MAX];
        let mut cards = [Rect::NOTHING; MAX];
        let mut rows = [1; MAX];
        for (k, (side, seats)) in [left, right].into_iter().zip(sides(n)).enumerate() {
            let column = rect(heroes, 0.5 * k as f32, 0., 0.5, 1.);
            for (j, &i) in seats.iter().enumerate() {
                let share = 1. / seats.len() as f32;
                strips[i] = rect(side, 0., j as f32 * share, 1., share);
                cards[i] = rect(column, 0., j as f32 * share, 1., share);
                let grid = strip_parts(strips[i], unit)[2];
                rows[i] = ((grid.height() / (36. * unit).max(26.)).floor() as usize).max(1);
            }
        }
        Self { cols: 1, rows, stage_cols: if portrait { 3 } else { 5 }, strips, heroes: cards }
    }
    pub fn per(&self) -> [usize; MAX] {
        self.rows.map(|r| r * self.cols)
    }
}

const INK: Color32 = Color32::from_rgb(13, 14, 20);
const EDGE: Color32 = Color32::from_rgb(54, 57, 70);
const PANEL: Color32 = Color32::from_rgb(32, 34, 45);
const DIM: Color32 = Color32::from_rgb(181, 183, 198);
const LIGHT: Color32 = Color32::from_rgb(251, 250, 248);
fn rect(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x * r.width(), y * r.height()), vec2(w * r.width(), h * r.height()))
}
fn grid(r: Rect, n: usize, cols: usize, rows: usize) -> Rect {
    let w = 1. / cols as f32;
    let h = 1. / rows as f32;
    let cell = rect(r, (n % cols) as f32 * w, (n / cols) as f32 * h, w, h);
    cell.shrink(cell.width().min(cell.height()) * 0.04)
}
fn short(game: Game) -> &'static str {
    match game {
        Game::T3 => "T3",
        Game::Ttt => "TAG",
        Game::T4 => "T4",
        Game::Vf4 => "VF4",
        Game::Doa2 => "DOA2",
        Game::Tobal2 => "TOBAL 2",
        Game::Sc2 => "SOULCALIBUR II",
        Game::Sc1 => "SOULCALIBUR",
        Game::Br1 => "BR1",
        Game::Br2 => "BR2",
        Game::Br3 => "BR3",
    }
}
fn label(name: &str) -> String {
    name.split(" / ").next().unwrap_or(name).to_uppercase()
}
struct Canvas {
    p: egui::Painter,
    at: Option<Pos2>,
    cells: Vec<(Rect, usize, Op)>,
    layout: Layout,
    unit: f32,
}
impl Canvas {
    // Clip the sweep to this seat, even when several pads lock together.
    fn sweep(&self, r: Rect, at: f32, tint: Color32) {
        if !(0.0..1.).contains(&at) {
            return;
        }
        let p = self.p.with_clip_rect(r);
        let x = r.left() + r.width() * (1.48 * at - 0.24);
        let skew = r.width() * 0.115;
        let edge = [pos2(x - skew, r.bottom()), pos2(x + skew, r.top())];
        for (width, alpha) in [(0.14, 0.075), (0.042, 0.14), (0.004, 0.55)] {
            p.line_segment(edge, Stroke::new((r.width() * width).max(1.), tint.gamma_multiply(alpha)));
        }
    }
    fn sparks(&self, r: Rect, seat: usize, locked: bool, when: Option<Instant>) {
        let p = self.p.with_clip_rect(r);
        let tint = color(seat);
        let clock = self.p.ctx().input(|i| i.time % 120.) as f32;
        let active = when.map(|t| t.elapsed().as_secs_f32() / if locked { 0.36 } else { 0.18 }).filter(|&t| t < 1.);
        if let Some(t) = active {
            self.sweep(r, t, tint);
            self.border(r, tint.gamma_multiply(1. - t), self.unit * 5.);
        }
        for k in 0..18 {
            let z = (k + seat * 19) as f32;
            let u = (clock * (0.17 + (z * 0.59).fract() * 0.13) + z * 0.38).fract();
            let x = (z * 0.618 + u * 0.16).fract();
            let at = pos2(r.left() + r.width() * x, r.bottom() - r.height() * u);
            let light = (std::f32::consts::PI * u).sin() * if locked { 0.76 } else { 0.44 };
            let size = self.unit * (1. + (z * 0.65).fract() * 1.9);
            p.circle_filled(at, size * 2.3, tint.gamma_multiply(light * 0.18));
            p.line_segment([at, at + vec2(size, -size * 1.7)], Stroke::new(size, tint.gamma_multiply(light)));
        }
    }
    fn fill(&self, r: Rect, col: Color32) {
        self.p.rect_filled(r, 0., col);
    }
    fn border(&self, r: Rect, col: Color32, w: f32) {
        self.p.rect_stroke(r, 3., Stroke::new(w.max(1.), col), egui::StrokeKind::Inside);
    }
    fn shade(&self, r: Rect, a: Color32, b: Color32) {
        let mut mesh = egui::Mesh::default();
        for (p, c) in [(r.left_top(), a), (r.right_top(), a), (r.right_bottom(), b), (r.left_bottom(), b)] {
            mesh.colored_vertex(p, c)
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(2, 3, 0);
        self.p.add(mesh);
    }
    fn text(&self, r: Rect, s: &str, col: Color32, size: f32, align: Align2) {
        let font = if size < 0. { FontId::proportional(-size) } else { display(size) };
        let mut galley = self.p.layout_no_wrap(s.to_string(), font.clone(), col);
        let scale = (r.width() / galley.size().x.max(1.)).min(r.height() / galley.size().y.max(1.));
        if scale < 1. {
            galley = self.p.layout_no_wrap(s.to_string(), FontId::new((font.size * scale).max(1.), font.family), col)
        }
        self.p.galley(align.align_size_within_rect(galley.size(), r).min, galley, col);
    }
    fn title(&self, r: Rect, s: &str, col: Color32) {
        self.text(r, s, col, r.height() * 0.94, Align2::CENTER_CENTER)
    }
    fn hit(&mut self, r: Rect, i: usize, op: Op) {
        self.cells.push((r, i, op));
        if self.at.is_some_and(|p| r.contains(p)) {
            self.border(r, GOLD, 1.6 * self.unit)
        }
    }
    fn button(&mut self, r: Rect, s: &str, i: usize, op: Op, col: Color32) {
        let bright = col != PANEL && col != INK;
        self.p.rect_filled(r, 4., col);
        if !bright {
            self.border(r, EDGE, self.unit)
        }
        self.text(r.shrink2(vec2(r.width() * 0.06, 1.)), s, if bright { INK } else { LIGHT }, 0.64 * r.height(), Align2::CENTER_CENTER);
        self.hit(r, i, op);
    }
    fn image(&self, t: &egui::TextureHandle, r: Rect, flip: bool, fit: bool) {
        let aspect = t.aspect_ratio();
        let ratio = r.aspect_ratio() / aspect;
        let (w, h) = if fit { (ratio.recip().min(1.), ratio.min(1.)) } else { (1., 1.) };
        let (u, v) = if fit { (1., 1.) } else { (ratio.min(1.), ratio.recip().min(1.)) };
        let mut uv = Rect::from_min_size(pos2((1. - u) * 0.5, (1. - v) * 0.24), vec2(u, v));
        if flip {
            std::mem::swap(&mut uv.min.x, &mut uv.max.x)
        }
        self.p.image(t.id(), rect(r, (1. - w) * 0.5, (1. - h) * 0.4, w, h), uv, Color32::WHITE);
    }
}
impl Menu {
    fn portrait(&mut self, c: &Canvas, g: usize, k: usize, alt: bool) -> Option<egui::TextureHandle> {
        let key = self.games[g].fighters[k].choices.first()?;
        self.picker.art.load(c.p.ctx(), self.picker.root.as_ref()?, key, Some((k, alt)))
    }
    fn hero(&mut self, c: &mut Canvas, r: Rect, i: usize) {
        let s = self.seats[i];
        let title = self.games[s.game].game;
        let color = color(i);
        let count = self.count();
        let duo = count == 2;
        let right = duo && i == 1;
        let wide = duo && r.aspect_ratio() > 1.18;
        let base = color.gamma_multiply(0.47);
        // (the fighter in 3D shows through: only a tint over it)
        let live = self.picker.art.showcase.as_ref().is_some_and(|sh| sh.shows(i, self.pick(i)));
        if live {
            c.shade(r, base.gamma_multiply(0.35), Color32::TRANSPARENT);
        } else {
            c.fill(r, INK);
            c.shade(r, base, color.gamma_multiply(0.14));
        }
        for n in 0..3 {
            let x = r.left() + r.width() * (0.44 + 0.12 * n as f32);
            c.p.line_segment([pos2(x, r.bottom()), pos2(x + 0.24 * r.width(), r.top())], Stroke::new(0.045 * r.width(), Color32::from_white_alpha(10)));
        }
        let flip = match title {
            Game::T4 => [1, 5, 7, 8, 10, 12, 14, 15, 17].contains(&s.fighter),
            Game::Ttt => [1, 4, 5, 6, 7, 9, 10, 12, 14, 17].contains(&s.fighter),
            Game::Br3 => [1, 4, 6, 7, 8, 9].contains(&s.fighter),
            _ => false,
        } ^ (i % 2 == 1);
        if let Some(tex) = self.portrait(c, s.game, s.fighter, s.costume > 0).filter(|_| !live) {
            let image = if wide { rect(r, if right { 0. } else { 0.38 }, 0., 0.62, 1.) } else { r };
            c.image(&tex, image, flip, wide || title == Game::Doa2);
        }
        c.shade(rect(r, 0., 0.42, 1., 0.58), Color32::TRANSPARENT, Color32::from_black_alpha(if wide { 120 } else { 225 }));
        if !self.picker.fx.still {
            c.sparks(r, i, self.picker.ready[i], self.picker.fx.pulse[i]);
        }
        let panel = if wide { rect(r, if right { 0.48 } else { 0.064 }, 0.17, 0.456, 0.66) } else { rect(r, 0.052, 0.045, 0.896, 0.91) };
        let a = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        let strip = rect(panel, 0., 0., 1., (if wide { 0.13 } else { 0.105 } as f32).min(44. * c.unit / panel.height()));
        let badge = strip.width().min(strip.height() * 8.);
        let badge = Rect::from_min_size(pos2(if right { strip.right() - badge } else { strip.left() }, strip.top()), vec2(badge, strip.height()));
        let id = rect(badge, if right { 0.74 } else { 0. }, 0., 0.26, 1.);
        c.p.rect_filled(id, 3., color);
        c.title(id.shrink(1.), &format!("P{}", i + 1), INK);
        let status = if s.cpu {
            "CPU"
        } else if self.picker.pads[i] {
            "PAD"
        } else {
            "HUMAN"
        };
        let control = rect(badge, if right { 0.24 } else { 0.30 }, 0., 0.42, 1.);
        c.fill(control, Color32::from_black_alpha(192));
        c.border(control, if self.picker.pads[i] { color } else { EDGE }, 1.);
        c.text(control.shrink(2.), status, LIGHT, -control.height() * 0.53, Align2::CENTER_CENTER);
        if self.picker.phase == Phase::Fighters {
            c.hit(control, i, Op::Cpu)
        }
        if let Some(team) = self.team_of(i) {
            let tag = rect(strip, 0.65, 0., 0.35, 1.);
            c.fill(tag, Color32::from_black_alpha(190));
            c.title(tag.shrink(2.), if team == 0 { "TEAM A" } else { "TEAM B" }, color)
        }
        let name = label(&self.fighter(s).label);
        let nr = if wide { rect(panel, 0., 0.15, 1., 0.41) } else { rect(panel, 0., 0.555, 1., 0.19) };
        c.text(nr.translate(vec2(0., 2. * c.unit)), &name, Color32::BLACK, nr.height(), a);
        c.text(nr, &name, LIGHT, nr.height(), a);
        let line = rect(panel, 0., if wide { 0.56 } else { 0.74 }, 1., if wide { 0.105 } else { 0.082 });
        c.text(line, &title.part().name().to_uppercase(), color, -(line.height() * 0.76).min(16. * c.unit), a);
        let len = self.fighter(s).choices.len();
        let taken = (0..count).any(|j| j != i && self.picker.ready[j] && self.pick(i) == self.pick(j));
        let value = if taken {
            "TAKEN".into()
        } else if len == 1 {
            "DEFAULT".into()
        } else {
            format!("OUTFIT  {:02} / {:02}", s.costume + 1, len)
        };
        let bar = rect(panel, if right { 0.4 } else { 0. }, if wide { 0.76 } else { 0.85 }, 0.6, if wide { 0.19 } else { 0.15 });
        c.fill(bar, Color32::from_black_alpha(147));
        c.border(bar, EDGE, 1.);
        c.text(rect(bar, 0.17, 0., 0.66, 1.), &value, if taken { GOLD } else { LIGHT }, -(bar.height() * 0.43).min(15. * c.unit), Align2::CENTER_CENTER);
        if len > 1 && self.picker.phase == Phase::Fighters && !self.picker.ready[i] {
            for (x, op, l) in [(0., Op::Outfit(-1), "<"), (0.8, Op::Outfit(1), ">")] {
                let b = rect(bar, x, 0., 0.2, 1.);
                c.title(b.shrink(b.height() * 0.14), l, LIGHT);
                c.hit(b, i, op)
            }
        }
    }
    /// A seat's fighters: two columns of faces on its outer edge, scrolling a row at a time.
    fn lane(&mut self, c: &mut Canvas, r: Rect, i: usize, rows: usize) {
        let s = self.seats[i];
        let accent = color(i);
        let n = self.count();
        let ready = self.picker.ready[i];
        let list = self.picker.titles[i];
        let right = i % 2 == 1;
        c.fill(r, INK);
        c.shade(r, accent.gamma_multiply(0.10), Color32::TRANSPARENT);
        c.fill(if right { rect(r, 0.985, 0., 0.015, 1.) } else { rect(r, 0., 0., 0.015, 1.) }, accent);
        let [top, line, cards, commit] = strip_parts(r, c.unit);
        let cols = c.layout.cols;
        let per = cols * rows;
        let (which, total) = if let Some(g) = list { (g, self.games.len()) } else { (s.fighter, self.games[s.game].fighters.len()) };
        let pages = total.div_ceil(per);
        let pg = which / per;
        if let Some(g) = list {
            c.text(top, short(self.games[g].game), LIGHT, top.height() * 0.7, Align2::CENTER_CENTER);
            c.text(line, "CHOOSE A GAME", DIM, -line.height() * 0.62, Align2::CENTER_CENTER);
        } else {
            let title = self.games[s.game].game;
            for (x, w, label, op) in [(0., 0.2, "<", Op::Game(-1)), (0.2, 0.6, short(title), Op::Games), (0.8, 0.2, ">", Op::Game(1))] {
                let b = rect(top, x, 0., w, 1.);
                c.text(b, label, LIGHT, top.height() * 0.72, Align2::CENTER_CENTER);
                if !ready {
                    c.hit(b, i, op)
                }
            }
            c.text(rect(line, 0.25, 0., 0.5, 1.), &format!("{} FIGHTERS", total), DIM, -line.height() * 0.62, Align2::CENTER_CENTER);
        }
        if pages > 1 {
            for (x, l, d) in [(0., "^", -1), (0.8, "v", 1)] {
                let b = rect(line, x, 0., 0.2, 1.);
                c.text(b, &format!("{l} {:02}", if d < 0 { pg + 1 } else { pages }), DIM, -line.height() * 0.6, Align2::CENTER_CENTER);
                if !ready {
                    c.hit(b, i, Op::Page(d))
                }
            }
        }
        let a = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        for (slot, k) in (pg * per..total.min(pg * per + per)).enumerate() {
            let h = 1. / rows as f32;
            let row = rect(cards, 0., slot as f32 * h, 1., h).shrink2(vec2(0., 1.5));
            let (g, f, op) = if list.is_some() { (k, 0, Op::Title(k)) } else { (s.game, k, Op::Pick(k)) };
            let sel = k == which;
            let name = if list.is_some() { self.games[g].game.part().name().to_uppercase() } else { label(&self.games[g].fighters[f].label) };
            let unavailable = if list.is_some() { self.taken(i, g) } else { self.games[g].fighters[f].choices.iter().all(|key| (0..n).any(|j| j != i && self.picker.ready[j] && self.pick(j) == key)) };
            if sel {
                c.p.rect_filled(row, 3., accent);
            } else {
                c.p.rect_filled(row, 3., if slot % 2 == 0 { PANEL } else { INK });
            }
            let text = row.shrink2(vec2(row.width() * 0.05, row.height() * 0.12));
            let ink = if sel {
                INK
            } else if unavailable {
                EDGE
            } else {
                LIGHT
            };
            if unavailable {
                c.text(text, "FULL", GOLD, -text.height() * 0.6, if right { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER });
            }
            let shown = rect(text, if right { 0.18 } else { 0. }, 0., 0.82, 1.);
            c.text(shown, &name, ink, text.height() * 0.92, a);
            if sel && !self.picker.fx.still {
                let glow = 0.5 + 0.5 * (c.p.ctx().input(|i| i.time % 120.) as f32 * 4.).sin();
                c.border(row, LIGHT.gamma_multiply(0.25 + 0.35 * glow), 1.5 * c.unit);
            }
            if !ready {
                c.hit(row, i, op)
            }
        }
        if ready {
            c.fill(cards, Color32::from_black_alpha(204));
            c.border(cards, accent, 1.);
            c.title(rect(cards, 0.1, 0.3, 0.8, 0.14), "READY", accent);
            let waiting = (0..n).filter(|&j| !self.picker.ready[j]).map(|j| format!("P{}", j + 1)).collect::<Vec<_>>().join("  ");
            if !waiting.is_empty() {
                c.text(rect(cards, 0.05, 0.48, 0.9, 0.06), &format!("WAITING FOR  {waiting}"), LIGHT, -cards.width() * 0.06, Align2::CENTER_CENTER);
            }
            c.hit(cards, i, Op::Back);
        }
        if !ready {
            let title = list.is_some();
            c.button(rect(commit, 0., 0., 0.24, 1.), if title { "B" } else { "Y" }, i, if title { Op::Back } else { Op::Random }, PANEL);
        }
        let label = if ready {
            "B   UNLOCK"
        } else if list.is_some() {
            "A   SELECT"
        } else {
            "A   READY"
        };
        let b = if ready { commit } else { rect(commit, 0.28, 0., 0.72, 1.) };
        c.button(b, label, i, if ready { Op::Back } else { Op::Confirm }, if ready { PANEL } else { accent });
    }
}
impl Menu {
    fn venue(&mut self, c: &mut Canvas, r: Rect) {
        let (name, key) = &self.stages[self.stage];
        let image = self.picker.root.as_ref().and_then(|root| self.picker.art.load(c.p.ctx(), root, key, None));
        if let Some(tex) = image
            && !self.picker.art.preview.as_ref().is_some_and(|p| p.ready(key))
        {
            c.image(&tex, r, false, false)
        }
        c.shade(r, Color32::TRANSPARENT, Color32::from_black_alpha(102));
        let (prefix, name) = name.split_once(" · ").unwrap_or(("", name));
        let width = if r.aspect_ratio() < 1.4 { 0.88 } else { 0.64 };
        for i in 0..self.count() {
            let seat = self.seats[i];
            let label = format!("P{}  {}", i + 1, label(&self.fighter(seat).label));
            let b = rect(r, 0.04 + width * i as f32 / self.count() as f32, 0.07, width / self.count() as f32, 0.1);
            c.fill(b, Color32::from_black_alpha(193));
            c.text(b.shrink(3.), &label, color(i), -14. * c.unit, Align2::CENTER_CENTER);
            c.hit(b, i, Op::Back)
        }
        c.text(rect(r, 0.043, 0.56, 0.86, 0.09), prefix, GOLD, -18. * c.unit, Align2::LEFT_CENTER);
        c.text(rect(r, 0.04, 0.63, 0.92, 0.31), &name.to_uppercase(), LIGHT, r.height() * 0.29, Align2::LEFT_CENTER);
    }
    fn stages(&mut self, c: &mut Canvas, r: Rect) {
        let cols = c.layout.stage_cols;
        let ids = self.filtered();
        let count = ids.len();
        let per = cols * 2;
        let pg = ids.iter().position(|&i| i == self.stage).unwrap_or(0) / per;
        c.fill(r, INK);
        let bar = rect(r, 0.035, 0.042, 0.93, 0.14);
        c.title(rect(bar, 0., 0., 0.205, 1.), &format!("ARENA    {count}"), LIGHT);
        let step = 0.5 / ARENA_TABS.len() as f32;
        for (i, (key, _)) in ARENA_TABS.iter().enumerate() {
            let b = rect(bar, 0.22 + i as f32 * step, 0., step - 0.006, 1.);
            c.button(b, key, 0, Op::Filter(i), if i == self.picker.filter { GOLD } else { PANEL });
        }
        for (x, d, l) in [(0.735, -1, "<"), (0.94, 1, ">")] {
            c.button(rect(bar, x, 0., 0.06, 1.), l, 0, Op::Page(d), PANEL)
        }
        c.text(rect(bar, 0.8, 0., 0.135, 1.), &format!("{} / {}", pg + 1, count.div_ceil(per)), DIM, -15. * c.unit, Align2::CENTER_CENTER);
        let cards = rect(r, 0.03, 0.21, 0.94, 0.74);
        for (k, &i) in ids.iter().skip(pg * per).take(per).enumerate() {
            let b = grid(cards, k, cols, 2);
            let (name, key) = &self.stages[i];
            let (game, name) = name.split_once(" · ").unwrap_or(("", name));
            let image = self.picker.root.as_ref().and_then(|root| self.picker.art.load(c.p.ctx(), root, key, None));
            if let Some(tex) = image {
                c.image(&tex, b, false, false)
            } else {
                let accent = if game == "TAG" { color(0) } else { color(2) };
                c.shade(b, accent.gamma_multiply(0.42), PANEL);
                c.title(rect(b, 0.32, 0.06, 0.63, 0.65), &format!("{:02}", i + 1), Color32::from_white_alpha(60))
            }
            c.shade(rect(b, 0., 0.36, 1., 0.64), Color32::TRANSPARENT, Color32::from_black_alpha(230));
            let tag = rect(b, 0., 0., 0.29, 0.235);
            c.fill(tag, if i == self.stage { GOLD } else { INK });
            c.title(tag, game, if i == self.stage { INK } else { LIGHT });
            c.title(rect(b, 0.03, 0.60, 0.94, 0.34), &name.to_uppercase(), LIGHT);
            c.border(b, if i == self.stage { GOLD } else { EDGE }, if i == self.stage { 3. * c.unit } else { 1. });
            c.hit(b, 0, Op::Pick(i));
        }
    }
    fn header(&self, c: &mut Canvas, r: Rect) {
        c.fill(r, INK);
        let thin = r.aspect_ratio() < 12.;
        let picking = self.picker.phase == Phase::Fighters;
        let back = rect(r, 0.018, 0.19, if thin { 0.08 } else { 0.034 }, 0.62);
        c.button(back, "<", 0, Op::Exit, PANEL);
        if !thin {
            c.title(rect(r, 0.062, 0.2, 0.122, 0.60), "OPENKUMITE", LIGHT);
            c.text(rect(r, 0.2, 0., 0.094, 1.), "CROSS-FIGHT", DIM, -14. * c.unit, Align2::LEFT_CENTER)
        }
        let steps = rect(r, if thin { 0.115 } else { 0.315 }, 0., if thin { 0.455 } else { 0.342 }, 1.);
        for (i, (phase, k)) in [(Phase::Fighters, "FIGHTERS"), (Phase::Arena, "ARENA")].iter().enumerate() {
            let b = grid(steps, i, 2, 1);
            let active = self.picker.phase == *phase;
            let label = if thin { k.to_string() } else { format!("0{}  {k}", i + 1) };
            c.text(b, &label, if active { GOLD } else { DIM }, -15. * c.unit, Align2::CENTER_CENTER);
            if active {
                c.fill(rect(b, 0.1, 0.94, 0.8, 0.06), GOLD)
            }
            if !picking && *phase == Phase::Fighters {
                c.hit(b, 0, Op::Exit)
            }
        }
        if picking {
            let counts = if thin { rect(r, 0.58, 0.18, 0.28, 0.64) } else { rect(r, 0.792, 0.20, 0.122, 0.6) };
            for n in 2..=4 {
                c.button(grid(counts, n - 2, 3, 1), &format!("{n}P"), 0, Op::Count(n), if self.count() == n { GOLD } else { PANEL })
            }
            if self.count() >= 3 && !thin {
                c.button(rect(r, 0.68, 0.22, 0.10, 0.56), self.format().label(), 0, Op::Teams, PANEL)
            }
        }
        c.button(rect(r, if thin { 0.87 } else { 0.925 }, 0.22, if thin { 0.11 } else { 0.056 }, 0.56), "MENU", 0, Op::Settings, PANEL)
    }
    fn footer(&self, c: &mut Canvas, r: Rect) {
        c.fill(r, INK);
        let thin = r.aspect_ratio() < 12.;
        let format = self.format();
        let tag = if self.count() == 3 && format.squad() {
            if self.picker.solo_left {
                "P1   VS   P2 + P3"
            } else {
                "P1 + P3   VS   P2"
            }
        } else if self.count() == 4 && format.paired() {
            "P1 + P3   VS   P2 + P4"
        } else if self.count() < 4 {
            "START   Join player"
        } else {
            "FREE FOR ALL"
        };
        let (text, right) = match self.picker.phase {
            Phase::Fighters => (
                if thin {
                    "LB RB  Game    X  Outfit    A  Ready    B  Undo"
                } else {
                    "LB  RB   Game         X   Outfit         Y   Random         A   Ready         B   Unlock         LT  RT   Page         L3   Games"
                },
                tag,
            ),
            Phase::Arena => ("LB  RB   Game      LT  RT   Page      Y   Random", "A    FIGHT  >"),
        };
        if self.picker.phase == Phase::Fighters {
            c.text(rect(r, 0.036, 0., 0.66, 1.), text, DIM, -16. * c.unit, Align2::LEFT_CENTER);
            c.text(rect(r, 0.716, 0., 0.25, 1.), right, GOLD, -16. * c.unit, Align2::RIGHT_CENTER)
        } else {
            c.button(rect(r, 0.03, 0.17, 0.14, 0.66), "<  BACK", 0, Op::Back, PANEL);
            c.text(rect(r, 0.198, 0., 0.348, 1.), text, DIM, -16. * c.unit, Align2::LEFT_CENTER);
            let (label, op) = if self.count() == 2 { ("ONLINE", Op::Online) } else { ("RANDOM", Op::Random) };
            c.button(rect(r, 0.572, 0.17, 0.14, 0.66), label, 0, op, PANEL);
            c.button(rect(r, 0.74, 0.17, 0.23, 0.66), right, 0, Op::Confirm, GOLD);
        }
    }
    pub(super) fn paint(&mut self, ctx: &egui::Context, mouse: Option<Pos2>, message: Option<&str>) {
        let r = ctx.content_rect();
        let n = self.count();
        let mut c = Canvas { p: ctx.layer_painter(egui::LayerId::background()), at: mouse, cells: vec![], layout: Layout::new(r, n), unit: (r.width() / 1400.).min(r.height() / 810.).max(0.60) };
        let portrait = r.height() > r.width();
        let bar = if portrait { 0.065 } else { 0.087 };
        let body = rect(r, 0., bar, 1., 1. - 2. * bar);
        self.picker.lanes.clear();
        self.header(&mut c, rect(r, 0., 0., 1., bar));
        self.footer(&mut c, rect(r, 0., 1. - bar, 1., bar));
        if self.picker.phase == Phase::Arena {
            let h = if portrait { 0.58 } else { 0.54 };
            self.picker.lanes.push((body, 0));
            self.venue(&mut c, rect(body, 0., 0., 1., h));
            self.stages(&mut c, rect(body, 0., h, 1., 1. - h))
        } else {
            let layout = Layout::new(r, n);
            let mut boxes = [[0.0; 3]; 2];
            for i in 0..n {
                if !self.picker.ready[i] {
                    self.picker.lanes.push((layout.strips[i], i));
                }
                let card = layout.heroes[i].shrink(2. * c.unit);
                if n == 2 {
                    let at = |p: Pos2| [(p.x - r.left()) / r.width(), (p.y - r.top()) / r.height()];
                    let [x, y] = at(card.center());
                    boxes[i] = [x, y, card.height() / r.height()];
                }
                self.hero(&mut c, card, i);
                self.lane(&mut c, layout.strips[i], i, layout.rows[i]);
                c.border(layout.strips[i], EDGE, 1.);
            }
            self.picker.boxes = (n == 2).then_some(boxes);
            if n == 2 {
                let mid = layout.heroes[0].right_center();
                let vs = Rect::from_center_size(mid + vec2(0., -layout.heroes[0].height() * 0.12), vec2(layout.heroes[0].width() * 0.3, layout.heroes[0].height() * 0.1));
                c.title(vs, "VS", GOLD);
                if !self.picker.ready.contains(&true) {
                    let b = Rect::from_center_size(vs.center_bottom() + vec2(0., vs.height() * 0.5), vec2(vs.width() * 0.6, vs.height() * 0.45));
                    c.button(b, "SWAP", 0, Op::Swap, INK)
                }
            }
        }
        let fx = &self.picker.fx;
        if !fx.still {
            if let Some(t) = fx.transition {
                let progress = t.elapsed().as_secs_f32() / 0.42;
                if self.picker.phase == Phase::Arena {
                    c.sweep(rect(body, 0., 0., 1., if portrait { 0.58 } else { 0.54 }), progress, GOLD);
                } else {
                    c.sweep(body, progress, GOLD)
                }
            }
            if let Some(t) = fx.rejected {
                let alpha = (1. - t.elapsed().as_secs_f32() * 4.).max(0.);
                if alpha > 0. {
                    c.border(body, color(1).gamma_multiply(alpha), 4. * c.unit);
                }
            }
        }
        if let Some(k) = self.picker.settings {
            c.cells.clear();
            c.fill(r, Color32::from_black_alpha(196));
            let panel = Rect::from_center_size(r.center(), vec2((r.height() * 0.76).min(r.width() * 0.94), r.height() * 0.84));
            c.fill(panel, INK);
            c.border(panel, EDGE, 1.);
            c.title(rect(panel, 0.07, 0.04, 0.86, 0.105), "CROSS-FIGHT", GOLD);
            let items = self.options();
            let row = 0.57 / items.len() as f32;
            for (j, (value, _)) in items.iter().enumerate() {
                c.button(rect(panel, 0.11, 0.17 + row * j as f32, 0.78, row * 0.9), value, 0, Op::Setup(j), if j == k { GOLD } else { PANEL })
            }
            for (i, caption) in
                ["L3   Games        R3   CPU        START   Menu", "P1   WASD   F / G         P2   Arrows   Enter / Back", "P3   IJKL   N / M          P4   Num 8456   0 / ."].iter().enumerate()
            {
                c.text(rect(panel, 0.05, 0.77 + i as f32 * 0.06, 0.90, 0.055), caption, DIM, -16. * c.unit, Align2::CENTER_CENTER)
            }
        } else if let Some(text) = self.picker.message.as_ref().filter(|(_, t)| t.elapsed().as_secs_f32() < 2.4).map(|p| p.0.as_str()).or(message) {
            let toast = rect(r, 0.1, 0.88, 0.80, 0.075);
            c.fill(toast, Color32::from_black_alpha(232));
            c.text(toast.shrink(5.), text, GOLD, -18. * c.unit, Align2::CENTER_CENTER);
        }
        if self.picker.settings.is_some() {
            self.picker.lanes.clear();
        }
        self.picker.cells = c.cells;
    }
}
