//! Smoke, sparks, lightning, bubbles and flames. Each one is a square turned to the camera, whose shader follows a ray through
//! a puff of smoke or a flame, or draws a spark as long as it is fast, or the skin of a bubble. They all share one material, so that the
//! graphics card draws them together.

use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, RenderLayers};
use bevy::ecs::system::SystemParamItem;
use bevy::ecs::system::lifetimeless::SRes;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_3d, texture_depth_2d, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    AsBindGroup, AsBindGroupError, BindGroupBuilder, BindGroupLayout, BindGroupLayoutEntries,
    BindGroupLayoutEntry, Extent3d, RenderPipelineDescriptor, SamplerBindingType, ShaderStages,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat, TextureSampleType,
    TextureViewDimension, UnpreparedBindingResource,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::shader::ShaderRef;
use sim::KartId;

use crate::matter::billow;
use crate::rays;
use crate::settings::Look;

pub(crate) fn plugin(app: &mut App) {
    embedded_asset!(app, "particles.wesl");
    app.add_plugins(MaterialPlugin::<Particles>::default());
}

/// How hot what burns is, from the charge of a drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heat {
    White,
    Blue,
    Orange,
}

/// What a particle is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Paint {
    /// Gets the light of its kart.
    Smoke(KartId),
    /// Around its kart.
    Bubble(KartId),
    /// A thin streak.
    Spark(Heat),
    /// Lightning, from one end of the square to the other.
    Bolt(Heat),
    /// A light with rays, where the wheel burns.
    Glow(Heat),
    /// Along the second axis of the square, from its middle. Its age goes round.
    Flame,
}

/// All that the shader knows of a particle beside its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Traits {
    pub(crate) paint: Paint,
    /// From 0 to 1.
    pub(crate) age: f32,
    /// Tells it apart from the others.
    pub(crate) seed: u8,
}

impl From<Traits> for MeshTag {
    /// As particles.wesl reads it.
    fn from(traits: Traits) -> Self {
        let (paint, more) = match traits.paint {
            Paint::Smoke(kart) => (0, kart.index() as u32),
            Paint::Bubble(kart) => (1, kart.index() as u32),
            Paint::Spark(heat) => (2, heat as u32),
            Paint::Bolt(heat) => (3, heat as u32),
            Paint::Glow(heat) => (4, heat as u32),
            Paint::Flame => (5, 0),
        };
        let age = (traits.age.clamp(0.0, 1.0) * 255.0).round() as u32;
        Self::new(more << 19 | paint << 16 | u32::from(traits.seed) << 8 | age)
    }
}

/// Lit by the light of the race that [`crate::sunlight::Shadows`] keeps.
#[derive(Asset, Clone, TypePath)]
pub(crate) struct Particles {
    pub(crate) look: Look,
    pub(crate) sun: Handle<ShaderBuffer>,
    pub(crate) scenery_map: Handle<Image>,
    /// Made by [`billows`].
    pub(crate) billows: Handle<Image>,
}

/// By hand for the same reason as [`crate::sunlight::Toy`].
impl AsBindGroup for Particles {
    type Data = Look;
    type Param = (
        SRes<RenderAssets<GpuShaderBuffer>>,
        SRes<RenderAssets<GpuImage>>,
    );

    fn label() -> &'static str {
        "particles"
    }

    fn bind_group_data(&self) -> Look {
        self.look
    }

    fn build_bind_group(
        &self,
        _: &BindGroupLayout,
        _: &RenderDevice,
        (buffers, images): &mut SystemParamItem<'_, '_, Self::Param>,
        _: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        let (Some(_), Some(scenery), Some(billows)) = (
            buffers.get(&self.sun),
            images.get(&self.scenery_map),
            images.get(&self.billows),
        ) else {
            return Err(AsBindGroupError::RetryNextUpdate);
        };
        let picture = |shape, image: &GpuImage| {
            UnpreparedBindingResource::TextureView(shape, image.texture_view.clone())
        };
        let sampler = |kind, image: &GpuImage| {
            UnpreparedBindingResource::Sampler(kind, image.sampler.clone())
        };
        output.extend([
            (0, UnpreparedBindingResource::ShaderBuffer(self.sun.clone())),
            (1, picture(TextureViewDimension::D2, scenery)),
            (2, sampler(SamplerBindingType::Comparison, scenery)),
            (3, picture(TextureViewDimension::D3, billows)),
            (4, sampler(SamplerBindingType::Filtering, billows)),
        ]);
        Ok(())
    }

    fn bind_group_layout_entries(_: &RenderDevice, _: bool) -> Vec<BindGroupLayoutEntry> {
        BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (
                uniform_buffer_sized(false, None),
                texture_depth_2d(),
                sampler(SamplerBindingType::Comparison),
                texture_3d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        )
        .to_vec()
    }
}

impl Material for Particles {
    fn vertex_shader() -> ShaderRef {
        "embedded://game/particles.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://game/particles.wesl".into()
    }

    /// Smoke covers what is behind, sparks add to it, and one pipeline does both.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let look = match key.bind_group_data {
            Look::Workshop => None,
            Look::Night => Some("NIGHT"),
            Look::Flat => Some("FLAT"),
        };
        if let Some(look) = look {
            descriptor.vertex.shader_defs.push(look.into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push(look.into());
            }
        }
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// What each particle is drawn on.
pub(crate) fn square() -> Mesh {
    Rectangle::from_length(2.0).into()
}

/// The square turns to the camera, so that it takes as much room in each direction.
pub(crate) fn drawn(square: Handle<Mesh>, paint: Handle<Particles>) -> impl Bundle {
    (
        Mesh3d(square),
        MeshMaterial3d(paint),
        Aabb::from_min_max(Vec3::NEG_ONE, Vec3::ONE),
        NoAutoAabb,
        MeshTag::default(),
        // With rays too, which leave it to the usual way to draw.
        RenderLayers::from_layers(&[0, rays::LAYER]),
    )
}

/// Noise that repeats in the three directions, for the shape of the smoke.
pub(crate) fn billows() -> Image {
    const SIDE: u32 = 32;
    let at = |n: u32| UVec3::new(n % SIDE, n / SIDE % SIDE, n / SIDE / SIDE);
    let data = (0..SIDE.pow(3))
        .map(|n| (billow(at(n).as_vec3() / SIDE as f32) * 255.0) as u8)
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: SIDE,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_holds_all_that_the_shader_reads() {
        let tag = |paint| {
            let (age, seed) = (2.0, 0x5a);
            MeshTag::from(Traits { paint, age, seed }).value
        };
        let grid = sim::GridSize::new(10).unwrap();
        let last = grid.karts().last().unwrap();
        assert_eq!(tag(Paint::Smoke(last)), 9 << 19 | 0x5a << 8 | 255);
        assert_eq!(
            tag(Paint::Glow(Heat::Orange)),
            2 << 19 | 4 << 16 | 0x5a << 8 | 255
        );
    }
}
