//! Replay numeric Practice measurements from a local US export.
//! OK_SC2=... cargo run --release -p kumite_game --example sc2_compare -- [measurements.json]
use anyhow::{ensure, Context, Result};
use kumite_game::soulcalibur2::Fight;
use kumite_sim::input::Pad;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    fighters: [usize; 2],
    arena: usize,
    frames: usize,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    fighters: Option<[usize; 2]>,
    name: String,
    distance: f32,
    // Duration, physical keypad direction and bitmask for each player.
    pads: Vec<[usize; 5]>,
    contacts: Vec<[Option<usize>; 2]>,
    damage: i32,
    peak: Option<[f32; 2]>,
    travel: Option<[f32; 2]>,
    ticks: Option<Vec<usize>>,
    #[serde(default)]
    joints: Vec<Joint>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Joint {
    frame: usize,
    seat: usize,
    index: usize,
    xyz: [f32; 3],
    tolerance: f32,
}
fn pad(d: usize, b: usize) -> Result<Pad> {
    ensure!((1..=9).contains(&d) && b < 16, "invalid pad");
    Ok(Pad { up: d >= 7, down: d <= 3, left: d % 3 == 1, right: d.is_multiple_of(3), buttons: b as u8, ..Default::default() })
}
fn within(measured: Option<f32>, reference: Option<[f32; 2]>) -> bool {
    reference.is_none_or(|[target, tolerance]| measured.is_some_and(|v| (v - target).abs() <= tolerance))
}
fn compare(mut f: Fight, frames: usize, c: Case) -> Result<bool> {
    f.training = true;
    f.practice_distance(c.distance)?;
    let mut inputs = vec![];
    for [duration, d, b, other, buttons] in c.pads {
        ensure!(duration > 0 && duration <= frames - inputs.len(), "invalid duration");
        inputs.extend(std::iter::repeat_n([pad(d, b)?, pad(other, buttons)?], duration));
    }
    ensure!(c.joints.iter().all(|j| (1..=frames).contains(&j.frame) && j.seat < 2 && j.tolerance >= 0.), "bad joint measurement");
    inputs.resize(frames, Default::default());
    let start = f.actors[1].position;
    let mut contacts = vec![];
    let mut ticks = vec![];
    let mut peak = 0_f32;
    let mut travel = None;
    let mut ok = true;
    let mut damage = 0;
    for (i, input) in inputs.into_iter().enumerate() {
        f.step(input);
        let p = &f.actors[1];
        if let Some(hit) = &f.impacts[1]
            && hit.age == 0
        {
            contacts.push([f.actors[0].motion_rows()[0], p.motion_rows()[1]]);
            ticks.push(i + 1);
            if !hit.guarded && !hit.deflected {
                damage += hit.damage;
            }
        }
        peak = peak.max(p.pose().pose.root.y);
        if matches!(p.motion_rows()[1], Some(270 | 870)) {
            travel.get_or_insert(start.distance(p.position));
        }
        for j in c.joints.iter().filter(|j| j.frame == i + 1) {
            let pos = f.actors[j.seat].joint_position(j.index)?;
            let error = pos.distance(j.xyz.into());
            ok &= error <= j.tolerance;
            println!("{} frame {} P{} joint {} position {pos:.4} error {error:.4} m", c.name, j.frame, j.seat + 1, j.index);
        }
    }
    ok &= contacts == c.contacts && damage == c.damage && c.ticks.as_ref().is_none_or(|t| *t == ticks) && within(Some(peak), c.peak) && within(travel, c.travel);
    println!("{} {} contacts {contacts:?} ticks {ticks:?} damage {damage} peak {peak:.3} m landing {travel:.3?}", if ok { "PASS" } else { "FAIL" }, c.name);
    Ok(ok)
}
fn main() -> Result<()> {
    let file = std::env::args_os().nth(1).map(std::fs::read).transpose()?;
    let root = PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2 to the private US export")?);
    let defaults = [include_bytes!("sc2_us.json").as_slice(), include_bytes!("sc2_starters.json").as_slice()];
    let mut failed = 0;
    let mut total = 0;
    for bytes in file.as_deref().map_or_else(|| defaults.to_vec(), |b| vec![b]) {
        let suite: Suite = serde_json::from_slice(bytes)?;
        ensure!((1..=36000).contains(&suite.frames) && !suite.cases.is_empty(), "invalid comparison suite");
        let mut previous = None;
        for c in suite.cases {
            let pair = c.fighters.unwrap_or(suite.fighters);
            if !matches!(&previous,Some((old,_)) if *old == pair) {
                previous = Some((pair, Fight::on_stage(&root, pair, suite.arena)?));
            }
            let (_, fight) = previous.as_ref().context("missing comparison pair")?;
            total += 1;
            failed += usize::from(!compare(fight.clone(), suite.frames, c)?);
        }
    }
    println!("{} of {total} measurements matched", total - failed);
    ensure!(failed == 0, "{failed} comparisons failed");
    Ok(())
}
