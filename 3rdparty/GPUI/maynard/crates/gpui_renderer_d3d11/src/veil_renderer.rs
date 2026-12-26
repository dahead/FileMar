//! maynard: draws a scene's veil (`gpui::PaintVeil`). When everything beneath it is in the window, the window's picture
//! is copied, and the copy goes back softened.

use crate::directx_renderer::{
    StructuredBuffer, create_constant_buffer, create_depth_stencil_state, create_fragment_shader,
    create_opaque_blend_state, create_vertex_shader,
    shader_resources::{compiled, compiled_shader},
    update_buffer,
};
use anyhow::{Context as _, Result};
use gpui::{DevicePixels, PaintVeil, Size, VeilClearing, VeilValues};
use std::slice;
use windows::Win32::Graphics::{
    Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_COMPARISON_ALWAYS,
        D3D11_DEPTH_WRITE_MASK_ZERO, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11BlendState,
        ID3D11Buffer, ID3D11DepthStencilState, ID3D11DepthStencilView, ID3D11Device,
        ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11ShaderResourceView,
        ID3D11Texture2D, ID3D11VertexShader,
    },
    Dxgi::Common::DXGI_SAMPLE_DESC,
};

/// Where `veil.hlsl` reads its values and what else it needs.
const VALUES_SLOT: u32 = 2;
const BENEATH_SLOT: u32 = 0;
const SMEARED_SLOT: u32 = 4;
const CLEARINGS_SLOT: u32 = 5;

pub(crate) struct VeilRenderer {
    whole_window: ID3D11VertexShader,
    smear: ID3D11PixelShader,
    veil: ID3D11PixelShader,
    clearing_corners: ID3D11VertexShader,
    clearing: ID3D11PixelShader,
    /// The shaders say what each pixel becomes.
    replace: ID3D11BlendState,
    any_depth: ID3D11DepthStencilState,
    values: Option<ID3D11Buffer>,
    clearings: StructuredBuffer<VeilClearing>,
    /// Kept while frames have a veil.
    pictures: Option<Pictures>,
}

/// The pictures of a window's size.
struct Pictures {
    size: Size<DevicePixels>,
    /// What lies beneath the veil.
    beneath: ID3D11Texture2D,
    beneath_read: Option<ID3D11ShaderResourceView>,
    /// The same smeared to the sides.
    smeared_drawn: Option<ID3D11RenderTargetView>,
    smeared_read: Option<ID3D11ShaderResourceView>,
}

/// The window as it is drawn into. Its viewport covers it when a veil is laid.
pub(crate) struct VeiledWindow<'a> {
    pub(crate) picture: &'a ID3D11Texture2D,
    pub(crate) drawn: &'a Option<ID3D11RenderTargetView>,
    pub(crate) depths: Option<&'a ID3D11DepthStencilView>,
}

impl VeilRenderer {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self> {
        let vertex = |bytes: &'static [u8]| create_vertex_shader(device, compiled(bytes)?);
        let fragment = |bytes: &'static [u8]| create_fragment_shader(device, compiled(bytes)?);
        Ok(Self {
            whole_window: vertex(compiled_shader!("veil_vs"))?,
            smear: fragment(compiled_shader!("veil_smear_ps"))?,
            veil: fragment(compiled_shader!("veil_ps"))?,
            clearing_corners: vertex(compiled_shader!("veil_clearing_vs"))?,
            clearing: fragment(compiled_shader!("veil_clearing_ps"))?,
            replace: create_opaque_blend_state(device)?,
            any_depth: create_depth_stencil_state(
                device,
                D3D11_DEPTH_WRITE_MASK_ZERO,
                D3D11_COMPARISON_ALWAYS,
            )?,
            values: create_constant_buffer::<VeilValues>(device)?,
            clearings: StructuredBuffer::new(device, "veil_clearings", 16)?,
            pictures: None,
        })
    }

    /// The last frame had no veil: its pictures are as large as the window.
    pub(crate) fn drop_pictures(&mut self) {
        self.pictures = None;
    }

    /// Lays `veil` over what is in `window`, which stays the target. Its depths are not changed.
    pub(crate) fn lay(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        veil: &PaintVeil,
        window: VeiledWindow<'_>,
    ) -> Result<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` is valid for the duration of the call.
        unsafe { window.picture.GetDesc(&mut desc) };
        let size = Size {
            width: DevicePixels(desc.Width as i32),
            height: DevicePixels(desc.Height as i32),
        };
        let pictures = match self.pictures.take().filter(|kept| kept.size == size) {
            Some(pictures) => pictures,
            None => Pictures::new(device, size, &desc)?,
        };
        let pictures = self.pictures.insert(pictures);

        let values = self.values.as_ref().context("missing veil values")?;
        update_buffer(context, values, &[veil.values(size)])?;
        let clearings = veil.clearings();
        if !clearings.is_empty() {
            self.clearings.write(device, context, &clearings)?;
        }

        let to_read = |slot, view: &Option<ID3D11ShaderResourceView>| {
            // SAFETY: the view belongs to this context's device and is alive.
            unsafe { context.PSSetShaderResources(slot, Some(slice::from_ref(view))) }
        };
        // SAFETY: all objects belong to this context's device and are alive, both textures of the copy have the same
        // size and format, and no texture is read while it is drawn into.
        unsafe {
            context.CopyResource(&pictures.beneath, window.picture);

            context.VSSetConstantBuffers(VALUES_SLOT, Some(slice::from_ref(&self.values)));
            context.PSSetConstantBuffers(VALUES_SLOT, Some(slice::from_ref(&self.values)));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.OMSetBlendState(&self.replace, None, u32::MAX);
            context.OMSetDepthStencilState(&self.any_depth, 0);
            context.VSSetShader(&self.whole_window, None);

            context.OMSetRenderTargets(Some(slice::from_ref(&pictures.smeared_drawn)), None);
            to_read(BENEATH_SLOT, &pictures.beneath_read);
            context.PSSetShader(&self.smear, None);
            context.Draw(4, 0);

            context.OMSetRenderTargets(Some(slice::from_ref(window.drawn)), window.depths);
            to_read(SMEARED_SLOT, &pictures.smeared_read);
            context.PSSetShader(&self.veil, None);
            context.Draw(4, 0);

            if !clearings.is_empty() {
                context.VSSetShaderResources(
                    CLEARINGS_SLOT,
                    Some(slice::from_ref(&self.clearings.view)),
                );
                context.VSSetShader(&self.clearing_corners, None);
                context.PSSetShader(&self.clearing, None);
                context.DrawInstanced(4, clearings.len() as u32, 0, 0);
                context.VSSetShaderResources(CLEARINGS_SLOT, Some(&[None]));
            }
        }
        to_read(BENEATH_SLOT, &None);
        to_read(SMEARED_SLOT, &None);
        Ok(())
    }
}

impl Pictures {
    /// Pictures like the window's, which `window` describes.
    fn new(
        device: &ID3D11Device,
        size: Size<DevicePixels>,
        window: &D3D11_TEXTURE2D_DESC,
    ) -> Result<Self> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: window.Width,
            Height: window.Height,
            MipLevels: 1,
            ArraySize: 1,
            Format: window.Format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let picture = || -> Result<(ID3D11Texture2D, Option<ID3D11ShaderResourceView>)> {
            let (mut texture, mut view) = (None, None);
            // SAFETY: `desc`, `texture` and `view` are valid for the duration of the calls.
            unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
            let texture: ID3D11Texture2D = texture.context("creating a picture for a veil")?;
            // SAFETY: as above, and the texture belongs to this device.
            unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view))? };
            Ok((texture, view))
        };
        let (beneath, beneath_read) = picture()?;
        let (smeared, smeared_read) = picture()?;
        let mut smeared_drawn = None;
        // SAFETY: the texture belongs to this device, and `smeared_drawn` is valid during the call.
        unsafe { device.CreateRenderTargetView(&smeared, None, Some(&mut smeared_drawn))? };
        Ok(Self {
            size,
            beneath,
            beneath_read,
            smeared_drawn,
            smeared_read,
        })
    }
}
