use kumite_game::virtua_fighter::vf4::water::{Parameters, Water};

fn parameters() -> Parameters {
    Parameters { contacts: Vec::new(), size: 46, origin: -4.0, step: 8.0 / 45.0, height: 4.3, damping: 0.985, courant: 0.25, impulse_radius: 0.1, impulse_depth: -0.1 }
}

#[test]
fn water_stays_bounded_and_disturbances_decay() {
    let mut w = Water::new(parameters()).unwrap();
    let mut peak = 0.0f32;
    for _ in 0..1800 {
        w.step();
        for (i, h) in w.heights.iter().enumerate() {
            assert!(h.is_finite() && h.abs() < 0.2);
            if i % 46 == 0 || i % 46 == 45 || !(46..45 * 46).contains(&i) {
                assert_eq!(*h, 0.0);
            }
            peak = peak.max(h.abs());
        }
    }
    assert!(peak > 0.05);
    assert!(w.heights.iter().all(|h| h.abs() < 0.001));
    w.disturb(0.0, 0.0);
    w.step();
    assert!(w.heights.iter().any(|h| h.abs() > 0.05));
}

#[test]
fn water_rejects_invalid_assets_and_ignores_outside_impulses() {
    let mut p = parameters();
    p.size = usize::MAX;
    assert!(Water::new(p).is_err());
    let mut p = parameters();
    p.courant = f32::NAN;
    assert!(Water::new(p).is_err());
    let mut w = Water::new(parameters()).unwrap();
    let mut reference = Water::new(parameters()).unwrap();
    w.disturb(f32::NAN, 0.0);
    w.disturb(100.0, 100.0);
    w.disturb(-100.0, -100.0);
    w.step();
    reference.step();
    assert_eq!(w.heights, reference.heights);
}
