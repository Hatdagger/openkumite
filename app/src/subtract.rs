//! The GS's blends egui's cannot draw: subtractive sprites (ALPHA 0x42: Cd - Cs x As) and alpha blends whose As goes
//! over 1 ((Cs - Cd) x As + Cd with As up to 2: DOA2's messages, the background shown inverted), as egui_wgpu paint
//! callbacks drawing a picture (or a part of it) over its rect with their own pipelines.

use kumite_render::wgpu;
use std::{collections::BTreeMap, path::PathBuf};

/// The pipeline and each picture's texture (by file), kept in the egui renderers' callback resources.
pub struct Subtract {
    pipe: wgpu::RenderPipeline,
    /// the GS alpha blend at As = 1.995 x the texel's alpha: where As <= 1 blended over, else As x Cs - (As - 1) x Cd
    over: wgpu::RenderPipeline,
    neg: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    groups: BTreeMap<(PathBuf, Option<[u32; 4]>), wgpu::BindGroup>,
}

const SHADER: &str = "
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct O { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> O {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    return O(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}
@fragment fn fs(o: O) -> @location(0) vec4<f32> { return textureSample(t, s, o.uv); }
// (DOA2's messages: the vertex alpha 255, As = 1.995 x At; premultiplied texels)
@fragment fn fs_over(o: O) -> @location(0) vec4<f32> {
    let p = textureSample(t, s, o.uv);
    if p.a * 1.995 > 1.0 { discard; }
    return p * 1.995;
}
@fragment fn fs_neg(o: O) -> @location(0) vec4<f32> {
    let p = textureSample(t, s, o.uv);
    if p.a * 1.995 <= 1.0 { discard; }
    return vec4<f32>(p.rgb * 1.995, p.a * 1.995 - 1.0);
}
";

impl Subtract {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("subtract"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("subtract"),
            entries: &[
                entry(0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("subtract"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::ReverseSubtract },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let make = |fs: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("subtract"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipe = make("fs", blend);
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let over = make("fs_over", wgpu::BlendState { color: wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING.color, alpha: keep });
        let minus = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Subtract };
        let neg = make("fs_neg", wgpu::BlendState { color: minus, alpha: keep });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Self { pipe, over, neg, layout, sampler, groups: BTreeMap::new() }
    }
}

/// One picture (or its texels `crop`: x, y, w, h) subtracted over a rect (`k` > 0), or blended at DOA2's As (`k` 0).
struct Quad {
    file: PathBuf,
    crop: Option<[u32; 4]>,
    k: f32,
}

impl egui_wgpu::CallbackTrait for Quad {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _: &egui_wgpu::ScreenDescriptor, _: &mut wgpu::CommandEncoder, res: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(s) = res.get_mut::<Subtract>() else { return vec![] };
        let key = (self.file.clone(), self.crop);
        if !s.groups.contains_key(&key) {
            let image = match crate::art::load_png(&self.file) {
                Ok(i) => i,
                Err(e) => {
                    log::warn!("{}: {e:#}", self.file.display());
                    return vec![];
                }
            };
            let image = match self.crop {
                Some([x, y, w, h]) => image.region_by_pixels([x as usize, y as usize], [w as usize, h as usize]),
                None => image,
            };
            let [w, h] = image.resolution().map(|n| n as u32);
            let size = wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 };
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("subtract"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            // (egui's pixels are premultiplied: Cs x As)
            let bytes: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
            queue.write_texture(tex.as_image_copy(), &bytes, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None }, size);
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("subtract"),
                layout: &s.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&s.sampler) },
                ],
            });
            s.groups.insert(key, group);
        }
        vec![]
    }

    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(s) = res.get::<Subtract>() else { return };
        let Some(group) = s.groups.get(&(self.file.clone(), self.crop)) else { return };
        pass.set_bind_group(0, group, &[]);
        if self.k > 0.0 {
            pass.set_pipeline(&s.pipe);
            let k = f64::from(self.k.clamp(0.0, 1.0));
            pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k });
            pass.draw(0..4, 0..1);
        } else {
            for p in [&s.over, &s.neg] {
                pass.set_pipeline(p);
                pass.draw(0..4, 0..1);
            }
        }
    }
}

/// Subtract picture `file` (a PNG already fetched: [`crate::art::Art::pic`] has it) times `k` over `rect` (screen
/// points).
pub fn quad(painter: &egui::Painter, rect: egui::Rect, file: PathBuf, k: f32) {
    if k > 0.0 {
        painter.add(egui_wgpu::Callback::new_paint_callback(rect, Quad { file, crop: None, k }));
    }
}

/// DOA2's message texels `crop` of picture `file` over `rect`, blended as the GS does at As = 1.995 x At.
pub fn bright(painter: &egui::Painter, rect: egui::Rect, file: PathBuf, crop: [u32; 4]) {
    painter.add(egui_wgpu::Callback::new_paint_callback(rect, Quad { file, crop: Some(crop), k: 0.0 }));
}
