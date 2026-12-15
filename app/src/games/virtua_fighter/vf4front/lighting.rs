//! Authored stage lights and beam meshes, advanced on the game's 60 Hz clock.
use super::*;
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::lighting::{Environment, LocalLight, SearchLights};

pub(super) struct Lighting {
    data: Environment,
    search: Option<SearchLights>,
    code: String,
    ticks: u64,
    surfaces: Vec<(usize, kumite_assets::vf4::Part)>,
    base: Option<kumite_render::StageLight>,
    specular: Vec<(Vec3, Vec3)>,
    fence_group: Option<u64>,
    beams: Vec<Beam>,
    thunder: Option<super::thunder::Thunder>,
    destruction: Option<super::destruction::Destruction>,
}

struct Beam {
    part: kumite_assets::vf4::Part,
    mesh: StaticMesh,
    side: usize,
    scenery: bool,
    stretch: bool,
}

impl Lighting {
    pub(super) fn load(r: &Renderer, root: &Path, code: &str, parts: &[&kumite_assets::vf4::Part], base: Option<kumite_render::StageLight>, fence_group: Option<u64>) -> Result<Option<Self>> {
        if !matches!(code, "NYC" | "SUI" | "ARE" | "ROM" | "YAM") && !parts.iter().any(|p| p.specular.iter().any(|v| *v > 0.0)) {
            return Ok(None);
        }
        let Some(data) = Environment::load(root)? else { return Ok(None) };
        // COLOR_0 uses the three-infinite-light normal path. Only material-lit
        // scenery consumes the positional light list (El3D_apply_material_light).
        let surfaces = parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.has_normals && !p.has_colors && p.display_flags & 0x200_0000 == 0 && super::reflections::glass_plane(p).is_none())
            .map(|(i, p)| (i, (*p).clone()))
            .collect();
        let specular = super::scenery_specular(root, code)?;
        let mut beams = Vec::new();
        if code == "NYC" {
            let model = Model::from_glb(&kumite_fs::read(&root.join(&data.beams.beam_file))?)?;
            for scenery in [false, true] {
                let groups = if scenery { data.beams.scenery_beam_groups } else { data.beams.fighter_beam_groups };
                for side in 0..2 {
                    for part in model.parts.iter().filter(|p| p.display.is_some_and(|g| groups.contains(&g))) {
                        let vertices = beam_vertices(part, Mat4::IDENTITY);
                        let mesh = r.dynamic_mesh(&vertices, &part.indices, texture(r, part)).blended(if part.blend == Blend::Add { 15 } else { 14 });
                        beams.push(Beam { part: part.clone(), mesh, side, scenery, stretch: !scenery && part.display == Some(groups[0]) });
                    }
                }
            }
        }
        if code == "ARE" {
            let model = Model::from_glb(&kumite_fs::read(&root.join("stages/effects/evoef_are.glb"))?)?;
            for side in 0..3 {
                for part in model.parts.iter().filter(|p| matches!(p.display, Some(128 | 129))) {
                    let mesh = r.dynamic_mesh(&beam_vertices(part, Mat4::IDENTITY), &part.indices, texture(r, part)).blended(if part.blend == Blend::Add { 15 } else { 14 });
                    beams.push(Beam { part: part.clone(), mesh, side, scenery: true, stretch: false });
                }
            }
        }
        let thunder = super::thunder::Thunder::load(r, root, code)?;
        let floor = vf4::manifest(root)?["stages"].as_array().into_iter().flatten().find(|s| s["code"] == code).and_then(|s| s["floor_y"].as_f64()).unwrap_or(0.0) as f32;
        let destruction = super::destruction::Destruction::load(root, code, floor)?;
        Ok(Some(Self { thunder, destruction, data, search: SearchLights::load(root, code)?, code: code.to_string(), ticks: 0, surfaces, base, specular, fence_group, beams }))
    }

    pub(super) fn step(&mut self, fight: &Fight, camera: &Camera) {
        self.ticks += 1;
        if let Some(d) = &mut self.destruction {
            d.step(fight, camera);
        }
        if let Some(t) = &mut self.thunder {
            t.state.step(&self.data);
        }
    }

    pub(super) fn update(&mut self, r: &Renderer, stage: &mut [StaticMesh], centres: [Vec3; 2], eye: Vec3) {
        if let Some(d) = &mut self.destruction {
            d.update(r, eye);
        }
        let mut lights = Vec::new();
        if let Some((_, age)) = self.destruction.as_ref().and_then(|d| d.statues.as_ref()).and_then(|s| s.active) {
            lights.extend(self.data.programs[5].sample(age as u64));
        }
        if self.code == "NYC" {
            if let Some(search) = &self.search {
                for (side, centre) in centres.iter().enumerate() {
                    lights.push(LocalLight {
                        position: Vec3::from(search.positions[side]),
                        direction: (*centre - Vec3::from(search.positions[side])).normalize_or_zero(),
                        color: Vec3::from(search.color),
                        spot: true,
                    });
                }
            }
            // nyc_light_ctrl's two red beacons on opposite corners.
            let program = &self.data.programs[2];
            let mut beacon = program.sample(self.ticks)[0];
            let switch = program.time(self.ticks) - program.start > self.data.beams.beacon_switch;
            let a = if switch { 1.0 } else { -1.0 };
            beacon.position = Vec3::from(self.data.beams.beacon_position);
            beacon.position.z *= a;
            lights.push(beacon);
            beacon.position.x = -beacon.position.x;
            beacon.position.z = -beacon.position.z;
            lights.push(beacon);
        } else if self.code == "SUI" {
            lights = self.data.programs[0].sample(self.ticks);
        }
        if let Some(t) = &self.thunder {
            lights.push(t.state.light);
        }
        for (index, part) in &self.surfaces {
            let vertices: Vec<_> = part
                .vertices
                .iter()
                .zip(&part.colors)
                .map(|(v, c)| {
                    let n = Vec3::from(v.normal).normalize_or_zero();
                    let added: Vec3 = lights.iter().map(|l| l.diffuse(Vec3::from(v.pos), n)).sum();
                    let base = self
                        .base
                        .map_or(Vec3::ONE, |l| l.ambient * part.ambient + l.key * n.dot(l.toward).max(0.0) + l.more.map_or(Vec3::ZERO, |ls| ls.into_iter().map(|(c, d)| c * n.dot(d).max(0.0)).sum()));
                    let position = Vec3::from(v.pos);
                    let shine: Vec3 = self.specular.iter().map(|(color, toward)| *color * vf4::lighting::specular(position, n, eye, *toward)).sum();
                    let rgb = ((base + added * 2.0) * Vec3::from_slice(c) + shine * Vec3::from(part.specular)).clamp(Vec3::ZERO, Vec3::splat(255.0 / 128.0));
                    StaticVertex {
                        pos: v.pos,
                        uv: v.uv,
                        color: [rgb.x, rgb.y, rgb.z, c[3]],
                        cell: [0.0; 4],
                        normal: [0.0, 0.0, 0.0, (16 | if part.display.map(u64::from).is_some_and(|g| Some(g) == self.fence_group) { 32 } else { 0 }) as f32],
                    }
                })
                .collect();
            r.update_mesh(&mut stage[*index], &vertices);
        }
        let scenery = self.data.programs[if self.code == "ARE" { 6 } else { 3 }].sample(self.ticks);
        for beam in &mut self.beams {
            let (source, direction) = if self.code == "ARE" {
                (scenery[beam.side].position, scenery[beam.side].direction)
            } else if beam.scenery {
                (Vec3::from(self.data.beams.scenery_beam_positions[beam.side]), scenery[beam.side].direction)
            } else if let Some(search) = &self.search {
                let source = Vec3::from(search.positions[beam.side]);
                (source + Vec3::Y * self.data.beams.beam_offset, centres[beam.side] - source)
            } else {
                continue;
            };
            let yaw = vf4::lighting::angle(direction.x, direction.z) as f32 * std::f32::consts::TAU / 65536.0;
            let pitch = vf4::lighting::angle(direction.y, direction.x.hypot(direction.z)) as f32 * std::f32::consts::TAU / 65536.0;
            let mut transform = Mat4::from_translation(source)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_z(std::f32::consts::PI)
                * Mat4::from_translation(Vec3::Y * self.data.beams.beam_offset)
                * Mat4::from_rotation_x(pitch);
            if self.code == "ARE" {
                transform = Mat4::from_translation(source) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-pitch);
            }
            if beam.stretch {
                transform *= Mat4::from_scale(Vec3::new(1.0, 1.0, (direction.length() / self.data.beams.beam_length).min(1.0)));
            }
            r.update_mesh(&mut beam.mesh, &beam_vertices(&beam.part, transform));
        }
    }

    pub(super) fn meshes(&self) -> impl Iterator<Item = &StaticMesh> {
        self.beams.iter().map(|b| &b.mesh).chain(self.thunder.iter().flat_map(|t| t.meshes())).chain(self.destruction.iter().flat_map(|d| d.meshes()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn status(&self) -> serde_json::Value {
        self.destruction.as_ref().map_or(serde_json::Value::Null, |d| d.status())
    }
}

fn beam_vertices(part: &kumite_assets::vf4::Part, transform: Mat4) -> Vec<StaticVertex> {
    part.vertices.iter().zip(&part.colors).map(|(v, c)| StaticVertex { pos: transform.transform_point3(Vec3::from(v.pos)).to_array(), uv: v.uv, color: *c, cell: [0.0; 4], normal: [0.0; 4] }).collect()
}
