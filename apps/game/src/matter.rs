//! What things are made of. Each material has a small texture that repeats, computed once the
//! first screen is there.

mod noise;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::{iter, mem};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::engine;
pub(crate) use noise::billow;
use noise::{cells, fbm};

/// In pixels.
const SIDE: usize = 1024;

/// The number of each is its layer in the texture. [`Matter::Bulb`] shines and has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Matter {
    Wood,
    Felt,
    Lacquer,
    Ceramic,
    Sugar,
    Card,
    Bread,
    Peel,
    Metal,
    Rubber,
    Plaster,
    Plastic,
    Bulb,
}

/// A point of a surface.
struct Grain {
    /// In metres.
    height: f32,
    /// What the colour is multiplied by, from 0 to 2.
    tone: f32,
    roughness: f32,
}

impl Matter {
    pub(crate) const GRAINED: [Self; 12] = [
        Self::Wood,
        Self::Felt,
        Self::Lacquer,
        Self::Ceramic,
        Self::Sugar,
        Self::Card,
        Self::Bread,
        Self::Peel,
        Self::Metal,
        Self::Rubber,
        Self::Plaster,
        Self::Plastic,
    ];

    /// The side of its texture, in metres.
    pub fn metres(self) -> f32 {
        match self {
            Self::Wood | Self::Ceramic | Self::Bread | Self::Plaster => 4.0,
            Self::Felt => 3.0,
            _ => 2.0,
        }
    }

    /// The materials of `spikes/art/scene.py`, in two dimensions. The fibres follow the second one.
    fn grain(self, at: Vec2) -> Grain {
        let mut grain = Grain {
            height: 0.0,
            tone: 1.0,
            roughness: 0.5,
        };
        match self {
            Self::Wood => {
                let bent = at + Vec2::X * 0.06 * (fbm(at, (3, 2), 2, 11) - 0.5);
                let rings = fbm(bent, (10, 1), 5, 1);
                let pores = fbm(at, (150, 6), 2, 2);
                grain.tone =
                    remap(rings, 0.3, 0.7, 0.72, 1.18) * remap(pores, 0.35, 0.65, 0.86, 1.06);
                grain.height = 0.006 * pores;
                grain.roughness = remap(pores, 0.3, 0.7, 0.62, 0.42);
            }
            Self::Felt => {
                let tufts = fbm(at, (165, 165), 2, 3);
                let fibres = fbm(at, (90, 24), 2, 4) + fbm(at, (24, 90), 2, 5);
                let patches = fbm(at, (3, 3), 3, 6);
                grain.tone =
                    remap(patches, 0.3, 0.7, 0.93, 1.07) * remap(tufts, 0.3, 0.7, 0.8, 1.2);
                grain.height = 0.008 * tufts + 0.006 * fibres;
                grain.roughness = 0.95;
            }
            Self::Lacquer => {
                let brushed = fbm(at, (44, 6), 3, 7);
                grain.tone = remap(brushed, 0.3, 0.7, 0.94, 1.05);
                grain.height = 0.003 * brushed;
                grain.roughness = remap(fbm(at, (6, 6), 4, 8), 0.35, 0.65, 0.28, 0.46);
            }
            Self::Ceramic => {
                let bent = at + Vec2::splat(0.1 * (fbm(at, (3, 3), 2, 9) - 0.5));
                let [near, next] = cells(at, 13, 10);
                let crackle = remap(next - near, 0.0, 0.02, 0.9, 1.0);
                grain.tone = remap(fbm(bent, (2, 2), 3, 12), 0.3, 0.7, 0.9, 1.06) * crackle;
                grain.height = 0.04 * fbm(at, (4, 4), 2, 13);
                grain.roughness = 0.16;
            }
            Self::Sugar => {
                let [near, _] = cells(at, 52, 14);
                grain.tone = remap(near, 0.0, 0.8, 1.05, 0.84);
                grain.height = -0.016 * near;
                grain.roughness = 0.55;
            }
            Self::Card => {
                let flutes = fbm(at, (52, 2), 3, 15);
                grain.tone = remap(flutes, 0.3, 0.7, 0.95, 1.04);
                grain.height = 0.005 * flutes;
                grain.roughness = 0.85;
            }
            Self::Bread => {
                let holes = fbm(at, (16, 20), 4, 16);
                let crumbs = fbm(at, (90, 90), 3, 23);
                grain.tone =
                    remap(holes, 0.34, 0.56, 0.9, 1.03) * remap(crumbs, 0.3, 0.7, 0.96, 1.03);
                grain.height = remap(holes, 0.34, 0.54, 0.0, 0.014) + 0.004 * crumbs;
                grain.roughness = 0.9;
            }
            Self::Peel => {
                let dimples = fbm(at, (26, 26), 2, 17);
                grain.tone = remap(fbm(at, (3, 3), 3, 24), 0.3, 0.7, 0.95, 1.04);
                grain.height = 0.012 * dimples;
                grain.roughness = remap(dimples, 0.3, 0.7, 0.46, 0.36);
            }
            Self::Metal => {
                let brushed = fbm(at, (4, 120), 3, 18);
                grain.height = 0.0008 * brushed;
                grain.roughness = remap(brushed, 0.3, 0.7, 0.24, 0.42);
            }
            Self::Rubber => {
                grain.tone = remap(fbm(at, (12, 12), 5, 19), 0.3, 0.7, 0.7, 1.5);
                grain.height = 0.006 * fbm(at, (60, 60), 3, 20);
                grain.roughness = 0.8;
            }
            Self::Plaster => {
                let ridges = (2.0 * fbm(at, (20, 20), 5, 21) - 1.0).abs();
                grain.tone = remap(ridges, 0.0, 0.5, 1.03, 0.94);
                grain.height = -0.03 * ridges;
                grain.roughness = 0.9;
            }
            Self::Plastic => {
                grain.height = 0.003 * fbm(at, (70, 70), 1, 22);
                grain.roughness = 0.45;
            }
            Self::Bulb => {}
        }
        grain
    }

    /// The pixels of its texture, then of each smaller copy.
    pub(crate) fn layer(self, side: usize) -> Vec<u8> {
        bake(side, self.metres(), |at| self.grain(at))
    }
}

/// The pixels of a layer, then of each smaller copy.
fn bake(side: usize, metres: f32, grain: impl Fn(Vec2) -> Grain + Sync) -> Vec<u8> {
    let grains = square(side, |x, y| {
        grain(Vec2::new(x as f32, y as f32) / side as f32)
    });
    let height = |x: usize, y: usize| grains[y % side * side + x % side].height;
    let pace = 2.0 * metres / side as f32;
    let mut texels = square(side, |x, y| {
        let grain = &grains[y * side + x];
        let across = height(x + 1, y) - height(x + side - 1, y);
        let along = height(x, y + 1) - height(x, y + side - 1);
        let slope = Vec2::new(across, along) / pace;
        Texel {
            slope: slope.clamp(Vec2::NEG_ONE, Vec2::ONE),
            steepness: slope.length_squared(),
            roughness: grain.roughness,
            tone: grain.tone,
        }
    });
    let mut pixels = Vec::with_capacity(side * side * 4 * 4 / 3 + 4);
    let mut side = side;
    loop {
        pixels.extend(square(side, |x, y| texels[y * side + x].pixel()).as_flattened());
        if side == 1 {
            return pixels;
        }
        let wide = side;
        side /= 2;
        texels = square(side, |x, y| {
            let first = 2 * (y * wide + x);
            Texel::mean([first, first + 1, first + wide, first + wide + 1].map(|n| texels[n]))
        });
    }
}

/// Every place of a square, row after row, shared between all the cores but one. That one
/// is left to the menu.
fn square<T: Send>(side: usize, place: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    /// A thread costs more than it saves below this.
    const FEWEST: usize = 64;
    let threads = thread::available_parallelism().map_or(1, |cores| cores.get() - 1);
    let share = side.div_ceil(threads.max(1)).max(FEWEST);
    let place = &place;
    let rows = |from: usize| {
        let rows = from..(from + share).min(side);
        rows.flat_map(|y| (0..side).map(move |x| place(x, y)))
            .collect::<Vec<_>>()
    };
    if side <= share {
        return rows(0);
    }
    thread::scope(|scope| {
        let work: Vec<_> = (0..side)
            .step_by(share)
            .map(|from| scope.spawn(move || rows(from)))
            .collect();
        let done = work.into_iter().filter_map(|work| work.join().ok());
        done.flatten().collect()
    })
}

fn remap(value: f32, low: f32, high: f32, to_low: f32, to_high: f32) -> f32 {
    to_low + ((value - low) / (high - low)).clamp(0.0, 1.0) * (to_high - to_low)
}

#[derive(Clone, Copy)]
struct Texel {
    slope: Vec2,
    /// The mean of the squares of the slopes it stands for.
    steepness: f32,
    roughness: f32,
    tone: f32,
}

impl Texel {
    fn mean(of: [Self; 4]) -> Self {
        let mean = |part: fn(&Self) -> f32| of.iter().map(part).sum::<f32>() / 4.0;
        Self {
            slope: Vec2::new(mean(|t| t.slope.x), mean(|t| t.slope.y)),
            steepness: mean(|t| t.steepness),
            roughness: mean(|t| t.roughness),
            tone: mean(|t| t.tone),
        }
    }

    /// Slopes too small to be seen from afar make the surface rougher instead.
    fn pixel(&self) -> [u8; 4] {
        let hidden = (self.steepness - self.slope.length_squared()).clamp(0.0, 0.5);
        let roughness = (self.roughness.powi(4) + hidden).min(1.0).sqrt().sqrt();
        let slope = self.slope * 0.5 + 0.5;
        [slope.x, slope.y, roughness, self.tone / 2.0].map(|part| (part * 255.0).round() as u8)
    }
}

pub(crate) fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..default()
    }
}

/// Holds every layer, but nothing yet in them.
fn blank(side: usize) -> Image {
    Image {
        data: None,
        texture_descriptor: TextureDescriptor {
            label: Some("grains"),
            size: Extent3d {
                width: side as u32,
                height: side as u32,
                depth_or_array_layers: Matter::GRAINED.len() as u32,
            },
            mip_level_count: side.ilog2() + 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        },
        texture_view_descriptor: Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        }),
        sampler: ImageSampler::Descriptor(sampler()),
        asset_usage: RenderAssetUsages::RENDER_WORLD,
        ..default()
    }
}

/// A layer, as [`bake`] gives it.
struct Layer {
    rank: u32,
    pixels: Vec<u8>,
}

/// The layers on their way to the graphics card.
#[derive(Resource)]
struct Arrivals {
    image: AssetId<Image>,
    layers: SyncCell<Receiver<Layer>>,
}

/// The textures, computed behind the first screen. Each one goes to the graphics card alone, or
/// that frame would be a long one.
#[derive(Resource)]
pub struct Grains {
    image: Handle<Image>,
    side: usize,
    work: Work,
}

enum Work {
    Later(Sender<Layer>),
    Going(JoinHandle<()>),
    Done,
}

pub fn plugin(app: &mut App) {
    let (sender, layers) = channel();
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(blank(SIDE));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .insert_resource(Arrivals {
                image: image.id(),
                layers: SyncCell::new(layers),
            })
            .add_systems(Render, receive.in_set(RenderSystems::PrepareResources));
    }
    app.insert_resource(Grains {
        image,
        side: SIDE,
        work: Work::Later(sender),
    })
    .add_systems(
        Update,
        (|mut grains: ResMut<Grains>| grains.start())
            .run_if(engine::first_screen_is_drawn.and_then(run_once)),
    );
}

impl Grains {
    pub(crate) fn start(&mut self) {
        let side = self.side;
        self.work = match mem::replace(&mut self.work, Work::Done) {
            Work::Later(sender) => {
                let work = move || {
                    for matter in Matter::GRAINED {
                        // Nobody listens in a game that draws nothing.
                        let _ = sender.send(Layer {
                            rank: matter as u32,
                            pixels: matter.layer(side),
                        });
                    }
                };
                let thread = thread::Builder::new().name("grains".into());
                match thread.spawn(work.clone()) {
                    Ok(work) => Work::Going(work),
                    Err(e) => {
                        warn!("the game waits for the textures: {e}");
                        work();
                        Work::Done
                    }
                }
            }
            work => work,
        };
    }

    /// Whether [`Self::get`] would answer at once.
    pub(crate) fn are_done(&self) -> bool {
        match &self.work {
            Work::Later(_) => false,
            Work::Going(work) => work.is_finished(),
            Work::Done => true,
        }
    }

    /// Waits for the textures if they are still coming.
    pub fn get(&mut self) -> Handle<Image> {
        self.start();
        if let Work::Going(work) = mem::replace(&mut self.work, Work::Done)
            && work.join().is_err()
        {
            error!("some textures are missing");
        }
        self.image.clone()
    }
}

fn receive(
    mut arrivals: ResMut<Arrivals>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
) {
    let Some(image) = images.get(arrivals.image) else {
        return;
    };
    for layer in arrivals.layers.get().try_iter() {
        let mut rest = layer.pixels.as_slice();
        for (level, side) in copies(SIDE).enumerate() {
            let (pixels, smaller) = rest.split_at(4 * side * side);
            rest = smaller;
            let side = side as u32;
            queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &image.texture,
                    mip_level: level as u32,
                    origin: Origin3d {
                        z: layer.rank,
                        ..default()
                    },
                    aspect: TextureAspect::All,
                },
                pixels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * side),
                    rows_per_image: None,
                },
                Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

/// The side of a layer, then of each smaller copy.
fn copies(side: usize) -> impl Iterator<Item = usize> {
    iter::successors(Some(side), |side| (*side > 1).then_some(side / 2))
}

#[cfg(test)]
impl Grains {
    /// Those of a game that has nothing left to compute.
    pub(crate) fn done(image: Handle<Image>) -> Self {
        Self {
            image,
            side: 1,
            work: Work::Done,
        }
    }

    /// Those of a game whose first screen is not there yet.
    pub(crate) fn later() -> Self {
        Self {
            work: Work::Later(channel().0),
            ..Self::done(Handle::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use bevy::render::render_resource::{
        BufferDescriptor, BufferUsages, CommandEncoderDescriptor, MapMode, PollType,
        TexelCopyBufferInfo,
    };
    use bevy::render::renderer::RenderDevice;

    use super::*;
    use crate::direct::tests::unseen;

    #[test]
    fn who_needs_the_textures_waits_for_all_of_them() {
        let (sender, layers) = channel();
        let mut grains = Grains {
            image: Handle::default(),
            side: 16,
            work: Work::Later(sender),
        };
        assert!(!grains.are_done(), "nobody asked for them yet");
        for _ in 0..2 {
            grains.get();
            assert!(grains.are_done());
        }
        let ranks: Vec<_> = layers.try_iter().map(|layer| layer.rank).collect();
        assert_eq!(ranks, (0..12).collect::<Vec<_>>());
    }

    #[test]
    fn a_layer_reaches_its_place_on_the_graphics_card() {
        const RANK: u32 = 3;
        let mut app = App::new();
        app.add_plugins((unseen(engine::plugins()), plugin));
        app.finish();
        app.cleanup();
        let world = app.world_mut();
        let grains = world.resource::<Grains>();
        let image = grains.image.id();
        let Work::Later(sender) = &grains.work else {
            panic!("the textures do not wait for the first screen");
        };
        let mark = |level: usize, n: usize| (n % 251) as u8 ^ level as u8;
        let pixels = copies(SIDE)
            .enumerate()
            .flat_map(|(level, side)| (0..4 * side * side).map(move |n| mark(level, n)));
        let layer = Layer {
            rank: RANK,
            pixels: pixels.collect(),
        };
        sender.send(layer).unwrap();
        let mut images = world.resource_mut::<Assets<Image>>();
        let mut texture = images.get_mut(image).unwrap();
        texture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        drop(texture);
        app.update();

        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let images = world.resource::<RenderAssets<GpuImage>>();
        let texture = &images.get(image).unwrap().texture;
        for (level, side) in copies(SIDE).enumerate() {
            let wide = (4 * side).next_multiple_of(256);
            let size = Extent3d {
                width: side as u32,
                height: side as u32,
                depth_or_array_layers: 2,
            };
            let buffer = device.create_buffer(&BufferDescriptor {
                label: None,
                size: (2 * wide * side) as u64,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
            commands.copy_texture_to_buffer(
                TexelCopyTextureInfo {
                    texture,
                    mip_level: level as u32,
                    origin: Origin3d {
                        x: 0,
                        y: 0,
                        z: RANK,
                    },
                    aspect: TextureAspect::All,
                },
                TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(wide as u32),
                        rows_per_image: Some(side as u32),
                    },
                },
                size,
            );
            world.resource::<RenderQueue>().submit([commands.finish()]);
            buffer
                .slice(..)
                .map_async(MapMode::Read, |read| read.unwrap());
            device.poll(PollType::wait_indefinitely()).unwrap();
            let read = buffer.slice(..).get_mapped_range().unwrap();
            let (there, next) = read.split_at(wide * side);
            for (y, row) in there.chunks(wide).enumerate() {
                let sent = (0..4 * side).map(|x| mark(level, y * 4 * side + x));
                assert!(row[..4 * side].iter().copied().eq(sent), "{level} {y}");
            }
            assert!(next.iter().all(|byte| *byte == 0), "{level}");
        }
    }

    #[test]
    fn each_material_has_its_own_layer_and_its_smaller_copies() {
        for (n, matter) in Matter::GRAINED.into_iter().enumerate() {
            assert_eq!(matter as usize, n);
            let layer = matter.layer(16);
            assert_eq!(layer.len(), (256 + 64 + 16 + 4 + 1) * 4);
        }
        assert_eq!(Matter::Bulb as usize, Matter::GRAINED.len());
    }

    #[test]
    fn the_texture_has_room_for_every_layer_and_its_copies() {
        let image = blank(16);
        let size = image.texture_descriptor.size;
        assert_eq!((size.width, size.height), (16, 16));
        assert_eq!(size.depth_or_array_layers, 12);
        assert_eq!(image.texture_descriptor.mip_level_count, 5);
        assert_eq!(copies(16).collect::<Vec<_>>(), [16, 8, 4, 2, 1]);
        assert_eq!(image.asset_usage, RenderAssetUsages::RENDER_WORLD);
        assert!(image.data.is_none());
        let view = image
            .texture_view_descriptor
            .and_then(|view| view.dimension);
        assert_eq!(view, Some(TextureViewDimension::D2Array));
    }

    #[test]
    fn textures_repeat_and_stay_smooth_from_afar() {
        let ImageSampler::Descriptor(sampler) = blank(1).sampler else {
            panic!("the sampler of the engine does not repeat");
        };
        for mode in [sampler.address_mode_u, sampler.address_mode_v] {
            assert!(matches!(mode, ImageAddressMode::Repeat));
        }
        for filter in [
            sampler.mag_filter,
            sampler.min_filter,
            sampler.mipmap_filter,
        ] {
            assert!(matches!(filter, ImageFilterMode::Linear));
        }
        assert!(sampler.anisotropy_clamp > 1);
    }

    #[test]
    fn slopes_follow_the_relief_in_each_copy() {
        const METRES: f32 = 2.0;
        let relief = |at: Vec2| Grain {
            height: 0.1 * (TAU * at.x).sin() + 0.04 * (TAU * 2.0 * at.y).sin(),
            tone: 0.5 + at.x,
            roughness: 0.4 + 0.4 * at.y,
        };
        let layer = bake(256, METRES, relief);
        let mut rest = layer.as_chunks::<4>().0;
        for side in [256, 128, 64] {
            let (copy, smaller) = rest.split_at(side * side);
            rest = smaller;
            for (n, pixel) in copy.iter().enumerate() {
                let step = Vec2::new((n % side) as f32, (n / side) as f32);
                // A smaller copy stands for the middle of its pixels.
                let at = step / side as f32 + 0.5 / side as f32 - 0.5 / 256.0;
                let across = 0.1 * TAU / METRES * (TAU * at.x).cos();
                let along = 0.04 * TAU * 2.0 / METRES * (TAU * 2.0 * at.y).cos();
                let grain = relief(at);
                let expected = [
                    across * 0.5 + 0.5,
                    along * 0.5 + 0.5,
                    grain.roughness,
                    grain.tone / 2.0,
                ];
                for (found, expected) in pixel.iter().zip(expected) {
                    let gap = f32::from(*found) - expected * 255.0;
                    assert!(gap.abs() < 2.0, "{pixel:?} {expected} at {at} of {side}");
                }
            }
        }
    }

    #[test]
    fn a_smaller_copy_is_the_mean_of_four_pixels() {
        // Sixteen tones that tell which pixels were read.
        let tones = |at: Vec2| Grain {
            height: 0.0,
            tone: (at.x * 4.0 + at.y * 64.0) / 60.0 * 2.0,
            roughness: 0.5,
        };
        let layer = bake(4, 1.0, tones);
        let found: Vec<_> = layer.as_chunks::<4>().0[16..20]
            .iter()
            .map(|pixel| pixel[3])
            .collect();
        let means = [8.5, 10.5, 40.5, 42.5].map(|mean| (mean * 255.0 / 60.0_f32).round() as u8);
        assert_eq!(found, means);
    }

    #[test]
    fn values_move_from_one_range_to_another() {
        let moved = [0.0, 1.0, 1.5, 2.0, 9.0].map(|value| remap(value, 1.0, 2.0, 5.0, 3.0));
        assert_eq!(moved, [5.0, 5.0, 4.0, 3.0, 3.0]);
    }

    #[test]
    fn colours_keep_their_brightness() {
        for matter in Matter::GRAINED {
            let layer = matter.layer(128);
            let tone = f32::from(layer[layer.len() - 1]) / 127.5;
            assert!((0.85..1.15).contains(&tone), "{matter:?} {tone}");
        }
    }

    #[test]
    fn slopes_that_are_too_small_to_see_become_roughness() {
        let bump = |x: f32| Texel {
            slope: Vec2::new(x, 0.0),
            steepness: x * x,
            roughness: 0.2,
            tone: 1.0,
        };
        let [near, .., tone] = bump(0.5).pixel();
        assert_eq!((near, tone), (191, 128));
        let flat = Texel::mean([bump(0.0); 4]).pixel();
        let bumpy = Texel::mean([bump(0.5), bump(-0.5), bump(0.5), bump(-0.5)]).pixel();
        assert_eq!(flat[..2], bumpy[..2]);
        assert_eq!(flat[2], 51);
        assert!(bumpy[2] > 150, "{}", bumpy[2]);
    }
}
