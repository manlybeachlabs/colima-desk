// RUI-KIT-SQ1 patch: continuous corners for glass panes (corner_smoothing).
// SPDX-License-Identifier: AGPL-3.0-only
//! RUI-GLASS0 patch: draws `PrimitiveBatch::Glass`. For each pane the frame drawn so far is
//! copied under the pane's sample area, blurred by a few half-size passes (dual Kawase), and
//! drawn back inside the pane's shape by `fs_glass_composite` (see `glass.wgsl`).
//! The frame texture must allow copies (`TextureUsages::COPY_SRC`); without that every pane
//! draws its opaque fallback.

use bytemuck::{Pod, Zeroable};
use gpui::{Glass, Rgba};
use std::num::NonZeroU64;

const SHADER: &str = include_str!("glass.wgsl");
/// Half-size levels the blur can go down to.
const MAX_LEVELS: usize = 5;
/// Uniform slots one pane can use: down and up passes plus the composite.
const SLOTS_PER_PANE: usize = 2 * MAX_LEVELS;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct GlassUniforms {
    src_size: [f32; 2],
    src_valid: [f32; 2],
    target_size: [f32; 2],
    offset: f32,
    scale: f32,
    rect: [f32; 4],
    region: [f32; 4],
    shape_a: [f32; 4],
    shape_b: [f32; 4],
    shape: [f32; 4],
    tint: [f32; 4],
    fallback: [f32; 4],
    lens: [f32; 4],
    light: [f32; 4],
    flags: [f32; 4],
    shadow: [f32; 4],
}

struct Level {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: [u32; 2],
}

struct Textures {
    frame_size: [u32; 2],
    /// RUI-SONORA0: the size the textures were made at (`glass_texture_size`), at least `frame_size`.
    alloc_size: [u32; 2],
    format: wgpu::TextureFormat,
    copy: Level,
    down: Vec<Level>,
    up: Vec<Level>,
}

/// A pane made ready by [`GlassRenderer::prepare`]: what its composite binds.
pub(crate) struct PreparedGlass {
    slot: u32,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    Copy,
    Down(usize),
    Up(usize),
}

pub(crate) struct GlassRenderer {
    uniform_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    shader: wgpu::ShaderModule,
    blur_pipelines: Option<(wgpu::TextureFormat, wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    composite_pipeline: Option<(wgpu::TextureFormat, bool, wgpu::RenderPipeline)>,
    uniform_buffer: Option<(wgpu::Buffer, wgpu::BindGroup, usize)>,
    stride: u64,
    staged: Vec<u8>,
    textures: Option<Textures>,
    /// RUI-SONORA0: when a frame last had a pane; the textures go after `GLASS_IDLE_RELEASE`.
    last_used: std::time::Instant,
}

impl GlassRenderer {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass_uniforms_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<GlassUniforms>() as u64),
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass_texture_layout"),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let stride = (std::mem::size_of::<GlassUniforms>() as u64).next_multiple_of(alignment.max(16));
        Self {
            uniform_layout,
            texture_layout,
            sampler,
            shader,
            blur_pipelines: None,
            composite_pipeline: None,
            uniform_buffer: None,
            stride,
            staged: Vec::new(),
            textures: None,
            last_used: std::time::Instant::now(),
        }
    }

    fn pipeline(
        &self,
        device: &wgpu::Device,
        name: &str,
        fragment: &str,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
        depth: Option<wgpu::TextureFormat>,
    ) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &[Some(&self.uniform_layout), Some(&self.texture_layout)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs_glass"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(fragment),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: depth.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Readies textures, pipelines and uniform space for a frame with `panes` panes.
    pub(crate) fn begin_frame(
        &mut self,
        device: &wgpu::Device,
        frame_size: [u32; 2],
        format: wgpu::TextureFormat,
        premultiplied: bool,
        depth_format: wgpu::TextureFormat,
        panes: usize,
    ) {
        self.staged.clear();
        if self.blur_pipelines.as_ref().is_none_or(|(f, ..)| *f != format) {
            let down = self.pipeline(device, "glass_down", "fs_glass_down", format, None, None);
            let up = self.pipeline(device, "glass_up", "fs_glass_up", format, None, None);
            self.blur_pipelines = Some((format, down, up));
        }
        if self
            .composite_pipeline
            .as_ref()
            .is_none_or(|(f, p, _)| *f != format || *p != premultiplied)
        {
            let blend = if premultiplied {
                wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING
            } else {
                wgpu::BlendState::ALPHA_BLENDING
            };
            let composite = self.pipeline(
                device,
                "glass_composite",
                "fs_glass_composite",
                format,
                Some(blend),
                Some(depth_format),
            );
            self.composite_pipeline = Some((format, premultiplied, composite));
        }
        let slots = panes * SLOTS_PER_PANE;
        if self.uniform_buffer.as_ref().is_none_or(|(_, _, capacity)| *capacity < slots) {
            let capacity = slots.next_power_of_two().max(SLOTS_PER_PANE * 2);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass_uniforms"),
                size: capacity as u64 * self.stride,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass_uniforms"),
                layout: &self.uniform_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: NonZeroU64::new(std::mem::size_of::<GlassUniforms>() as u64),
                    }),
                }],
            });
            self.uniform_buffer = Some((buffer, bind_group, capacity));
        }
        // RUI-SONORA0: textures in steps of 256 px, so a live resize reuses them.
        self.last_used = std::time::Instant::now();
        let alloc = gpui::glass_texture_size(frame_size);
        if self
            .textures
            .as_ref()
            .is_none_or(|t| t.alloc_size != alloc || t.format != format)
        {
            self.textures = Some(self.create_textures(device, alloc, format));
        }
        if let Some(t) = self.textures.as_mut() {
            t.frame_size = frame_size;
        }
    }

    /// RUI-SONORA0: called on frames without glass; gives the textures back once no pane has been
    /// drawn for `GLASS_IDLE_RELEASE`. Pipelines stay (small); the next pane makes textures again.
    pub(crate) fn idle(&mut self) {
        if self.textures.is_some() && self.last_used.elapsed() >= gpui::GLASS_IDLE_RELEASE {
            self.textures = None;
        }
    }

    fn create_level(&self, device: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat, render: bool) -> Level {
        let usage = if render {
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
        } else {
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass_level"),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass_level"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Level {
            texture,
            view,
            bind_group,
            size: [size[0].max(1), size[1].max(1)],
        }
    }

    fn create_textures(&self, device: &wgpu::Device, frame_size: [u32; 2], format: wgpu::TextureFormat) -> Textures {
        let copy = self.create_level(device, frame_size, format, false);
        let mut down = Vec::new();
        let mut up = Vec::new();
        for level in 1..=MAX_LEVELS {
            let size = [frame_size[0].div_ceil(1 << level), frame_size[1].div_ceil(1 << level)];
            down.push(self.create_level(device, size, format, true));
            if level < MAX_LEVELS {
                up.push(self.create_level(device, size, format, true));
            }
        }
        Textures {
            frame_size,
            alloc_size: frame_size,
            format,
            copy,
            down,
            up,
        }
    }

    fn stage(&mut self, uniforms: GlassUniforms) -> u32 {
        let slot = (self.staged.len() as u64 / self.stride) as u32;
        self.staged.extend_from_slice(bytemuck::bytes_of(&uniforms));
        self.staged.resize(((slot as u64 + 1) * self.stride) as usize, 0);
        slot
    }

    /// Writes the uniforms staged this frame. Call before the frame's commands are submitted.
    pub(crate) fn finish_frame(&mut self, queue: &wgpu::Queue) {
        if let Some((buffer, ..)) = &self.uniform_buffer
            && !self.staged.is_empty()
        {
            queue.write_buffer(buffer, 0, &self.staged);
        }
    }

    /// Copies and blurs what lies under `glass`. `frame` is the texture drawn so far, or
    /// `None` when it cannot be copied: then the pane draws its fallback.
    pub(crate) fn prepare(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: Option<&wgpu::Texture>,
        glass: &Glass,
        premultiplied: bool,
    ) -> PreparedGlass {
        let textures = self.textures.as_ref().expect("begin_frame first");
        let frame_size = textures.frame_size;
        let copy_size = textures.copy.size;
        let down_sizes: Vec<[u32; 2]> = textures.down.iter().map(|level| level.size).collect();
        let up_sizes: Vec<[u32; 2]> = textures.up.iter().map(|level| level.size).collect();
        let mut base = composite_uniforms(glass, frame_size, premultiplied);

        let left = glass.sample_bounds.origin.x.0.floor().max(0.0) as u32;
        let top = glass.sample_bounds.origin.y.0.floor().max(0.0) as u32;
        let right = (glass.sample_bounds.origin.x.0 + glass.sample_bounds.size.width.0)
            .ceil()
            .min(frame_size[0] as f32)
            .max(0.0) as u32;
        let bottom = (glass.sample_bounds.origin.y.0 + glass.sample_bounds.size.height.0)
            .ceil()
            .min(frame_size[1] as f32)
            .max(0.0) as u32;
        let Some(frame) = frame.filter(|_| right > left && bottom > top) else {
            base.flags[1] = 1.0;
            base.src_size = [1.0, 1.0];
            base.src_valid = [1.0, 1.0];
            let slot = self.stage(base);
            return PreparedGlass {
                slot,
                source: Source::Copy,
            };
        };
        let region = [right - left, bottom - top];
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: frame,
                mip_level: 0,
                origin: wgpu::Origin3d { x: left, y: top, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &textures.copy.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: region[0],
                height: region[1],
                depth_or_array_layers: 1,
            },
        );

        // Each level halves the size and about doubles the blur.
        // RUI-SONORA0: levels and offset from the shared plan (a spread continuous in the radius).
        let (levels, offset) = gpui::glass_blur_plan(glass.blur.0, MAX_LEVELS);

        let mut valid = region;
        let mut sizes = vec![region];
        let mut passes = Vec::new();
        for level in 0..levels {
            let src_size = if level == 0 { copy_size } else { down_sizes[level - 1] };
            let dst = [valid[0].div_ceil(2).max(1), valid[1].div_ceil(2).max(1)];
            let slot = self.stage(GlassUniforms {
                src_size: [src_size[0] as f32, src_size[1] as f32],
                src_valid: [valid[0] as f32, valid[1] as f32],
                target_size: [down_sizes[level][0] as f32, down_sizes[level][1] as f32],
                offset,
                rect: [0.0, 0.0, dst[0] as f32, dst[1] as f32],
                ..Default::default()
            });
            passes.push((true, level, slot));
            valid = dst;
            sizes.push(dst);
        }
        // Up again to level 1 (half size).
        let mut source = if levels == 0 { Source::Copy } else { Source::Down(levels - 1) };
        for level in (1..levels).rev() {
            // From level `level` (index level) up to index level - 1.
            let src_size = match source {
                Source::Down(i) => down_sizes[i],
                Source::Up(i) => up_sizes[i],
                Source::Copy => copy_size,
            };
            let dst = sizes[level];
            let target = up_sizes[level - 1];
            let slot = self.stage(GlassUniforms {
                src_size: [src_size[0] as f32, src_size[1] as f32],
                src_valid: [sizes[level + 1][0] as f32, sizes[level + 1][1] as f32],
                target_size: [target[0] as f32, target[1] as f32],
                offset,
                rect: [0.0, 0.0, dst[0] as f32, dst[1] as f32],
                ..Default::default()
            });
            passes.push((false, level - 1, slot));
            source = Source::Up(level - 1);
        }

        let textures = self.textures.as_ref().expect("textures");
        let (pipelines, bind_group) = (
            self.blur_pipelines.as_ref().expect("pipelines"),
            &self.uniform_buffer.as_ref().expect("uniforms").1,
        );
        let mut current = Source::Copy;
        for (down, index, slot) in passes {
            let (target, pipeline) = if down {
                (&textures.down[index], &pipelines.1)
            } else {
                (&textures.up[index], &pipelines.2)
            };
            let src = match current {
                Source::Copy => &textures.copy,
                Source::Down(i) => &textures.down[i],
                Source::Up(i) => &textures.up[i],
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass_blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[slot * self.stride as u32]);
            pass.set_bind_group(1, &src.bind_group, &[]);
            pass.draw(0..4, 0..1);
            drop(pass);
            current = if down { Source::Down(index) } else { Source::Up(index) };
        }

        let final_level = match current {
            Source::Copy => 0,
            Source::Down(i) | Source::Up(i) => i + 1,
        };
        let final_size = match current {
            Source::Copy => textures.copy.size,
            Source::Down(i) => textures.down[i].size,
            Source::Up(i) => textures.up[i].size,
        };
        let final_valid = sizes[final_level];
        base.src_size = [final_size[0] as f32, final_size[1] as f32];
        base.src_valid = [final_valid[0] as f32, final_valid[1] as f32];
        base.scale = (1u32 << final_level) as f32;
        base.region = [left as f32, top as f32, final_valid[0] as f32, final_valid[1] as f32];
        let slot = self.stage(base);
        PreparedGlass {
            slot,
            source: current,
        }
    }

    /// Draws a prepared pane into the open pass. The pass's bind groups must be set again after.
    pub(crate) fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, prepared: &PreparedGlass) {
        let (Some(textures), Some((_, _, pipeline)), Some((_, bind_group, _))) =
            (&self.textures, &self.composite_pipeline, &self.uniform_buffer)
        else {
            return;
        };
        let source = match prepared.source {
            Source::Copy => &textures.copy,
            Source::Down(i) => &textures.down[i],
            Source::Up(i) => &textures.up[i],
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[prepared.slot * self.stride as u32]);
        pass.set_bind_group(1, &source.bind_group, &[]);
        pass.draw(0..4, 0..1);
    }
}

fn rgba(color: Rgba) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

fn composite_uniforms(glass: &Glass, frame_size: [u32; 2], premultiplied: bool) -> GlassUniforms {
    let mask = glass.content_mask.bounds;
    let area = glass.bounds.intersect(&mask);
    let b = |bounds: gpui::Bounds<gpui::ScaledPixels>| {
        [
            bounds.origin.x.0,
            bounds.origin.y.0,
            bounds.size.width.0,
            bounds.size.height.0,
        ]
    };
    let has_second = glass.shapes[1].size.width.0 > 0.0 && glass.shapes[1].size.height.0 > 0.0;
    GlassUniforms {
        target_size: [frame_size[0] as f32, frame_size[1] as f32],
        rect: b(area),
        shape_a: b(glass.shapes[0]),
        shape_b: b(glass.shapes[1]),
        shape: [
            glass.radii[0].0,
            glass.radii[1].0,
            glass.blend.0,
            if has_second { 1.0 } else { 0.0 },
        ],
        tint: rgba(glass.tint.to_rgb()),
        fallback: rgba(glass.fallback.to_rgb()),
        lens: [glass.refraction.0, glass.bevel.0, glass.saturation, glass.rim],
        light: [glass.light.x.0, glass.light.y.0, glass.light_strength, glass.specular],
        flags: [
            if premultiplied { 1.0 } else { 0.0 },
            0.0,
            glass.opacity,
            glass.scale_factor,
        ],
        shadow: [glass.shadow, glass.corner_smoothing, 0.0, 0.0],
        scale: 1.0,
        ..Default::default()
    }
}
