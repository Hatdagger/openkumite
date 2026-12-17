//! World-space meshes with per-pixel lighting and a shared depth range map.
//! The map is consumed during the opaque pass. The later skinned pass can
//! reuse the same allocation for its own shadow picture.
use super::{depth_format, RenderStats, Renderer, StaticMesh, StaticVertex};
use wgpu::*;

/// Material interpretation for [StaticMesh::lit_surface]. Positions and
/// normals are in world space. StaticVertex.cell contains highlight strength,
/// highlight exponent, alpha role (0 coverage, 1 gloss, 2 skin gloss) and either local exposure
/// (actors, 1 for neutral lighting) or planar reflectivity (scenery).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// Retain baked vertex lighting and receive shadows on the actual triangles.
    Scenery,
    /// Cast and receive shadows. Shade the posed normals with the camera lights.
    Actor,
}

pub(super) struct Pipelines {
    shadow: RenderPipeline,
    actor: RenderPipeline,
    scenery: RenderPipeline,
}

impl Pipelines {
    pub(super) fn new(renderer: &Renderer, format: TextureFormat) -> Self {
        let device = &renderer.device;
        // The world-space pass uses no screen-linear varyings. Use the GLES
        // compatible declaration on all backends.
        let mut source = super::scene_shader(Backend::Gl).into_owned();
        source.push_str(include_str!("surface.wgsl"));
        let shader = device.create_shader_module(ShaderModuleDescriptor { label: Some("world lighting"), source: ShaderSource::Wgsl(source.into()) });
        let globals = Some(&renderer.globals_layout);
        let texture = Some(&renderer.texture_layout);
        let layout = |groups: &[Option<&BindGroupLayout>]| device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, immediate_size: 0 });
        let map = layout(&[globals, texture]);
        let lit = layout(&[globals, texture, texture, texture]);
        let vb = VertexBufferLayout {
            array_stride: std::mem::size_of::<StaticVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4],
        };
        let make = |vs: &str, fs: &str, shadow: bool| {
            let max = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max };
            let count = if shadow { 1 } else { renderer.settings.msaa };
            let coverage = count > 1;
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(if shadow { &map } else { &lit }),
                vertex: VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[Some(vb.clone())] },
                primitive: PrimitiveState::default(),
                depth_stencil: (!shadow).then(|| DepthStencilState {
                    format: depth_format(device),
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState { count, alpha_to_coverage_enabled: coverage, ..Default::default() },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: PipelineCompilationOptions { constants: if coverage { &[("coverage", 1.0)] } else { &[] }, ..Default::default() },
                    targets: &[Some(ColorTargetState {
                        format: if shadow { TextureFormat::Rgba8Unorm } else { format },
                        blend: shadow.then_some(BlendState { color: max, alpha: max }),
                        write_mask: if coverage { ColorWrites::COLOR } else { ColorWrites::ALL },
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self { shadow: make("vs_depth_range", "fs_depth_range", true), actor: make("vs_surface", "fs_actor", false), scenery: make("vs_surface", "fs_scenery", false) }
    }

    pub(super) fn project(&self, r: &Renderer, enc: &mut CommandEncoder, meshes: &[&StaticMesh], smooth: usize, stats: &mut RenderStats) {
        let view = r.shadow_map.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            label: Some("world-space shadow depth range"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.shadow);
        pass.set_bind_group(0, &r.globals_group, &[]);
        for mesh in meshes.iter().filter(|m| m.surface == Some(Surface::Actor)) {
            draw_mesh(&mut pass, mesh, smooth, stats);
        }
    }

    pub(super) fn draw(&self, r: &Renderer, pass: &mut RenderPass<'_>, meshes: &[&StaticMesh], smooth: usize, stats: &mut RenderStats) {
        for (kind, pipeline) in [(Surface::Scenery, &self.scenery), (Surface::Actor, &self.actor)] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &r.globals_group, &[]);
            pass.set_bind_group(2, &r.shadow_map_group, &[]);
            // The shader skips planar samples when no mirror was requested.
            pass.set_bind_group(3, r.reflection.as_ref().map_or(&r.shadow_map_group, |t| &t.group), &[]);
            for mesh in meshes.iter().filter(|m| m.surface == Some(kind)) {
                draw_mesh(pass, mesh, smooth, stats);
            }
        }
    }
}

fn draw_mesh(pass: &mut RenderPass<'_>, mesh: &StaticMesh, smooth: usize, stats: &mut RenderStats) {
    pass.set_bind_group(1, mesh.texture.group(smooth), &[]);
    pass.set_vertex_buffer(0, mesh.vbuf.slice(..));
    pass.set_index_buffer(mesh.ibuf.slice(..), IndexFormat::Uint32);
    pass.draw_indexed(0..mesh.count, 0, 0..1);
    stats.draw_calls += 1;
    stats.triangles += mesh.count / 3;
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::Surface;
    use crate::{Camera, RenderSettings, Renderer, Shadow, StaticVertex};
    use glam::Vec3;

    fn quad(x: f32, y: f32, half: f32, gloss: bool) -> [StaticVertex; 4] {
        [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[u, v]| StaticVertex {
            pos: [x + u * half, y, v * half],
            uv: [0.5; 2],
            color: [1.; 4],
            normal: [0., 1., 0., 0.],
            cell: [0., 8., if gloss { 1. } else { 0. }, 0.],
        })
    }

    #[test]
    fn projected_shadow_follows_visible_surfaces_and_respects_alpha() {
        let Ok(mut renderer) = Renderer::headless(96, 96) else { return };
        let mut cam = Camera::new(Vec3::new(0., 4., 0.01), Vec3::ZERO, 0.8);
        let indices = [0, 1, 2, 0, 2, 3];
        let paint = renderer.texture(1, 1, &[180, 180, 180, 255]);
        let clear = renderer.texture(1, 1, &[255, 255, 255, 0]);
        let mut actor = renderer.dynamic_mesh(&quad(-0.9, 0.9, 0.43, true), &indices, clear.clone()).lit_surface(Surface::Actor);
        let mut skin = quad(-0.9, 0.9, 0.43, true);
        for vertex in &mut skin {
            vertex.cell = [0.07, 17., 2., 1.];
        }
        let skin = renderer.static_mesh(&skin, &indices, clear.clone()).lit_surface(Surface::Actor);
        let hole = renderer.static_mesh(&quad(-0.9, 0.9, 0.43, false), &indices, clear).lit_surface(Surface::Actor);
        let floor = |y| renderer.static_mesh(&quad(0., y, 2., false), &indices, paint.clone()).lit_surface(Surface::Scenery);
        let low = floor(0.);
        let step = floor(0.22);
        let high = floor(1.2);
        let pixel = |r: &mut Renderer, c: &Camera, meshes: &[&crate::StaticMesh]| {
            r.render_with(c, &[], meshes, &[], None, &[], None).unwrap();
            r.capture().unwrap().rgba[(48 * 96 + 48) * 4]
        };
        for samples in [1, 4] {
            renderer.set_settings(RenderSettings { msaa: samples, ..Default::default() });
            cam.gamma = samples == 4;
            cam.shadow = Some(Shadow { toward: Vec3::new(-1., 1., 0.), floor: 0., colour: Vec3::ZERO, alpha: Some(0.45), around: None });
            let untouched = pixel(&mut renderer, &cam, &[&low]);
            assert!(untouched.abs_diff(180) < 3);
            assert!(pixel(&mut renderer, &cam, &[&low, &actor]) < untouched - 50);
            // Zero gloss still casts a solid shadow on exposed skin.
            assert!(pixel(&mut renderer, &cam, &[&low, &skin]) < untouched - 50);
            assert!(pixel(&mut renderer, &cam, &[&step, &actor]) < untouched - 50);
            assert_eq!(pixel(&mut renderer, &cam, &[&high, &actor]), untouched);
            assert_eq!(pixel(&mut renderer, &cam, &[&low, &hole]), untouched);
            // The projection must follow a new pose and leave no stale shadow.
            renderer.update_mesh(&mut actor, &quad(1.2, 0.9, 0.43, true));
            assert_eq!(pixel(&mut renderer, &cam, &[&low, &actor]), untouched);
            renderer.update_mesh(&mut actor, &quad(-0.9, 0.9, 0.43, true));
            cam.shadow = None;
            assert_eq!(pixel(&mut renderer, &cam, &[&low, &actor]), untouched);
        }
    }
}
