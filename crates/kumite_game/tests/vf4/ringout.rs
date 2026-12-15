//! Real pack boundary regression: use the disc's polygon states, not a square fence.
#![allow(clippy::unwrap_used)]
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::fight::{Buttons, Fight, Phase};

#[test]
fn open_edges_and_fence_gaps_end_the_round() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    for (stage, x, z, expected_out) in [("NOH", 8.3, 0.0, true), ("NYC", 6.3, 5.2, true), ("CAS", 6.3, 5.2, true), ("NYC", 5.8, 1.0, false), ("ARE", 4.8, 0.0, false)] {
        let s = vf4::setup(std::path::Path::new(&root), ["AKI", "LAU"], stage).unwrap();
        let mut f = Fight::new(&s);
        f.place(&s, 1.5);
        f.f[0].pos.x = x - 1.5;
        f.f[1].pos.x = x;
        for fighter in &mut f.f {
            fighter.pos.z = z;
        }
        for _ in 0..10 {
            f.step(&s, [Buttons::default(); 2]);
        }
        assert_eq!(f.f[1].out, expected_out, "{stage}: {}", f.log.join("; "));
        if expected_out {
            assert_eq!(f.phase, Phase::Ko);
            assert_eq!(f.winner, Some(0));
            assert_eq!(f.judge(), 4);
            assert_eq!(f.f[0].wins, 1);
            assert!(f.f[1].hp > 0);
            for _ in 0..600 {
                if f.round == 2 {
                    break;
                }
                f.step(&s, [Buttons::default(); 2]);
            }
            assert_eq!(f.round, 2);
            assert!(!f.f[1].out);
        } else {
            assert_eq!(f.phase, Phase::Fight);
        }
    }
}

#[test]
fn knockdown_breaks_a_fence_then_the_gap_allows_ringout() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let s = vf4::setup(std::path::Path::new(&root), ["JDK", "SAR"], "ROM").unwrap();
    assert!(s.stage.breakable);
    let mut f = Fight::new(&s);
    f.place(&s, 1.0);
    f.f[0].pos.x = 4.3;
    f.f[1].pos.x = 5.3;
    for fighter in &mut f.f {
        fighter.pos.z = 1.0;
    }
    // The retail command 6P+K,P: its follow-up knocks Sarah into the rail.
    for t in 0..130 {
        let p1 = match t {
            0..3 => Buttons { right: true, p: true, k: true, ..Default::default() },
            6..9 => Buttons { p: true, ..Default::default() },
            _ => Buttons::default(),
        };
        f.step(&s, [p1, Buttons::default()]);
    }
    assert!(f.log.iter().any(|s| s.contains("breaks the fence")), "{}", f.log.join("; "));
    assert!(f.fence_broken(glam::Vec3::new(6.0, 0.0, 1.0)));
    assert!(!f.fence_broken(glam::Vec3::new(6.0, 0.0, -1.0)));
    assert_eq!(f.phase, Phase::Fight, "the first break bounces back inside: {}", f.log.join("; "));
    // Once recovered, walk through that same opening using normal input.
    for _ in 0..240 {
        if f.f[1].out {
            break;
        }
        f.step(&s, [Buttons::default(), Buttons { right: true, ..Default::default() }]);
    }
    assert!(f.f[1].out, "{}", f.log.join("; "));
    assert_eq!(f.winner, Some(0));
    for _ in 0..600 {
        if f.round == 2 {
            break;
        }
        f.step(&s, [Buttons::default(); 2]);
    }
    assert_eq!(f.round, 2);
    assert!(!f.fence_broken(glam::Vec3::new(6.0, 0.0, 1.0)));
}

/// VF4's own CPU on both seats on the Arena (ARE): the disc's collision has four enabled walls (state 0, 6 m tall, at
/// 5.0 m, as Aquarium's glass) over the low railing, so its knockdowns end against them and nobody leaves the ring.
#[test]
fn cpu_fights_on_the_arena_stay_inside_its_walls() {
    let Some(root) = std::env::var_os("OK_VF4_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let s = vf4::setup(root, ["JAK", "WOL"], "ARE").unwrap();
    let ai: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("gameplay/cpu_ai.json")).unwrap()).unwrap();
    let mut cpus = [0, 1].map(|i| vf4::cpu::Cpu::new(&ai, s.fighters[i].char_id, 1 + i as u32).unwrap());
    let mut f = Fight::new(&s);
    let (mut far, mut rounds) = (0f32, 0);
    for _ in 0..20000 {
        let pads = [0, 1].map(|i| {
            let p = cpus[i].pad(&vf4::cpu::Cpu::seen(&s, &f, i));
            let (fw, bk, right) = (p & vf4::cpu::FWD != 0, p & 0x20 != 0, f.toward_right(i));
            Buttons { left: if right { bk } else { fw }, right: if right { fw } else { bk }, up: p & 0x80 != 0, down: p & 0x40 != 0, g: p & vf4::cpu::G != 0, p: p & 2 != 0, k: p & 4 != 0 }
        });
        let round = f.round;
        f.step(&s, pads);
        rounds += usize::from(f.round != round);
        assert!(f.f.iter().all(|x| !x.out), "a ring-out on ARE: {}", f.log.join("; "));
        far = f.f.iter().fold(far, |m, x| m.max(x.pos.x.abs()).max(x.pos.z.abs()));
    }
    eprintln!("ARE: {rounds} rounds, farthest root {far} m");
    // they did reach the walls (the roots stop a body's radius inside 5.0 m)
    assert!(rounds >= 3 && far > 4.4 && far < 5.0, "{rounds} {far}");
}
