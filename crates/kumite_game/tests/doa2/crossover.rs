//! The crossover adapter on the pack's Kasumi (OK_DOA2_ASSETS, a pack's assets/; skipped without it): her size and
//! floor contact in metres, her blows seen by the match, a foreign blow's reaction, guard, hold and throw resolved by
//! the game's own hit code.
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use glam::Vec3;
use kumite_game::dead_or_alive::doa2::action::crossover::Cross;
use kumite_sim::crossover::{Attack, Contact, Level, View};

fn kasumi() -> Option<Cross> {
    let root = std::path::PathBuf::from(std::env::var_os("OK_DOA2_ASSETS")?);
    Some(Cross::load(&root, "kasumi", 5, 0, 0.25, false).unwrap())
}

/// A foreign fighter standing 0.9 m in front of her, facing her.
fn foe(x: &Cross) -> View {
    let at = x.position() + Vec3::NEG_X * 0.9;
    View { position: at.with_y(0.25), forward: Vec3::X, health: 10000, hurt: vec![], ..Default::default() }
}

fn idle(x: &mut Cross, n: usize, buttons: [bool; 3], dirs: [bool; 4]) {
    for _ in 0..n {
        let f = foe(x);
        x.step(buttons, dirs, &f, Vec3::NEG_X);
    }
}

fn blow(level: Level, knockdown: bool) -> Contact {
    let attack = Attack {
        name: "test".into(),
        level,
        damage: 1500,
        native_damage: 15,
        impulses: None,
        turn: None,
        limb: 0,
        stun: 0,
        knockdown,
        counter_knockdown: knockdown,
        rise: None,
        counter_stun: 0,
        guard_stun: 0,
        kick: None,
        counter_damage: 1500,
        unblockable: false,
        volumes: vec![],
    };
    Contact { attacker: 0, blocked: false, counter: false, point: Vec3::Y, attack }
}

#[test]
fn kasumi_stands_on_the_floor_at_her_size() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 30, [false; 3], [false; 4]);
    let bones = x.f.sides[0].sk.bones;
    let ys: Vec<f32> = bones.iter().map(|b| b.0[3][1]).collect();
    // bones 3 / 9: the ankles; 1 the head (its root, the neck)
    let (feet, head) = (ys[3].min(ys[9]) - 0.25, ys[1] - 0.25);
    eprintln!("ankles {feet}, head {head}, pelvis {}", ys[2] - 0.25);
    assert!((0.03..0.15).contains(&feet), "feet on the floor: {feet}");
    assert!((1.0..1.45).contains(&head), "head {head}");
    let v = x.view();
    assert!(!v.hurt.is_empty() && !v.air && !v.down && v.health == 10000);
}

#[test]
fn her_punch_is_an_attack_with_volumes() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    let mut seen = None;
    for k in 0..30 {
        let f = foe(&x);
        x.step([false, k < 3, false], [false; 4], &f, Vec3::NEG_X);
        if let Some(a) = x.view().attack {
            seen = Some(a);
            break;
        }
    }
    let a = seen.expect("P makes an active blow");
    eprintln!("{} {:?} {} volumes {}", a.name, a.level, a.damage, a.volumes.len());
    assert!(!a.volumes.is_empty() && a.damage > 0);
}

#[test]
fn a_foreign_blow_takes_her_own_reaction_and_the_damage() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    let f = foe(&x);
    x.hit(&blow(Level::Mid, false), &f);
    idle(&mut x, 1, [false; 3], [false; 4]);
    let s = x.f.sides[0];
    eprintln!("state {:x} action {:x} health {}", s.state, s.action, x.health);
    assert!(matches!(s.state, 8 | 9), "a hit reaction");
    assert_eq!(x.health, 8500);
    idle(&mut x, 200, [false; 3], [false; 4]);
    assert_eq!(x.f.sides[0].state, 0, "she recovers");
    let f = foe(&x);
    x.hit(&blow(Level::Mid, true), &f);
    // (a crumple staggers first: she lies down within its reaction)
    let mut down = 0;
    for _ in 0..240 {
        idle(&mut x, 1, [false; 3], [false; 4]);
        down += usize::from(x.view().down);
    }
    eprintln!("after a knockdown: down {down} frames");
    assert!(down > 0, "a knockdown lays her down");
}

/// A knockdown takes her own reaction of its kind (Attack::rise): a blow down (T4 Jin's 0x4085, its hips never over
/// 0.05 of their height) drops her to the floor, a launch (0x4070, 0.87) throws her up.
#[test]
fn a_foreign_knockdown_down_or_up_takes_her_reaction_of_its_kind() {
    for (rise, up) in [(0.044, false), (0.87, true)] {
        let Some(mut x) = kasumi() else { return };
        idle(&mut x, 10, [false; 3], [false; 4]);
        let f = foe(&x);
        x.hit(&Contact { attack: Attack { rise: Some(rise), ..blow(Level::Mid, true).attack }, ..blow(Level::Mid, true) }, &f);
        let pelvis = |x: &Cross| x.f.sides[0].sk.bones[2].0[3][1] - 0.25;
        let (first, mut top, mut down) = (pelvis(&x), pelvis(&x), false);
        for _ in 0..120 {
            idle(&mut x, 1, [false; 3], [false; 4]);
            top = top.max(pelvis(&x));
            down |= x.f.sides[0].state == 0xC;
        }
        eprintln!("rise {rise}: her pelvis {first} -> highest {top}, down {down}");
        assert!(down, "the knockdown takes her down");
        assert_eq!(top / first - 1.0 > 0.5, up, "{rise}: her pelvis rose to {top} from {first}");
    }
}

#[test]
fn guard_and_hold_take_a_foreign_blow() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [true, false, false], [false; 4]);
    assert!(x.view().guard, "FREE guards");
    let f = foe(&x);
    x.hit(&Contact { blocked: true, ..blow(Level::Mid, false) }, &f);
    idle(&mut x, 1, [true, false, false], [false; 4]);
    eprintln!("guarded: state {:x}", x.f.sides[0].state);
    assert_eq!(x.health, 10000);
    idle(&mut x, 60, [false; 3], [false; 4]);
    // 7 + FREE pressed together: her high hold (state 5)
    idle(&mut x, 2, [true, false, false], [true, false, true, false]);
    assert_eq!(x.f.sides[0].state, 5);
    let f = foe(&x);
    x.hit(&blow(Level::High, false), &f);
    idle(&mut x, 1, [false; 3], [false; 4]);
    eprintln!("hold: state {:x} action {:x} held {}", x.f.sides[0].state, x.f.sides[0].action, x.held);
    assert!(x.held && x.paired, "the hold takes it");
    assert_eq!(x.health, 10000);
    let mut n = 0;
    while x.paired && n < 400 {
        idle(&mut x, 1, [false; 3], [false; 4]);
        n += 1;
        if x.pair_recovered() {
            break;
        }
    }
    eprintln!("hold over after {n}: partner health {}", x.partner_health);
    assert!(x.partner_health < 10000, "the hold hurts");
}

#[test]
fn her_throw_lands_on_a_standing_partner() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    let mut f = foe(&x);
    f.position = x.position() + Vec3::NEG_X * 0.6;
    f.health = 6000;
    f.hurt = vec![kumite_sim::crossover::Sweep { from: f.position + Vec3::Y, to: f.position + Vec3::Y, radius: 0.3 }];
    let mut grabbed = false;
    for k in 0..30 {
        x.step([k < 2, k < 2, false], [false; 4], &f, Vec3::NEG_X);
        if let Some(g) = x.grab(&f) {
            assert!(g.touches(&f));
            x.begin_throw(&f);
            grabbed = true;
            break;
        }
    }
    assert!(grabbed, "F+P reaches");
    x.step([false; 3], [false; 4], &f, Vec3::NEG_X);
    assert!(x.paired && x.f.sides[1].b32 == 1, "the throw lands");
    // the partner keeps its own health, less the throw's
    for _ in 0..200 {
        x.step([false; 3], [false; 4], &f, Vec3::NEG_X);
    }
    let h = x.view_of(1).health;
    assert!(h < 6000 && h > 0, "partner health {h}");
}

#[test]
fn her_win_plays_the_games_win_pose_view() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    x.victory(0);
    for _ in 0..60 {
        let f = foe(&x);
        x.pose_step(&f);
    }
    // camera mode 11 (0x224F40) on her win pose's view record, looking at her
    let (eye, target, _) = x.camera();
    eprintln!("mode {:x}, eye {eye}, target {target}, her {}", x.f.cam.x7cb, x.position());
    assert_eq!(x.f.cam.x7cb, 0xB);
    assert!(target.with_y(0.0).distance(x.position().with_y(0.0)) < 0.01 && eye.distance(target) < 4.0);
}

#[test]
fn a_lethal_foreign_blow_knocks_her_out_and_she_stays_down() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    x.health = 1000;
    let f = foe(&x);
    x.hit(&blow(Level::Mid, false), &f);
    // the game's K.O. (0x2D51E0, scene 2): her reaction, the collapse, then down (state 0xC) to stay; her pad acts no more
    let (mut first, mut up) = (None, 0);
    for k in 0..600 {
        idle(&mut x, 1, [false, k % 7 == 0, false], [false; 4]);
        let s = x.f.sides[0];
        if s.state == 0xC {
            first.get_or_insert(k);
        } else if first.is_some() {
            up += 1;
        }
    }
    eprintln!("down from frame {first:?}, up again {up} frames");
    assert_eq!((x.health, x.f.e4e1), (0, 2));
    assert!(first.is_some_and(|k| k < 200) && up == 0 && x.view().down);
}

/// Her hold's spheres (state 5, +0x39 1) meet the foreign body while the stand-in plays the coming blow's proxy: the
/// game's hold test (0x2C1A68, her +0x3E) takes it, with no contact of the blow on her, and the hold plays to its end
/// on the partner.
#[test]
fn her_hold_catches_a_foreign_blow_that_meets_it() {
    let Some(mut x) = kasumi() else { return };
    idle(&mut x, 10, [false; 3], [false; 4]);
    let attack = blow(Level::High, false).attack;
    let mut f = foe(&x);
    f.hurt = (0..5).map(|k| f.position + Vec3::Y * (0.3 + 0.3 * k as f32)).map(|c| kumite_sim::crossover::Sweep { from: c, to: c, radius: 0.25 }).collect();
    let (mut caught, mut frames) = (None, 0);
    for k in 0..40 {
        // the blow's first live frame 12 frames on (a T4 blow's View::windup), then live 4 frames
        (f.windup, f.attack) = match k {
            0..12 => (Some((attack.clone(), 12 - k)), None),
            12..16 => (None, Some(attack.clone())),
            _ => (None, None),
        };
        // 7 + FREE together, 6 frames before the blow is live: her high hold
        let hold = (6..8).contains(&k);
        x.step([hold, false, false], [hold, false, hold, false], &f, Vec3::NEG_X);
        if x.held {
            caught = Some(k);
            break;
        }
    }
    eprintln!("caught at {caught:?}: her state {:x} action {:x}", x.f.sides[0].state, x.f.sides[0].action);
    assert!(caught.is_some() && x.paired, "her hold takes the blow");
    while x.paired && frames < 400 {
        x.step([false; 3], [false; 4], &f, Vec3::NEG_X);
        frames += 1;
        if x.pair_recovered() {
            break;
        }
    }
    eprintln!("hold over after {frames} frames: partner health {}", x.partner_health);
    assert!(frames > 40 && x.partner_health < 10000 && x.health == 10000);
}

/// Her voices start her mouth's keys (crate::face): a kiai (0x2F05, with her voice sound 0x10xx) eases the mouth's
/// slot 2 to whole over 8 frames, and the win pose's line (stream 0x8047) plays its voice 0x1A's mouth keys.
#[test]
fn her_voices_move_her_mouth() {
    let Some(mut x) = kasumi() else { return };
    let mouth = |x: &Cross| x.f.faces[0][1].weights[1..].iter().sum::<f32>();
    let (mut kiai, mut peak) = (None, 0.0f32);
    for k in 0..600 {
        let f = foe(&x);
        x.step([false, k % 20 < 2, false], [false; 4], &f, Vec3::NEG_X);
        if kiai.is_none() && x.f.faces[0][1].keys.is_some_and(|v| v.0 == 0x2F05) {
            kiai = Some(k);
        }
        if kiai.is_some_and(|at| k < at + 12) {
            peak = peak.max(x.f.faces[0][1].weights[2]);
        }
    }
    assert!(kiai.is_some(), "a kiai's face in 600 frames of P");
    assert_eq!(peak, 1.0, "the kiai opens her mouth whole");
    x.victory(0);
    let mut line = 0.0f32;
    for _ in 0..150 {
        let f = foe(&x);
        x.step([false; 3], [false; 4], &f, Vec3::NEG_X);
        line = line.max(mouth(&x));
    }
    assert!(line > 0.3, "the win line moves her mouth: {line}");
}

#[test]
fn ayane_skirt_hangs_and_moves_on_foreign_floors() {
    use kumite_game::dead_or_alive::doa2::cloth::{Body, Cloths};
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let json = std::fs::read(root.join("models/char/aya00.cloth.json")).unwrap();
    let mut cloths = Cloths::from_json(&serde_json::from_slice(&json).unwrap());
    let mut x = Cross::load_for_br3(&root, "ayane", 13, 0, 0., false).unwrap();
    for floor in [-0.0028247, 4.] {
        let at = Vec3::new(1.2, floor, 0.);
        let other = View { position: at - Vec3::X * 2.4, forward: Vec3::X, health: 10000, ..Default::default() };
        x.reset(at, other.position);
        let mut offsets = Vec::new();
        for tick in 0..60 {
            x.pose_step(&other);
            let side = &x.f.sides[0];
            let bones = &side.sk.bones;
            let inv = std::array::from_fn::<_, 15, _>(|i| bones[i].rigid_inverse());
            let body = Body { bones, inv: &inv, held: cloths.held(bones) };
            cloths.frame(tick == 0, &body, x.ground(), side);
            if tick >= 30 {
                let row = &cloths.cloths[0].rows[0];
                let drop = row.pts[0].pos[1] - row.pts.last().unwrap().pos[1];
                assert!(drop > 0.1, "floor {floor} tick {tick}: hem only {drop} m below waist");
                offsets.push(drop);
            }
        }
        assert!(offsets.iter().any(|offset| (offset - offsets[0]).abs() > 0.0001));
    }
}

#[test]
fn ayane_signals_the_first_active_frame_without_an_early_hitbox() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let mut x = Cross::load_for_br3(std::path::Path::new(&root), "ayane", 13, 0, 0.25, false).unwrap();
    for button in [1, 2] {
        x.reset(Vec3::new(0.8, 0.25, 0.), Vec3::new(-0.8, 0.25, 0.));
        idle(&mut x, 10, [false; 3], [false; 4]);
        let mut first = None;
        let mut landed = false;
        for frame in 0..60 {
            let mut pad = [false; 3];
            pad[button] = frame < 3;
            x.step(pad, [false; 4], &foe(&x), Vec3::NEG_X);
            let v = x.view();
            if let Some((a, remaining)) = v.windup {
                assert!(v.attack.is_none() && a.volumes.is_empty() && remaining > 0);
                let expected = (a.name, frame + remaining);
                assert_eq!(first.get_or_insert_with(|| expected.clone()), &expected);
            }
            if let Some(a) = v.attack {
                assert!(!a.volumes.is_empty());
                assert_eq!(first, Some((a.name, frame)));
                landed = true;
                break;
            }
        }
        assert!(landed);
    }
}
