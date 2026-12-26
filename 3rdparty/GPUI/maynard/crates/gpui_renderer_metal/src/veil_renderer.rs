//! maynard: draws a scene's veil (`gpui::PaintVeil`). What lies beneath it is drawn into a picture of its own, since a
//! window's drawable cannot be read; the window's pass then starts with that picture, softened, and draws the rest
//! over it.

use anyhow::{Context as _, Result};
use gpui::{DevicePixels, PaintVeil, Size, VeilClearing, VeilValues};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCompareFunction, MTLDepthStencilDescriptor,
    MTLDepthStencilState, MTLDevice, MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};
use std::ptr::NonNull;

/// The buffer slots of `veil.metal`, after the ones the window's own shaders share.
#[repr(C)]
enum VeilInputIndex {
    Values = 2,
    Clearings = 3,
}

/// The texture slots of `veil.metal`.
#[repr(C)]
enum VeilTextureIndex {
    Beneath = 0,
    Smeared = 1,
}

/// Metal copies no more than 4 KiB of values into a command.
const CLEARINGS_AT_ONCE: usize = 4096 / size_of::<VeilClearing>();

pub(crate) struct VeilRenderer {
    smear: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    veil: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    clearing: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    any_depth: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    /// Kept while frames have a veil.
    pictures: Option<Pictures>,
}

/// The pictures of a window's size.
struct Pictures {
    size: Size<DevicePixels>,
    /// What lies beneath the veil.
    beneath: Retained<ProtocolObject<dyn MTLTexture>>,
    /// The same smeared to the sides.
    smeared: Retained<ProtocolObject<dyn MTLTexture>>,
}

impl VeilRenderer {
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        library: &ProtocolObject<dyn MTLLibrary>,
    ) -> Result<Self> {
        // The shaders say what each pixel becomes, so nothing is blended.
        let pipeline = |label: &str, vertex: &str, fragment: &str, depths| {
            let function = |name: &str| {
                library
                    .newFunctionWithName(&NSString::from_str(name))
                    .with_context(|| format!("locating shader function {name}"))
            };
            let descriptor = MTLRenderPipelineDescriptor::new();
            descriptor.setLabel(Some(&NSString::from_str(label)));
            descriptor.setVertexFunction(Some(&*function(vertex)?));
            descriptor.setFragmentFunction(Some(&*function(fragment)?));
            // SAFETY: Index zero is within the pipeline's color attachment array.
            let target = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            target.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            descriptor.setDepthAttachmentPixelFormat(depths);
            device
                .newRenderPipelineStateWithDescriptor_error(&descriptor)
                .with_context(|| format!("creating {label} render pipeline"))
        };
        let depths = MTLDepthStencilDescriptor::new();
        depths.setDepthCompareFunction(MTLCompareFunction::Always);
        depths.setDepthWriteEnabled(false);
        Ok(Self {
            smear: pipeline(
                "veil_smear",
                "veil_vertex",
                "veil_smear_fragment",
                MTLPixelFormat::Invalid,
            )?,
            veil: pipeline(
                "veil",
                "veil_vertex",
                "veil_fragment",
                MTLPixelFormat::Depth32Float,
            )?,
            clearing: pipeline(
                "veil_clearing",
                "veil_clearing_vertex",
                "veil_clearing_fragment",
                MTLPixelFormat::Depth32Float,
            )?,
            any_depth: device
                .newDepthStencilStateWithDescriptor(&depths)
                .context("creating the depth state of veils")?,
            pictures: None,
        })
    }

    /// What the frame's elements beneath the veil are to be drawn into.
    pub(crate) fn picture_beneath(
        &mut self,
        device: &ProtocolObject<dyn MTLDevice>,
        size: Size<DevicePixels>,
    ) -> Result<Retained<ProtocolObject<dyn MTLTexture>>> {
        if let Some(pictures) = self.pictures.as_ref().filter(|kept| kept.size == size) {
            return Ok(pictures.beneath.clone());
        }
        let descriptor = MTLTextureDescriptor::new();
        // SAFETY: The size is that of an existing render target, which the device supports.
        unsafe {
            descriptor.setWidth(size.width.0 as usize);
            descriptor.setHeight(size.height.0 as usize);
        }
        descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        descriptor.setStorageMode(MTLStorageMode::Private);
        let picture = || {
            device
                .newTextureWithDescriptor(&descriptor)
                .context("allocating a picture for a veil")
        };
        let pictures = Pictures {
            size,
            beneath: picture()?,
            smeared: picture()?,
        };
        Ok(self.pictures.insert(pictures).beneath.clone())
    }

    /// The last frame had no veil: its pictures are as large as the window.
    pub(crate) fn drop_pictures(&mut self) {
        self.pictures = None;
    }

    /// Smears the picture beneath `veil`, which was drawn by then, to the sides.
    pub(crate) fn smear(
        &self,
        veil: &PaintVeil,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        let pictures = self.pictures.as_ref().context("missing veil pictures")?;
        let descriptor = MTLRenderPassDescriptor::new();
        // SAFETY: Index zero is within the render pass's color attachment array.
        let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(&pictures.smeared));
        attachment.setLoadAction(MTLLoadAction::DontCare);
        attachment.setStoreAction(MTLStoreAction::Store);
        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&descriptor)
            .context("creating a pass for a veil")?;
        encoder.setRenderPipelineState(&self.smear);
        set_values(&encoder, &veil.values(pictures.size));
        // SAFETY: Metal retains the texture, and the vertex shader makes up the four corners.
        unsafe {
            encoder.setFragmentTexture_atIndex(
                Some(&pictures.beneath),
                VeilTextureIndex::Beneath as usize,
            );
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        encoder.endEncoding();
        Ok(())
    }

    /// Fills the window, whose pass `encoder` writes, with the picture beneath `veil` as it shows through it.
    pub(crate) fn lay_into_window(
        &self,
        veil: &PaintVeil,
        encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    ) {
        let Some(pictures) = &self.pictures else {
            return;
        };
        encoder.setRenderPipelineState(&self.veil);
        encoder.setDepthStencilState(Some(&self.any_depth));
        set_values(encoder, &veil.values(pictures.size));
        // SAFETY: Metal retains the textures, and the vertex shader makes up the four corners.
        unsafe {
            encoder.setFragmentTexture_atIndex(
                Some(&pictures.beneath),
                VeilTextureIndex::Beneath as usize,
            );
            encoder.setFragmentTexture_atIndex(
                Some(&pictures.smeared),
                VeilTextureIndex::Smeared as usize,
            );
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        let clearings = veil.clearings();
        if clearings.is_empty() {
            return;
        }
        encoder.setRenderPipelineState(&self.clearing);
        for clearings in clearings.chunks(CLEARINGS_AT_ONCE) {
            // SAFETY: Metal copies the records, which match the shader's `VeilClearing`, during the call, and as many
            // instances are drawn as there are records.
            unsafe {
                encoder.setVertexBytes_length_atIndex(
                    NonNull::from(clearings).cast(),
                    size_of_val(clearings),
                    VeilInputIndex::Clearings as usize,
                );
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                    clearings.len(),
                );
            }
        }
    }
}

fn set_values(encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, values: &VeilValues) {
    let (bytes, slot) = (
        NonNull::from(values).cast(),
        VeilInputIndex::Values as usize,
    );
    // SAFETY: Metal copies the values, which match the shaders' `Veil`, during the calls.
    unsafe {
        encoder.setVertexBytes_length_atIndex(bytes, size_of::<VeilValues>(), slot);
        encoder.setFragmentBytes_length_atIndex(bytes, size_of::<VeilValues>(), slot);
    }
}
