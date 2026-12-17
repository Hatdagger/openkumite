//! A Tag Theater arena for the VF4 cast. Only the arena is read from
//! Tag. The choreography, shot timeline and sound stay on the T3 pack.
use crate::{effect_atlas, scene_lights, stage_lights, tekken, Renderer, Scene, SceneSource};
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};

pub(crate) struct TagStage {
    root: PathBuf,
    arena: usize,
    people: Option<serde_json::Value>,
    pub effects: Option<Box<TagEffects>>,
}

// The scene owns the Tag atlas, shared by the arena and its dust.
// Keep the Tekken 3 move effects on their own sheet and UV grid.
pub(crate) struct TagEffects {
    pub arena: tekken::vfx::Vfx,
    pub moves: std::sync::Arc<kumite_render::Texture>,
}

impl TagStage {
    pub(crate) fn load(base: &Path, pack: Option<PathBuf>, choice: &str) -> Result<Option<Self>> {
        let index = match choice {
            "t3" => {
                ensure!(pack.is_none(), "use --ttt-pack with --embu-stage ttt or ttt2");
                return Ok(None);
            }
            "ttt" => 0,
            "ttt2" => 1,
            _ => anyhow::bail!("--embu-stage expects t3, ttt or ttt2"),
        };
        let pack = pack.unwrap_or_else(|| base.join("packs/ttt"));
        let root = if pack.join("assets").is_dir() { pack.join("assets") } else { pack };
        let meta = root.join("gamedata/endings.json");
        let bytes = kumite_fs::read(&meta).with_context(|| format!("missing Tekken Tag Theater data at {}. Install the Tag pack or pass --ttt-pack DIR", meta.display()))?;
        let table: serde_json::Value = serde_json::from_slice(&bytes).context("reading Tag Theater data")?;
        let embu = &table["embu"];
        let arena = embu["arenas"][index].as_u64().and_then(|n| usize::try_from(n).ok()).context("missing Tag EMBU arena")?;
        let file = root.join(format!("stages/stage_{arena:02}.glb"));
        ensure!(kumite_fs::exists(&file), "missing Tag EMBU stage model {}", file.display());
        let people = embu["people"].get(index).filter(|v| !v.is_null()).cloned();
        Ok(Some(Self { root, arena, people, effects: None }))
    }

    pub(crate) fn scene(&mut self, r: &Renderer, t3: &Path) -> Result<Scene> {
        let gd = self.root.join("gamedata");
        let source = SceneSource { assets: &kumite_assets::Assets { root: self.root.clone() }, tag: true, arcade_stages: false, stage_lights: &stage_lights(&gd), scene_lights: &scene_lights(&gd) };
        let mut scene = source.stage_scene(r, self.arena);
        ensure!(!scene.sky.is_empty() || !scene.statics.is_empty(), "unable to render Tag EMBU arena {}", self.arena);
        let moves = effect_atlas(r, &t3.join("pictures/effects/atlas.png"), false);
        let mut arena = tekken::vfx::Vfx::new(source.assets);
        arena.set_stage(self.arena);
        self.effects = None;
        if scene.effects.is_some() && arena.data.as_ref().is_some_and(|data| data.bursts.contains_key("dust")) {
            self.effects = moves.map(|moves| Box::new(TagEffects { arena, moves }));
        } else {
            // Also support exports made before Tag included effects.
            scene.effects = moves;
        }
        // VF4 materials scale the incident ambient light by their own
        // ambient share (typically half). Restore the Tag fill and soften
        // the contrast for the shots facing away from the key light.
        if let Some(light) = scene.light.as_mut() {
            light.ambient = light.ambient * 2.0 + glam::Vec3::splat(45.0 / 128.0);
            light.key *= 0.83;
        }
        // Theater has its own crowd and leaves arena 4's fight-only
        // lightning channels unarmed.
        scene.people = self.people.as_ref().map_or_else(Vec::new, |p| source.people(r, self.arena, Some(p)));
        if let Some(weather) = scene.weather.as_mut() {
            weather.without_lightning();
        }
        log::info!("Tekken Tag EMBU arena {} with {} background performers", self.arena, scene.people.len());
        Ok(scene)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_default_show_needs_no_tag_pack() {
        let base = Path::new("");
        assert!(TagStage::load(base, None, "t3").unwrap().is_none());
        assert!(TagStage::load(base, Some(base.into()), "t3").is_err());
        assert!(TagStage::load(base, None, "ttt3").is_err());
    }

    #[test]
    #[ignore = "requires converted OK_T3 and OK_TTT_ASSETS and a GPU"]
    fn scripted_camera_selects_floor_cells_and_impacts_use_tag_dust() -> Result<()> {
        use std::sync::Arc;
        use tekken::embu::{EmbuData, EmbuEvent, EmbuScene};
        let t3 = kumite_assets::Assets::new(PathBuf::from(std::env::var_os("OK_T3").context("OK_T3")?))?;
        let pack = PathBuf::from(std::env::var_os("OK_TTT_ASSETS").context("OK_TTT_ASSETS")?);
        let data = Arc::new(EmbuData::load(&t3)?);
        let r = Renderer::headless(640, 360)?;
        for choice in ["ttt", "ttt2"] {
            let mut stage = TagStage::load(&t3.root, Some(pack.clone()), choice)?.unwrap();
            let scene = stage.scene(&r, &t3.root)?;
            let effects = stage.effects.as_mut().context("missing Tag particles")?;
            assert!(!Arc::ptr_eq(&effects.moves, scene.effects.as_ref().unwrap()));
            let levels = scene.floor_levels.context("missing stage detail levels")?;
            let mut script = EmbuScene::new(&t3, data.clone(), 0)?;
            let mut hits = Vec::new();
            let mut tick = 0;
            while !script.done {
                script.step();
                tick += 1;
                let (eye, target) = script.camera();
                let cam = crate::theater_camera(eye, target, 0.7, &scene);
                let window = cam.floor_levels.context("all floor levels active together")?;
                assert_eq!(window.centre, [0.0; 2]);
                assert_eq!(window.limits, levels.limits);
                assert_eq!(Some(window.window), levels.window);
                for event in &script.events {
                    if let EmbuEvent::GroundImpact(pos) = event {
                        let dust = &mut effects.arena;
                        dust.clear();
                        dust.ground_at(*pos);
                        assert_eq!(dust.bursts[0].origin.y, 0.0);
                        assert_eq!(dust.bursts[0].paths.len(), dust.dust.unwrap().count);
                        // Tag staggers the 45 possible paths. Their first
                        // visible samples range from ticks 1 through 11.
                        for _ in 0..11 {
                            dust.tick();
                        }
                        let sprites = dust.sprites();
                        assert_eq!(sprites.len(), dust.dust.unwrap().count);
                        assert!(sprites.iter().all(|s| s.size > 0.0 && s.color[3] > 0.0 && s.sheet == 0));
                        hits.push(tick);
                    }
                }
            }
            // Motion 16 plays in two shots, samples 0..119 and 120..255.
            // Only the latter reaches its ground impact at sample 222.
            assert_eq!(hits, [838, 1437, 1920, 3097, 3323]);
        }
        Ok(())
    }

    #[test]
    fn theater_uses_the_arena_and_cast_for_each_selection() -> Result<()> {
        let base = std::env::temp_dir().join(format!("openkumite-tag-embu-{}", std::process::id()));
        let pack = base.join("packs/ttt");
        let root = pack.join("assets");
        std::fs::create_dir_all(root.join("gamedata"))?;
        std::fs::create_dir_all(root.join("stages"))?;
        std::fs::write(root.join("gamedata/endings.json"), br#"{"embu":{"arenas":[6,11],"people":[null,{"set":30}]}}"#)?;
        std::fs::write(root.join("stages/stage_06.glb"), [])?;
        let first = TagStage::load(&base, None, "ttt")?.unwrap();
        assert_eq!(first.arena, 6);
        assert!(first.people.is_none());
        assert!(TagStage::load(&base, None, "ttt2").is_err());
        std::fs::write(root.join("stages/stage_11.glb"), [])?;
        for path in [pack, root] {
            let second = TagStage::load(&base, Some(path), "ttt2")?.unwrap();
            assert_eq!(second.arena, 11);
            assert_eq!(second.people.unwrap()["set"], 30);
        }
        std::fs::remove_dir_all(base)?;
        Ok(())
    }
}
