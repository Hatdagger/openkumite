//! Inspect a named move against different opponents using the native simulation.
use anyhow::{Context, Result};
use kumite_game::virtua_fighter::vf4::fight::{Buttons, Fight};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = std::path::Path::new(args.get(1).context("assets directory")?);
    let actor = args.get(2).context("actor directory")?;
    let motion = args.get(3).context("motion name")?;
    for opponent in args.iter().skip(4) {
        let s = kumite_game::virtua_fighter::vf4::setup(root, [actor, opponent], "ARE")?;
        for gap in [0.5, 0.7, 0.9, 1.1] {
            let mut f = Fight::new(&s);
            f.place(&s, gap);
            f.start(&s, 0, motion);
            let mut hit = None;
            for _ in 0..80 {
                let hp = f.f[1].hp;
                f.step(&s, [Buttons::default(); 2]);
                if f.f[1].hp < hp {
                    hit = Some((f.f[0].mot.f, hp - f.f[1].hp));
                    break;
                }
            }
            println!("{actor} {motion} versus {opponent} gap {gap}: {hit:?}");
        }
    }
    Ok(())
}
