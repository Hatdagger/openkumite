//! Native Tobal 2 motion playback. Use the player's converted data on all
//! platforms. Channel sampling is independent of the renderer and wall clock.
pub mod action;
pub mod links;
pub mod motion;
pub mod placement;

#[cfg(test)]
fn exported_banks(root: &std::path::Path) -> anyhow::Result<Vec<u64>> {
    use anyhow::Context;
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json"))?)?;
    let mut ids = manifest["items"]
        .as_array()
        .context("missing archive items")?
        .iter()
        .filter(|item| matches!(item["group"].as_u64(), Some(2 | 6 | 7)))
        .filter_map(|item| item["id"].as_u64())
        .collect::<Vec<_>>();
    ids.sort_unstable();
    Ok(ids)
}
mod commands;
pub mod fight;
pub mod quest;
pub mod rig;
