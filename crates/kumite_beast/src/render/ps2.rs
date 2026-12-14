//! The PS2 game's models (engine addition, `formats::br3_model`): a pipeline family of its own, so
//! every draw of the main game keeps its shaders bit for bit.
//!
//! State: presentation (reads the state, never writes it)
//!
//! `Renderer::upload_ps2` makes a `Ps2Model` (vertices in the glTF layout, its draws with their blend, filter and
//! lighting, its textures sampled as sRGB with the material's filter); `ps2_instance` / `set_ps2_instance` place one
//! for a frame with its joint palette (up to `MAX_JOINTS`: the PS2 fighters have ~130 bones, past the main pipeline's
//! 64) and its light; `frame_ps2` draws a list of them into the window with a depth buffer of its own, the opaque and
//! masked draws of every model first, then the blended and added ones in the list's order, then a 2D layer of
//! coloured rectangles (`Rect`, window pixels: text and panels), and presents. Shaders: `shaders/ps2.wgsl`.

use super::{Renderer, Target};
use crate::formats::br3_model::{Blend, Br3Model};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

/// The joint palette's size (`shaders/ps2.wgsl`, `formats::br3_model::MAX_PALETTE`): 192 × 64 bytes keeps an
/// instance's uniform under WebGL2's 16 KiB.
pub const MAX_JOINTS: usize = 192;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    view_proj: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    light: [f32; 4],
    params: [f32; 4],
    game: [[f32; 4]; 8],
    joints: [[[f32; 4]; 4]; MAX_JOINTS],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FlatVertex {
    pos: [f32; 2],
    col: [f32; 4],
}

/// A rectangle of the 2D layer: x0, y0, x1, y1 in window pixels from the top left, and its colour (gamma, alpha).
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub r: [f32; 4],
    pub col: [f32; 4],
}

/// How a 2D quad goes over what is behind it (the GS's ALPHA forms the game uses).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadBlend {
    Opaque,
    /// (Cs − Cd)·As + Cd
    Alpha,
    /// Cs·As + Cd
    Add,
}

/// A textured 2D quad (the PS2 game's sprites): corners in window pixels (top left, top right, bottom left, bottom
/// right), UVs 0..1, the colour it modulates the texture with (1.0 = the GS's 0x80), its texture (an index into the
/// frame's textures; None: white), its blend.
#[derive(Clone, Copy, Debug)]
pub struct Quad2 {
    pub xy: [[f32; 2]; 4],
    pub uv: [[f32; 2]; 4],
    /// each corner's colour (in `xy`'s order; 1.0 = the GS's 0x80)
    pub col: [[f32; 4]; 4],
    pub tex: Option<usize>,
    pub blend: QuadBlend,
}

/// A 2D quad's texture on the GS (`Renderer::ps2_texture`).
pub struct Ps2Texture {
    bind: wgpu::BindGroup,
    pub bytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct QuadVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    col: [f32; 4],
}

/// A model's light: the direction towards it (world space), the ambient and diffuse terms, a brightness over all.
#[derive(Clone, Copy, Debug)]
pub struct Ps2Light {
    pub dir: Vec3,
    pub ambient: f32,
    pub diffuse: f32,
    pub bright: f32,
    /// the BR3 game's own vertex lighting (`fight::br3::draw::Draw3d::lights`), done per vertex from the normals
    /// turned by their joint: rows 0..2 the directions towards the lights, 3..5 their colours, 6 the ambient, 7 (x:
    /// 1 = on, y: the lit colour's scale, z: its clamp in the colour's units); all zero: off
    pub game: [[f32; 4]; 8],
}

impl Default for Ps2Light {
    fn default() -> Self {
        Ps2Light { dir: Vec3::new(-0.35, 0.8, 0.5).normalize(), ambient: 0.62, diffuse: 0.55, bright: 1.0, game: [[0.0; 4]; 8] }
    }
}

#[derive(Clone, Copy)]
struct Ps2Draw {
    first: u32,
    count: u32,
    /// texture slot: None = white
    tex: Option<usize>,
    nearest: bool,
    blend: Blend,
    lit: bool,
}

pub struct Ps2Model {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    draws: Vec<Ps2Draw>,
    /// per image: [bilinear, nearest]
    textures: Vec<[wgpu::BindGroup; 2]>,
    /// GPU bytes (textures, buffers)
    pub bytes: [u64; 2],
}

pub struct Ps2Instance {
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

/// The pipelines (per blend × [unlit, lit]), the 2D layer's, the layouts, samplers, the white texture and the depth
/// buffer (made for the window's size).
pub(super) struct Ps2Pipes {
    pipes: Vec<[wgpu::RenderPipeline; 2]>,
    flat: wgpu::RenderPipeline,
    inst_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    white: wgpu::BindGroup,
    depth: Option<([u32; 2], wgpu::TextureView)>,
    flat_buf: Option<wgpu::Buffer>,
    /// the 2D quads: [opaque, alpha, add]; their vertices; the white texture (gamma)
    quad_pipes: Vec<wgpu::RenderPipeline>,
    quad_buf: Option<wgpu::Buffer>,
    quad_white: wgpu::BindGroup,
}

fn blend_index(b: Blend) -> usize {
    match b {
        Blend::Opaque => 0,
        Blend::Mask => 1,
        Blend::Alpha => 2,
        Blend::Add => 3,
        Blend::Sub => 4,
    }
}

impl Ps2Pipes {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Ps2Pipes {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ps2"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ps2.wgsl").into()),
        });
        let inst_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ps2 instance"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ps2 texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ps2"),
            bind_group_layouts: &[Some(&inst_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Uint32x4, 5 => Float32x4];
        let vlayout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<crate::formats::gltf_model::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        };
        let pipe = |b: Blend, lit: bool| {
            let fs = match (b, lit) {
                (Blend::Mask, false) => "fs_mask",
                (Blend::Mask, true) => "fs_lit_mask",
                (_, false) => "fs",
                (_, true) => "fs_lit",
            };
            let blend = match b {
                Blend::Opaque | Blend::Mask => None,
                Blend::Alpha => Some(wgpu::BlendState::ALPHA_BLENDING),
                Blend::Add | Blend::Sub => Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::SrcAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: if b == Blend::Sub { wgpu::BlendOperation::ReverseSubtract } else { wgpu::BlendOperation::Add },
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("ps2"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    buffers: &[Some(vlayout.clone())],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(matches!(b, Blend::Opaque | Blend::Mask)),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipes = [Blend::Opaque, Blend::Mask, Blend::Alpha, Blend::Add, Blend::Sub].iter().map(|&b| [pipe(b, false), pipe(b, true)]).collect();
        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ps2 quad"),
            // group 1 as the models' textures (the shader module is shared); group 0 unused
            bind_group_layouts: &[None, Some(&tex_layout)],
            immediate_size: 0,
        });
        let flat_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("ps2 flat"), bind_group_layouts: &[], immediate_size: 0 });
        let fattrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let flat = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ps2 flat"),
            layout: Some(&flat_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_flat"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FlatVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &fattrs,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_flat"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = |f: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("ps2"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: f,
                min_filter: f,
                ..Default::default()
            })
        };
        let (linear, nearest) = (sampler(wgpu::FilterMode::Linear), sampler(wgpu::FilterMode::Nearest));
        let white = super::targets::make_texture(device, queue, &tex_layout, &linear, 1, 1, &[255; 4]);
        let qattrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let lin = !format.is_srgb();
        let quad_pipes = [QuadBlend::Opaque, QuadBlend::Alpha, QuadBlend::Add]
            .iter()
            .map(|&b| {
                let blend = match b {
                    QuadBlend::Opaque => None,
                    QuadBlend::Alpha => Some(wgpu::BlendState::ALPHA_BLENDING),
                    QuadBlend::Add => Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                };
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("ps2 quad"),
                    layout: Some(&quad_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_quad"),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<QuadVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &qattrs,
                        })],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(if lin { "fs_quad" } else { "fs_quad_lin" }),
                        targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::Always),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        let quad_white = Self::texture_gamma(device, queue, &tex_layout, &nearest, 1, 1, &[255; 4]);
        Ps2Pipes { pipes, flat, inst_layout, tex_layout, linear, nearest, white, depth: None, flat_buf: None, quad_pipes, quad_buf: None, quad_white }
    }

    /// A texture kept in gamma (the GS's colours, modulated as they are).
    fn texture_gamma(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> wgpu::BindGroup {
        let tex = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("ps2 2d"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        );
        let view = tex.create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ps2 2d"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }
}

impl Renderer {
    fn ps2(&mut self) -> &mut Ps2Pipes {
        let (device, queue, format) = (&self.device, &self.queue, self.config.format);
        self.ps2.get_or_insert_with(|| Ps2Pipes::new(device, queue, format))
    }

    /// A BR3 model on the GPU (module header).
    pub fn upload_ps2(&mut self, m: &Br3Model) -> Ps2Model {
        self.ps2();
        let p = self.ps2.as_ref().expect("made above");
        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ps2 vertices"),
            contents: bytemuck::cast_slice(&m.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ps2 indices"),
            contents: bytemuck::cast_slice(&m.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let textures = m
            .images
            .iter()
            .map(|i| {
                let tex = self.device.create_texture_with_data(
                    &self.queue,
                    &wgpu::TextureDescriptor {
                        label: Some("ps2"),
                        size: wgpu::Extent3d { width: i.width, height: i.height, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &i.rgba,
                );
                let view = tex.create_view(&Default::default());
                let bind = |s: &wgpu::Sampler| {
                    self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("ps2"),
                        layout: &p.tex_layout,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(s) },
                        ],
                    })
                };
                [bind(&p.linear), bind(&p.nearest)]
            })
            .collect();
        let draws = m
            .draws
            .iter()
            .map(|d| Ps2Draw {
                first: d.first,
                count: d.count,
                tex: d.image.filter(|&i| i < m.images.len()),
                nearest: d.nearest,
                blend: d.blend,
                lit: !d.unlit,
            })
            .collect();
        let tex: u64 = m.images.iter().map(|i| 4 * i.width as u64 * i.height as u64).sum();
        Ps2Model { bytes: [tex, vbuf.size() + ibuf.size()], vbuf, ibuf, draws, textures }
    }

    /// A 2D quad's texture (RGBA8 in gamma; `nearest` or bilinear sampling).
    pub fn ps2_texture(&mut self, w: u32, h: u32, rgba: &[u8], nearest: bool) -> Ps2Texture {
        self.ps2();
        let p = self.ps2.as_ref().expect("made above");
        let bind = Ps2Pipes::texture_gamma(&self.device, &self.queue, &p.tex_layout, if nearest { &p.nearest } else { &p.linear }, w, h, rgba);
        Ps2Texture { bind, bytes: 4 * w as u64 * h as u64 }
    }

    pub fn ps2_instance(&mut self) -> Ps2Instance {
        self.ps2();
        let p = self.ps2.as_ref().expect("made above");
        let ubuf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ps2 instance"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ps2 instance"),
            layout: &p.inst_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        Ps2Instance { ubuf, bind }
    }

    /// Places `inst` for the next frame: its camera, model matrix, joint palette (past `MAX_JOINTS`: dropped) and light.
    pub fn set_ps2_instance(&self, inst: &Ps2Instance, view_proj: Mat4, model: Mat4, joints: &[Mat4], light: Ps2Light) {
        let mut u = Uniform {
            view_proj: view_proj.to_cols_array_2d(),
            model: model.to_cols_array_2d(),
            light: [light.dir.x, light.dir.y, light.dir.z, 0.0],
            params: [light.ambient, light.diffuse, light.bright, if self.manual_srgb { 1.0 } else { 0.0 }],
            game: light.game,
            joints: [Mat4::IDENTITY.to_cols_array_2d(); MAX_JOINTS],
        };
        for (d, s) in u.joints.iter_mut().zip(joints) {
            *d = s.to_cols_array_2d();
        }
        self.queue.write_buffer(&inst.ubuf, 0, bytemuck::bytes_of(&u));
    }

    /// One frame of PS2 models and the 2D layer, presented (module header). False when there was no surface texture
    /// (nothing drawn).
    pub fn frame_ps2(&mut self, items: &[(&Ps2Model, &Ps2Instance)], rects: &[Rect], clear: [f64; 3]) -> bool {
        self.frame_ps2_quads(items, &[], &[], None, rects, clear)
    }

    /// `frame_ps2` with 2D quads drawn after the models and before the rectangles, in their order (`Quad2`).
    /// `clip`: the quads' scissor (x0, y0, x1, y1 in window pixels; the GS's drawing area).
    pub fn frame_ps2_quads(
        &mut self,
        items: &[(&Ps2Model, &Ps2Instance)],
        quads: &[Quad2],
        textures: &[&Ps2Texture],
        clip: Option<[f32; 4]>,
        rects: &[Rect],
        clear: [f64; 3],
    ) -> bool {
        if !self.acquire() || self.out.is_none() {
            // no surface (the window hidden): the writes the caller queued this frame (instances' uniforms, new
            // textures) flushed all the same, else wgpu keeps their staging memory until a submit, frame after frame
            self.queue.submit(std::iter::empty());
            let _ = self.device.poll(wgpu::PollType::Poll);
            return false;
        }
        let Some(out) = self.out.take() else { return false };
        let size = [self.config.width.max(1), self.config.height.max(1)];
        let manual = self.manual_srgb;
        self.ps2();
        let p = self.ps2.as_mut().expect("made above");
        if p.depth.as_ref().is_none_or(|(s, _)| *s != size) {
            let view = self
                .device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("ps2 depth"),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Depth32Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            p.depth = Some((size, view));
        }
        // the 2D layer: two triangles per rectangle, window pixels → clip space; colours given in gamma space,
        // linearised for an sRGB surface
        let lin = |c: f32| if manual { c } else { c.powf(2.2) };
        let mut flat: Vec<FlatVertex> = Vec::with_capacity(rects.len() * 6);
        for r in rects {
            let x = |v: f32| v / size[0] as f32 * 2.0 - 1.0;
            let y = |v: f32| 1.0 - v / size[1] as f32 * 2.0;
            let col = [lin(r.col[0]), lin(r.col[1]), lin(r.col[2]), r.col[3]];
            let [x0, y0, x1, y1] = [x(r.r[0]), y(r.r[1]), x(r.r[2]), y(r.r[3])];
            for pos in [[x0, y0], [x1, y0], [x1, y1], [x0, y0], [x1, y1], [x0, y1]] {
                flat.push(FlatVertex { pos, col });
            }
        }
        let bytes: &[u8] = bytemuck::cast_slice(&flat);
        if !bytes.is_empty() && p.flat_buf.as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
            p.flat_buf = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ps2 flat"),
                size: (bytes.len() as u64).next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(b) = p.flat_buf.as_ref().filter(|_| !bytes.is_empty()) {
            self.queue.write_buffer(b, 0, bytes);
        }
        // the 2D quads: two triangles each, window pixels → clip space
        let mut qv: Vec<QuadVertex> = Vec::with_capacity(quads.len() * 6);
        for q in quads {
            let x = |v: f32| v / size[0] as f32 * 2.0 - 1.0;
            let y = |v: f32| 1.0 - v / size[1] as f32 * 2.0;
            let c: [QuadVertex; 4] = std::array::from_fn(|k| QuadVertex { pos: [x(q.xy[k][0]), y(q.xy[k][1])], uv: q.uv[k], col: q.col[k] });
            qv.extend([c[0], c[1], c[3], c[0], c[3], c[2]]);
        }
        let qbytes: &[u8] = bytemuck::cast_slice(&qv);
        if !qbytes.is_empty() && p.quad_buf.as_ref().is_none_or(|b| b.size() < qbytes.len() as u64) {
            p.quad_buf = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ps2 quads"),
                size: (qbytes.len() as u64).next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(b) = p.quad_buf.as_ref().filter(|_| !qbytes.is_empty()) {
            self.queue.write_buffer(b, 0, qbytes);
        }
        let view = out.texture().create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ps2 frame") });
        {
            let c = |v: f64| if manual { v } else { v.powf(2.2) };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ps2"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: c(clear[0]), g: c(clear[1]), b: c(clear[2]), a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &p.depth.as_ref().expect("made above").1,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            // the models inside the quads' clip too (the PS2 game's 4:3 picture)
            if let Some(c) = clip {
                let x0 = (c[0].max(0.0) as u32).min(size[0] - 1);
                let y0 = (c[1].max(0.0) as u32).min(size[1] - 1);
                let x1 = (c[2].max(0.0) as u32).clamp(x0 + 1, size[0]);
                let y1 = (c[3].max(0.0) as u32).clamp(y0 + 1, size[1]);
                pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
            }
            // the opaque and masked draws of every model, then the blended and added ones
            for pass_blended in [false, true] {
                for (m, inst) in items {
                    pass.set_bind_group(0, &inst.bind, &[]);
                    pass.set_vertex_buffer(0, m.vbuf.slice(..));
                    pass.set_index_buffer(m.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    for d in m.draws.iter().filter(|d| matches!(d.blend, Blend::Alpha | Blend::Add | Blend::Sub) == pass_blended) {
                        pass.set_pipeline(&p.pipes[blend_index(d.blend)][d.lit as usize]);
                        let tex = match d.tex {
                            Some(t) => &m.textures[t][d.nearest as usize],
                            None => &p.white,
                        };
                        pass.set_bind_group(1, tex, &[]);
                        pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
                    }
                }
            }
            if let Some(b) = p.quad_buf.as_ref().filter(|_| !quads.is_empty()) {
                if let Some(c) = clip {
                    let x0 = (c[0].max(0.0) as u32).min(size[0] - 1);
                    let y0 = (c[1].max(0.0) as u32).min(size[1] - 1);
                    let x1 = (c[2].max(0.0) as u32).clamp(x0 + 1, size[0]);
                    let y1 = (c[3].max(0.0) as u32).clamp(y0 + 1, size[1]);
                    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                }
                pass.set_vertex_buffer(0, b.slice(..qbytes.len() as u64));
                for (k, q) in quads.iter().enumerate() {
                    let pipe = match q.blend {
                        QuadBlend::Opaque => 0,
                        QuadBlend::Alpha => 1,
                        QuadBlend::Add => 2,
                    };
                    pass.set_pipeline(&p.quad_pipes[pipe]);
                    let t = q.tex.and_then(|i| textures.get(i)).map_or(&p.quad_white, |t| &t.bind);
                    pass.set_bind_group(1, t, &[]);
                    pass.draw(6 * k as u32..6 * k as u32 + 6, 0..1);
                }
                pass.set_scissor_rect(0, 0, size[0], size[1]);
            }
            if let Some(b) = p.flat_buf.as_ref().filter(|_| !flat.is_empty()) {
                pass.set_pipeline(&p.flat);
                pass.set_vertex_buffer(0, b.slice(..bytes.len() as u64));
                pass.draw(0..flat.len() as u32, 0..1);
            }
        }
        // a debug capture: the frame copied out before it is presented
        let (w, h) = (self.config.width, self.config.height);
        let row = (w * 4).div_ceil(256) * 256;
        let readback = (std::mem::take(&mut self.ps2_capture) && self.config.usage.contains(wgpu::TextureUsages::COPY_SRC)).then(|| {
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (row * h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                out.texture().as_image_copy(),
                wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            buf
        });
        // the windowless renderer: the frame copied into its next readback buffer (`offscreen`, a video's frames)
        #[cfg(not(target_arch = "wasm32"))]
        let video = self.offscreen.as_mut().and_then(|o| o.copy(&mut enc, out.texture()));
        #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
        let submitted = self.queue.submit([enc.finish()]);
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(o), Some(k)) = (&mut self.offscreen, video) {
            o.submitted(k, submitted);
        }
        if let Target::Surface(t) = out {
            self.queue.present(t);
        }
        let _ = self.device.poll(wgpu::PollType::Poll);
        if let Some(buf) = readback {
            self.ps2_shot = self.read_rgba(&buf, w, h, row);
        }
        true
    }

    /// A read-back buffer of the surface (`row` bytes a line) as RGBA8.
    fn read_rgba(&self, buf: &wgpu::Buffer, w: u32, h: u32, row: u32) -> Option<(u32, u32, Vec<u8>)> {
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().ok()?.ok()?;
        let data = buf.slice(..).get_mapped_range().ok()?;
        let bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let line = &data[(y * row) as usize..(y * row + w * 4) as usize];
            for px in line.as_chunks::<4>().0 {
                if bgra {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        Some((w, h, rgba))
    }
}
