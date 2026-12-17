//! A scripted appearance uses VF4's normal skinning, cloth and shadows
//! without allocating a VF4 fight, opponent or motion bank per performer.
use super::{body, Body, Model, Renderer, SkinnedModel};
use anyhow::{Context, Result};
use kumite_game::{
    crossover::embu::{Cast, CAST},
    tekken::embu::EmbuScene,
};
use std::path::Path;

pub(crate) struct Show {
    cast: Cast,
    models: Vec<Model>,
    bodies: Vec<Body>,
    pub looping: bool,
}

impl Show {
    pub fn load(scene: &EmbuScene, root: &Path, looping: bool) -> Result<Self> {
        let cast = Cast::load(scene, root).with_context(|| format!("loading Virtua Fighter 4 Evolution from {}", root.display()))?;
        let models = cast.costumes().zip(CAST).map(|(p, code)| super::costume_model(&p.model).with_context(|| format!("loading VF4 performer {code}"))).collect::<Result<_>>()?;
        Ok(Self { cast, models, bodies: Vec::new(), looping })
    }
    pub fn upload(&mut self, r: &Renderer) {
        self.bodies = self.cast.costumes().zip(&self.models).map(|(p, m)| body(r, m, &p.joints, true)).collect();
    }
    pub fn step(&mut self, scene: &EmbuScene) {
        self.cast.step(scene);
        for shot in self.cast.shown() {
            let Some(data) = self.cast.costumes().nth(shot.actor) else { continue };
            self.bodies[shot.actor].advance_cloth(&shot.pose, &data.joints, &data.spheres, 0., scene.frame() as u64);
        }
    }
    pub fn draw<'a>(&'a self, r: &Renderer) -> Vec<&'a SkinnedModel> {
        let mut drawn = Vec::new();
        for shot in self.cast.shown() {
            let b = &self.bodies[shot.actor];
            b.upload(r, &shot.pose);
            let hands = [format!("hand_l_{}", shot.hands[0]), format!("hand_r_{}", shot.hands[1])];
            drawn.extend(b.pieces.iter().filter(|p| p.group.as_ref().is_none_or(|g| hands.contains(g))).map(|p| &p.model));
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the converted VF4 assets in OK_VF4"]
    fn all_costumes_fit_the_shader_and_keep_their_weighted_joints() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_VF4").context("OK_VF4")?);
        let manifest = kumite_game::virtua_fighter::vf4::manifest(&root)?;
        let mut count = 0;
        for fighter in manifest["fighters"].as_array().context("missing fighters")? {
            for outfit in fighter["costumes"].as_array().context("missing costumes")? {
                let path = root.join(outfit["file"].as_str().context("missing model")?);
                let raw = super::super::read_model(&path)?;
                let compact = super::super::costume_model(&path)?;
                assert!(compact.joints.len() < kumite_render::MAX_BONES);
                assert_eq!(compact.joints.first(), raw.joints.first());
                for (a, b) in raw.parts.iter().zip(&compact.parts) {
                    for (v, w) in a.vertices.iter().zip(&b.vertices) {
                        for ((&from, to), weight) in v.joints.iter().zip(w.joints).zip(w.weights) {
                            if weight > 0. {
                                assert_eq!(raw.joints[from as usize], compact.joints[to as usize]);
                                assert_eq!(raw.inverse_bind[from as usize], compact.inverse_bind[to as usize]);
                            }
                        }
                    }
                }
                count += 1;
            }
        }
        assert!(count >= CAST.len());
        Ok(())
    }
}
