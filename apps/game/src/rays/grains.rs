//! The grain of each material, in the textures of Bevy.

use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use super::Twins;
use crate::matter::{Matter, sampler};

/// In pixels. As sharp as the others.
const SIDE: usize = 1024;

/// What the colour is multiplied by, the slopes and the roughness of a material.
struct Grain {
    matter: Matter,
    images: [Image; 3],
}

#[derive(Resource)]
pub(super) struct Loom(Task<Vec<Grain>>);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, dress.run_if(resource_exists::<Loom>));
}

pub(super) fn start(mut commands: Commands, twins: Res<Twins>, loom: Option<Res<Loom>>) {
    if loom.is_some() || !twins.grains.is_empty() {
        return;
    }
    let work = AsyncComputeTaskPool::get().spawn(async {
        Matter::GRAINED
            .into_iter()
            .map(|matter| Grain {
                matter,
                images: images(&matter.layer(SIDE), matter == Matter::Metal),
            })
            .collect()
    });
    commands.insert_resource(Loom(work));
}

fn images(pixels: &[u8], is_metal: bool) -> [Image; 3] {
    let metallic = if is_metal { 255 } else { 0 };
    let (pixels, _) = pixels.as_chunks::<4>();
    let image = |texel: &dyn Fn([u8; 4]) -> [u8; 4]| {
        let data = pixels.iter().flat_map(|pixel| texel(*pixel)).collect();
        let mut image = Image {
            data: Some(data),
            sampler: ImageSampler::Descriptor(sampler()),
            asset_usage: bevy::asset::RenderAssetUsages::RENDER_WORLD,
            ..default()
        };
        let about = &mut image.texture_descriptor;
        about.size = Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        };
        about.dimension = TextureDimension::D2;
        about.format = TextureFormat::Rgba8Unorm;
        about.mip_level_count = SIDE.ilog2() + 1;
        image
    };
    [
        image(&|[.., tone]| [tone, tone, tone, 255]),
        image(&|[across, along, ..]| {
            let slope = [across, along].map(|part| f32::from(part) / 127.5 - 1.0);
            let normal = Vec3::new(-slope[0], -slope[1], 1.0).normalize() * 0.5 + 0.5;
            let [x, y, z] = normal.to_array().map(|part| (part * 255.0).round() as u8);
            [x, y, z, 255]
        }),
        image(&|[_, _, roughness, _]| [0, roughness, metallic, 255]),
    ]
}

fn dress(
    mut commands: Commands,
    mut loom: ResMut<Loom>,
    mut twins: ResMut<Twins>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(grains) = block_on(poll_once(&mut loom.0)) else {
        return;
    };
    commands.remove_resource::<Loom>();
    for grain in grains {
        let grain_images = grain.images.map(|image| images.add(image));
        twins.grains.insert(grain.matter as u32, grain_images);
    }
    for ((_, matter), material) in &twins.materials {
        if let Some(mut material) = materials.get_mut(material) {
            twins.put_on(*matter, &mut material);
        }
    }
}
