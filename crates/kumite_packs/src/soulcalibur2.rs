//! Keep the command banks, textures and streams separate for random access from OPFS.
use anyhow::Result;
use ok_converter_common::{
    disc::{Disc, Iso},
    io::Vfs,
};
use ok_soulcalibur2_converter::{fighter_slot, pack::Pack, portrait_slot, FIGHTER_IDS, SERIAL};
use serde_json::{json, Value};

pub fn convert(disc: &Disc, out: &dyn Vfs, log: &dyn Fn(&str)) -> Result<()> {
    let mut iso = Iso::open(disc.data()?)?;
    let pack = Pack::open(&mut iso)?;
    pack.extract(&mut iso, |_, name, bytes| out.write(name, bytes), log)
}

pub fn manifest(pack: &dyn Vfs) -> Option<Value> {
    let sc2: Value = serde_json::from_slice(&pack.read("sc2.json").ok()?).ok()?;
    if sc2["serial"] != SERIAL || sc2["version"] != 1 {
        return None;
    }
    let fighters = sc2["fighters"].as_array()?;
    let valid = fighters.len() == FIGHTER_IDS.len()
        && fighters
            .iter()
            .enumerate()
            .all(|(i, fighter)| fighter["id"] == FIGHTER_IDS[i] && fighter["slot"] == fighter_slot(i) && fighter["name"].as_str().is_some_and(|name| !name.trim().is_empty()));
    valid.then(|| json!({"format":1,"pack":"sc2","disc":SERIAL}))
}

pub fn complete(m: &Value, pack: &dyn Vfs) -> bool {
    let record = |group: usize, slot: usize| pack.exists(&format!("olk/{group}-{slot}.bin"));
    m["disc"] == SERIAL
        && m["format"] == 1
        && [0, 1, 5, 12, 20, 21, 26, 241, 242, 399].iter().all(|&i| record(2, i))
        && record(4, 0)
        && kumite_catalog::SC2_STAGES.iter().all(|&stage| record(3, stage))
        && (0..FIGHTER_IDS.len()).all(|i| {
            let slot = fighter_slot(i);
            record(4, slot) && (matches!(i, 18 | 19) || (record(4, slot + 16) && record(4, slot + 28) && record(1, FIGHTER_IDS[i] as usize))) && portrait_slot(i).is_none_or(|id| record(2, id))
        })
        && (0..76).all(|i| pack.exists(&format!("bgm/{i}.adx")))
}
