use super::*;

#[test]
fn local_pad_mirrors_only_the_horizontal_axis() {
    let pad = Buttons { left: true, down: true, p: true, ..Default::default() };
    assert_eq!(command(pad, true), button::LEFT | button::DOWN | button::SQUARE);
    assert_eq!(command(pad, false), button::RIGHT | button::DOWN | button::SQUARE);
    let mut chord = Buttons { p: true, k: true, ..Default::default() };
    assert_eq!(command(chord, true), button::CIRCLE);
    chord.g = true;
    assert_eq!(command(chord, true), button::SQUARE | button::CROSS | button::CIRCLE | button::R1);
    chord.k = false;
    assert_eq!(command(chord, true), button::TRIANGLE);
}

#[test]
fn pal_preserves_single_frame_commands_and_idle_cpu_handoff() {
    for rate in [50, 60] {
        let mut clock = Clock::new(rate);
        let updates = (0..600).filter(|_| clock.sample(0, true).is_some()).count();
        assert_eq!(updates as u32, rate * 10);
        assert_eq!(clock.frames(rate), 60);
    }
    let mut clock = Clock::new(50);
    assert_eq!(clock.sample(0, false), Some((0, false)));
    assert_eq!(clock.sample(button::SQUARE, false), None);
    assert_eq!(clock.sample(0, true), Some((button::SQUARE, false)));
    assert_eq!(clock.sample(0, true), Some((0, true)));
}

#[test]
fn motion_and_collision_share_the_glb_coordinate_system() {
    let mut r = Ram::default();
    let (f, model, mat, set, p) = (0x100, 0x300, 0x500, 0x700, 0x900);
    r.w32(f + 0x110, model);
    r.w32(model + 0x1c, mat);
    for i in 0..4 {
        r.wf32(mat + i * 20, 1.);
    }
    r.wv4(mat + 48, [100., -125., -50., 1.]);
    let axis = Mat4::from_translation(Vec3::X);
    let pose = palette(&r, f, &[Bone::default(), Bone { slot: Some(6), inverse_bind: Mat4::IDENTITY, ..Default::default() }], axis);
    assert_eq!(pose.skin[0], Mat4::IDENTITY);
    assert_eq!(pose.slots[6], Vec3::new(2., 1.25, 0.5));
    assert_eq!(pose.skin[1], Mat4::from_translation(pose.slots[6]));
    r.w32(set + 0x34, 2);
    r.w32(set + 0x3c, p);
    r.w32(p + 4, mat);
    r.w32(p + 8, 17);
    r.wf32(p + 0x2c, 25.);
    r.wv4(p + 0x30, [100., -125., -50., 1.]);
    r.w32(p + 64, 1);
    r.wf32(p + 64 + 0x2c, 50.);
    for strike in [true, false] {
        let (s, limb) = volumes(&r, set, strike, axis);
        assert_eq!((s.len(), limb), (1, 17));
        assert_eq!(s[0].to, pose.slots[6]);
        assert_eq!(s[0].radius, 0.25);
    }
}

fn disc(code: &str) -> Runtime {
    let root = std::env::var_os("BR3_EXPORT").unwrap();
    use crate::bloody_roar::{assets::br3::read_program, fight::br3::GameImage};
    let root = std::path::PathBuf::from(root);
    let program = read_program(&root).unwrap();
    let vm = Machine::new(&program, Box::new(GameImage(root))).unwrap();
    Runtime::load(Box::new(vm), code, 0).unwrap()
}

fn advance(rt: &mut Runtime, s: &mut State, p: Buttons) {
    let other = View { position: s.position + Vec3::X * 2.5, forward: Vec3::NEG_X, health: 10000, ..Default::default() };
    rt.step(s, &[vec![], vec![]], p, &other, Vec3::X, Phase::Fight);
}

#[test]
#[ignore = "requires BR3_EXPORT from a local game disc"]
fn jenny_matches_practice_attack_ticks_and_change() {
    // SLES-50203 practice, costume 1. Ages in the PS2 motion counter
    // are one-based. Several host frames can show the same age.
    let mut rt = disc("JEN");
    let punch = Buttons { p: true, ..Default::default() };
    let kick = Buttons { k: true, ..Default::default() };
    for (pad, id, first, damage, level) in [(punch, 144, 9, 9, Level::High), (kick, 160, 11, 20, Level::High), (Buttons { k: true, ..punch }, 190, 23, 5, Level::Mid)] {
        let mut state = State { health: 10000, gauge: READY, ..Default::default() };
        rt.reset(false, false, READY, false);
        let mut frames = std::collections::BTreeSet::new();
        let mut change = None;
        for i in 0..75 {
            advance(&mut rt, &mut state, if i == 0 { pad } else { Buttons::default() });
            let sample = state.live.as_ref().unwrap();
            if sample.action == id {
                let age = state.frame + 1;
                if state.beast {
                    change.get_or_insert(age);
                }
                if let Some(a) = &sample.view.attack {
                    assert_eq!((a.native_damage, a.level, a.damage), (damage, level, damage * HP_SCALE));
                    assert_eq!(a.counter_damage, (damage * 0x99 / 0x80) * HP_SCALE);
                    frames.insert(age);
                }
            }
        }
        assert_eq!(frames.first(), Some(&first), "action {id}, active {frames:?}");
        if id == 190 {
            // The form flips between the completed 16th and 17th ticks.
            assert_eq!(change, Some(17));
            assert_eq!(frames, (23..=28).collect());
            assert!(state.beast);
        }
    }
}

#[test]
#[ignore = "requires BR3_EXPORT from a local game disc"]
fn jenny_can_chain_a_second_punch_and_confirm_once() {
    let mut rt = disc("JEN");
    let mut s = State { health: 10000, gauge: READY, ..Default::default() };
    let mut moves = vec![];
    for i in 0..90 {
        let press = i == 0 || (s.live.as_ref().is_some_and(|l| l.action == 144) && s.frame == 10);
        advance(&mut rt, &mut s, Buttons { p: press, ..Default::default() });
        let sample = s.live.as_ref().unwrap();
        if let Some(a) = &sample.view.attack {
            if s.connected {
                continue;
            }
            moves.push((sample.action, s.frame + 1, a.native_damage));
            rt.connected(&mut Contact { attacker: 1, blocked: false, counter: false, point: Vec3::ZERO, attack: a.clone() });
            s.connected = true;
        }
    }
    assert_eq!(moves, [(144, 9, 9), (295, 10, 10)]);
}

#[test]
#[ignore = "requires BR3_EXPORT from a local game disc"]
fn cpu_continues_after_a_throw_or_round_and_restarts_with_a_fresh_match() {
    let mut rt = disc("JEN");
    rt.cpu = true;
    let seed = rt.brain + 0x10;
    let initial = rt.vm.ram.r32(seed);
    let mut state = State { health: 10000, gauge: READY, ..Default::default() };
    for _ in 0..180 {
        advance(&mut rt, &mut state, Buttons::default());
    }
    let advanced = rt.vm.ram.r32(seed);
    assert_ne!(advanced, initial);
    for beast in [false, true] {
        rt.reset(beast, false, READY, true);
        assert_eq!(rt.vm.ram.r32(seed), advanced);
    }
    rt.reset(false, false, READY, false);
    assert_eq!(rt.vm.ram.r32(seed), initial);
}

#[test]
#[ignore = "requires BR3_EXPORT from a local game disc"]
fn a_cpu_can_attack_after_recovering_from_a_foreign_hit() {
    let mut rt = disc("JEN");
    let mut state = State { health: 10000, gauge: READY, ..Default::default() };
    let me = rt.slots[0];
    // A recovered standing guest used to carry both impact flags through
    // every remaining tick. 0x162118 then abandons its attack scripts.
    rt.vm.ram.w32(me + 0x12c, 0x7001_4000);
    rt.cpu = true;
    let attacked = (0..360).any(|_| {
        let other = View { position: state.position + Vec3::X, forward: Vec3::NEG_X, health: 10000, ..Default::default() };
        rt.step(&mut state, &[vec![], vec![]], Buttons::default(), &other, Vec3::X, Phase::Fight);
        state.live.as_ref().is_some_and(|sample| sample.view.attack.is_some())
    });
    assert!(attacked, "CPU did not return to attacking after recovery");
    assert_eq!(rt.vm.ram.r32(me + 0x12c) & 0x6000_0000, 0);
}
