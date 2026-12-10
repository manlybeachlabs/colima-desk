// RUI-KIT-SQ1 patch: continuous corners for glass panes (corner_smoothing).
// SPDX-License-Identifier: AGPL-3.0-only
//! RUI-GLASS0 patch: draws `PrimitiveBatch::Glass` with DirectX 11, the same steps as the wgpu
//! renderer (`gpui-pre-wgpu/src/glass.rs`): the frame drawn so far is copied under the pane's
//! sample area, blurred by half-size passes (dual Kawase), and drawn back inside the pane's shape
//! by `glass_composite_fragment` (`glass.hlsl`). The shaders are compiled at run time the first
//! time a frame has glass, so the build script is untouched.

use anyhow::{Context as _, Result};
use gpui::{Glass, Rgba};
use std::slice;
use windows::{
    Win32::Graphics::{
        Direct3D::{Fxc::D3DCompile, ID3DBlob, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
        Direct3D11::*,
        Dxgi::Common::*,
    },
    core::PCSTR,
};

const SOURCE: &str = include_str!("glass.hlsl");
/// Half-size levels the blur can go down to.
const MAX_LEVELS: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GlassParams {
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
    texture: ID3D11Texture2D,
    srv: Option<ID3D11ShaderResourceView>,
    rtv: Option<ID3D11RenderTargetView>,
    size: [u32; 2],
}

struct Textures {
    frame_size: [u32; 2],
    format: DXGI_FORMAT,
    copy: Level,
    down: Vec<Level>,
    up: Vec<Level>,
}

/// The state the main pass is in when a pane is reached, restored after the blur passes.
pub(crate) struct MainTarget<'a> {
    pub frame: &'a ID3D11Texture2D,
    pub rtv: &'a Option<ID3D11RenderTargetView>,
    pub dsv: Option<&'a ID3D11DepthStencilView>,
    pub viewport: &'a D3D11_VIEWPORT,
}

pub(crate) struct GlassRenderer {
    vertex: ID3D11VertexShader,
    down: ID3D11PixelShader,
    up: ID3D11PixelShader,
    composite: ID3D11PixelShader,
    params: Option<ID3D11Buffer>,
    sampler: Option<ID3D11SamplerState>,
    blend: ID3D11BlendState,
    no_blend: ID3D11BlendState,
    no_depth: ID3D11DepthStencilState,
    textures: Option<Textures>,
    /// RUI-SONORA0: when a frame last had a pane; the textures go after `GLASS_IDLE_RELEASE`.
    last_used: std::time::Instant,
}

fn compile(entry: &str, target: &str) -> Result<ID3DBlob> {
    let entry = format!("{entry}\0");
    let target = format!("{target}\0");
    let mut code = None;
    let mut errors = None;
    // SAFETY: the source, entry and target strings outlive the call; the blobs are out-parameters.
    let result = unsafe {
        D3DCompile(
            SOURCE.as_ptr() as *const _,
            SOURCE.len(),
            PCSTR(c"glass.hlsl".as_ptr() as *const u8),
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let message = errors
            .map(|blob| unsafe {
                let bytes = slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize());
                String::from_utf8_lossy(bytes).into_owned()
            })
            .unwrap_or_default();
        anyhow::bail!("glass shader {entry}: {error} {message}");
    }
    code.context("glass shader: no code")
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns this many bytes for as long as it lives.
    unsafe { slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

fn blend_state(device: &ID3D11Device, enabled: bool) -> Result<ID3D11BlendState> {
    // The same blending as GPUI's own pipelines (`create_blend_state`).
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0].BlendEnable = enabled.into();
    desc.RenderTarget[0].BlendOp = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].BlendOpAlpha = D3D11_BLEND_OP_ADD;
    desc.RenderTarget[0].SrcBlend = if enabled { D3D11_BLEND_SRC_ALPHA } else { D3D11_BLEND_ONE };
    desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
    desc.RenderTarget[0].DestBlend = if enabled { D3D11_BLEND_INV_SRC_ALPHA } else { D3D11_BLEND_ZERO };
    desc.RenderTarget[0].DestBlendAlpha = if enabled { D3D11_BLEND_INV_SRC_ALPHA } else { D3D11_BLEND_ZERO };
    desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
    let mut state = None;
    unsafe { device.CreateBlendState(&desc, Some(&mut state))? };
    state.context("blend state")
}

impl GlassRenderer {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self> {
        let vertex_blob = compile("glass_vertex", "vs_4_1")?;
        let mut vertex = None;
        unsafe { device.CreateVertexShader(bytes(&vertex_blob), None, Some(&mut vertex))? };
        let pixel = |entry: &str| -> Result<ID3D11PixelShader> {
            let blob = compile(entry, "ps_4_1")?;
            let mut shader = None;
            unsafe { device.CreatePixelShader(bytes(&blob), None, Some(&mut shader))? };
            shader.context("pixel shader")
        };
        let params = {
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<GlassParams>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut buffer = None;
            unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer))? };
            buffer
        };
        let sampler = {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: D3D11_FLOAT32_MAX,
                ..Default::default()
            };
            let mut sampler = None;
            unsafe { device.CreateSamplerState(&desc, Some(&mut sampler))? };
            sampler
        };
        let no_depth = {
            let desc = D3D11_DEPTH_STENCIL_DESC { DepthEnable: false.into(), DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ZERO, DepthFunc: D3D11_COMPARISON_ALWAYS, ..Default::default() };
            let mut state = None;
            unsafe { device.CreateDepthStencilState(&desc, Some(&mut state))? };
            state.context("depth state")?
        };
        Ok(Self {
            vertex: vertex.context("vertex shader")?,
            down: pixel("glass_down_fragment")?,
            up: pixel("glass_up_fragment")?,
            composite: pixel("glass_composite_fragment")?,
            params,
            sampler,
            blend: blend_state(device, true)?,
            no_blend: blend_state(device, false)?,
            no_depth,
            textures: None,
            last_used: std::time::Instant::now(),
        })
    }

    fn level(device: &ID3D11Device, size: [u32; 2], format: DXGI_FORMAT, render: bool) -> Result<Level> {
        let size = [size[0].max(1), size[1].max(1)];
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | if render { D3D11_BIND_RENDER_TARGET.0 } else { 0 }) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        let texture: ID3D11Texture2D = texture.context("glass texture")?;
        let mut srv = None;
        unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut srv))? };
        let mut rtv = None;
        if render {
            unsafe { device.CreateRenderTargetView(&texture, None, Some(&mut rtv))? };
        }
        Ok(Level { texture, srv, rtv, size })
    }

    /// RUI-SONORA0: called on frames without glass; gives the textures back once no pane has been
    /// drawn for `GLASS_IDLE_RELEASE`. The next pane makes them again.
    pub(crate) fn idle(&mut self) {
        if self.textures.is_some() && self.last_used.elapsed() >= gpui::GLASS_IDLE_RELEASE {
            self.textures = None;
        }
    }

    fn ensure_textures(&mut self, device: &ID3D11Device, frame_size: [u32; 2], format: DXGI_FORMAT) -> Result<()> {
        // RUI-SONORA0: made in steps of 256 px (`glass_texture_size`), so a live resize reuses them.
        self.last_used = std::time::Instant::now();
        let frame_size = gpui::glass_texture_size(frame_size);
        if self.textures.as_ref().is_some_and(|t| t.frame_size == frame_size && t.format == format) {
            return Ok(());
        }
        let copy = Self::level(device, frame_size, format, false)?;
        let mut down = Vec::new();
        let mut up = Vec::new();
        for level in 1..=MAX_LEVELS {
            let size = [frame_size[0].div_ceil(1 << level), frame_size[1].div_ceil(1 << level)];
            down.push(Self::level(device, size, format, true)?);
            if level < MAX_LEVELS {
                up.push(Self::level(device, size, format, true)?);
            }
        }
        self.textures = Some(Textures { frame_size, format, copy, down, up });
        Ok(())
    }

    fn write_params(&self, context: &ID3D11DeviceContext, params: &GlassParams) -> Result<()> {
        let buffer = self.params.as_ref().context("glass params")?;
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(params as *const GlassParams as *const u8, mapped.pData as *mut u8, std::mem::size_of::<GlassParams>());
            context.Unmap(buffer, 0);
        }
        Ok(())
    }

    fn bind_common(&self, context: &ID3D11DeviceContext) {
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            context.VSSetConstantBuffers(2, Some(slice::from_ref(&self.params)));
            context.PSSetConstantBuffers(2, Some(slice::from_ref(&self.params)));
            context.PSSetSamplers(1, Some(slice::from_ref(&self.sampler)));
        }
    }

    /// Copies and blurs what lies under `glass`, then draws it into the main target, leaving
    /// the main target, viewport and an empty depth buffer bound for the next part of the frame.
    pub(crate) fn draw(&mut self, device: &ID3D11Device, context: &ID3D11DeviceContext, main: &MainTarget, glass: &Glass) -> Result<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { main.frame.GetDesc(&mut desc) };
        let frame_size = [desc.Width, desc.Height];
        self.ensure_textures(device, frame_size, desc.Format)?;
        let mut base = composite_params(glass, frame_size);

        let left = glass.sample_bounds.origin.x.0.floor().max(0.0) as u32;
        let top = glass.sample_bounds.origin.y.0.floor().max(0.0) as u32;
        let right = (glass.sample_bounds.origin.x.0 + glass.sample_bounds.size.width.0).ceil().clamp(0.0, frame_size[0] as f32) as u32;
        let bottom = (glass.sample_bounds.origin.y.0 + glass.sample_bounds.size.height.0).ceil().clamp(0.0, frame_size[1] as f32) as u32;
        let null_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];

        self.bind_common(context);
        let textures = self.textures.as_ref().context("glass textures")?;
        let mut source: &Level = &textures.copy;
        let mut sizes = vec![[0u32; 2]];
        if right > left && bottom > top && desc.SampleDesc.Count == 1 {
            let region = [right - left, bottom - top];
            sizes[0] = region;
            let area = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
            unsafe { context.CopySubresourceRegion(&textures.copy.texture, 0, 0, 0, 0, main.frame, 0, Some(&area)) };

            // RUI-SONORA0: levels and offset from the shared plan (a spread continuous in the radius).
            let (levels, offset) = gpui::glass_blur_plan(glass.blur.0, MAX_LEVELS);
            let mut valid = region;
            unsafe {
                context.OMSetBlendState(&self.no_blend, None, 0xFFFF_FFFF);
                context.OMSetDepthStencilState(&self.no_depth, 0);
                context.PSSetShader(&self.down, None);
            }
            for level in 0..levels {
                let target = &textures.down[level];
                let dst = [valid[0].div_ceil(2).max(1), valid[1].div_ceil(2).max(1)];
                self.blur_pass(context, source, target, valid, dst, offset)?;
                valid = dst;
                sizes.push(dst);
                source = target;
            }
            let mut final_level = levels;
            if levels > 1 {
                unsafe { context.PSSetShader(&self.up, None) };
                for level in (1..levels).rev() {
                    let target = &textures.up[level - 1];
                    self.blur_pass(context, source, target, sizes[level + 1], sizes[level], offset)?;
                    source = target;
                }
                final_level = 1;
            }
            base.src_size = [source.size[0] as f32, source.size[1] as f32];
            base.scale = (1u32 << final_level) as f32;
            base.region = [left as f32, top as f32, sizes[final_level][0] as f32, sizes[final_level][1] as f32];
        } else {
            base.flags[1] = 1.0;
            base.src_size = [1.0, 1.0];
        }

        // Back to the frame: its target, its viewport, and an empty depth buffer for what follows.
        unsafe {
            context.PSSetShaderResources(4, Some(&null_srv));
            context.OMSetRenderTargets(Some(slice::from_ref(main.rtv)), main.dsv);
            context.RSSetViewports(Some(slice::from_ref(main.viewport)));
            if let Some(dsv) = main.dsv {
                context.ClearDepthStencilView(dsv, D3D11_CLEAR_DEPTH.0 as u32, 0.0, 0);
            }
            context.OMSetBlendState(&self.blend, None, 0xFFFF_FFFF);
            context.OMSetDepthStencilState(&self.no_depth, 0);
            context.PSSetShader(&self.composite, None);
        }
        self.write_params(context, &base)?;
        unsafe {
            context.PSSetShaderResources(4, Some(slice::from_ref(&source.srv)));
            context.Draw(4, 0);
            context.PSSetShaderResources(4, Some(&null_srv));
        }
        Ok(())
    }

    fn blur_pass(&self, context: &ID3D11DeviceContext, source: &Level, target: &Level, src_valid: [u32; 2], dst: [u32; 2], offset: f32) -> Result<()> {
        let null_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];
        self.write_params(
            context,
            &GlassParams {
                src_size: [source.size[0] as f32, source.size[1] as f32],
                src_valid: [src_valid[0] as f32, src_valid[1] as f32],
                target_size: [target.size[0] as f32, target.size[1] as f32],
                offset,
                rect: [0.0, 0.0, dst[0] as f32, dst[1] as f32],
                ..Default::default()
            },
        )?;
        let viewport = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: target.size[0] as f32, Height: target.size[1] as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        unsafe {
            context.PSSetShaderResources(4, Some(&null_srv));
            context.OMSetRenderTargets(Some(slice::from_ref(&target.rtv)), None);
            context.RSSetViewports(Some(slice::from_ref(&viewport)));
            context.PSSetShaderResources(4, Some(slice::from_ref(&source.srv)));
            context.Draw(4, 0);
        }
        Ok(())
    }
}

fn rgba(color: Rgba) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

fn composite_params(glass: &Glass, frame_size: [u32; 2]) -> GlassParams {
    let area = glass.bounds.intersect(&glass.content_mask.bounds);
    let b = |bounds: gpui::Bounds<gpui::ScaledPixels>| [bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0];
    let has_second = glass.shapes[1].size.width.0 > 0.0 && glass.shapes[1].size.height.0 > 0.0;
    GlassParams {
        target_size: [frame_size[0] as f32, frame_size[1] as f32],
        rect: b(area),
        shape_a: b(glass.shapes[0]),
        shape_b: b(glass.shapes[1]),
        shape: [glass.radii[0].0, glass.radii[1].0, glass.blend.0, if has_second { 1.0 } else { 0.0 }],
        tint: rgba(glass.tint.to_rgb()),
        fallback: rgba(glass.fallback.to_rgb()),
        lens: [glass.refraction.0, glass.bevel.0, glass.saturation, glass.rim],
        light: [glass.light.x.0, glass.light.y.0, glass.light_strength, glass.specular],
        flags: [0.0, 0.0, glass.opacity, glass.scale_factor],
        shadow: [glass.shadow, glass.corner_smoothing, 0.0, 0.0],
        scale: 1.0,
        ..Default::default()
    }
}
