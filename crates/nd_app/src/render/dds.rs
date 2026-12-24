//! [r36-tex] The embedded texture sets (`nd_textures`, `nd_people`) as GPU
//! images.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension, WgpuFeatures};
use bevy::render::renderer::RenderDevice;

/// [r36-tex] A texture set's map as a GPU image: the block-compressed DDS
/// as it is embedded (mips and all), or, on a GPU without BC support,
/// decoded to RGBA8. Repeats, trilinear, 8x anisotropic (as the old
/// procedural textures; 16x cost GPU time over the open ground).
pub(super) fn dds_image(bytes: &[u8], bc: bool) -> Image {
    let dds = nd_textures::parse(bytes).expect("an embedded texture set reads");
    dds_layers(&[dds], bc)
}

/// [r36-tex] Several maps of one size and format as one image (a texture
/// array when there are more than one: the ground's sets).
pub(super) fn dds_layers(layers: &[nd_textures::Dds], bc: bool) -> Image {
    use nd_textures::Format;
    let first = layers[0];
    let format = match (first.format, bc) {
        (Format::Bc1Srgb, true) => TextureFormat::Bc1RgbaUnormSrgb,
        (Format::Bc1, true) => TextureFormat::Bc1RgbaUnorm,
        (Format::Bc5, true) => TextureFormat::Bc5RgUnorm,
        // [r36-trees] The foliage atlas: colour and alpha.
        (Format::Bc3Srgb, true) => TextureFormat::Bc3RgbaUnormSrgb,
        (Format::Bc1Srgb | Format::Bc3Srgb, false) => TextureFormat::Rgba8UnormSrgb,
        (Format::Bc1, false) => TextureFormat::Rgba8Unorm,
        // Two channels, so the normal map is still read as x and y.
        (Format::Bc5, false) => TextureFormat::Rg8Unorm,
    };
    let mut data = Vec::new();
    for d in layers {
        assert!(d.width == first.width && d.height == first.height && d.format == first.format && d.mips == first.mips, "texture array layers differ");
        if bc {
            data.extend_from_slice(d.data);
        } else if d.format == Format::Bc5 {
            data.extend(nd_textures::decode_rgba8(d).chunks(4).flat_map(|p| [p[0], p[1]]));
        } else {
            data.extend(nd_textures::decode_rgba8(d));
        }
    }
    let mut img = Image::default();
    img.data = Some(data);
    img.texture_descriptor.size = Extent3d { width: first.width, height: first.height, depth_or_array_layers: layers.len() as u32 };
    img.texture_descriptor.format = format;
    img.texture_descriptor.mip_level_count = first.mips;
    img.texture_descriptor.dimension = TextureDimension::D2;
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    if layers.len() > 1 {
        img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    }
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    img
}

/// [r36-tex] Whether the GPU reads BC textures (every desktop GPU does).
pub(super) fn bc_supported(device: Option<&RenderDevice>) -> bool {
    device.is_none_or(|d| d.features().contains(WgpuFeatures::TEXTURE_COMPRESSION_BC))
}
