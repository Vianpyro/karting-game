//! The map of a track, seen from above.

use bevy::asset::RenderAssetUsages;
use bevy::math::{Vec3Swizzles, ivec2, vec2, vec3};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use track::{Sample, Spot, Track};

use crate::paint::{INK, PAPER};

/// Pixels of the longest side.
const SIDE: f32 = 512.0;
/// Half the width of a road, the same everywhere so that narrow ones can be read.
const ROAD: f32 = 9.0;
const OUTLINE: f32 = 6.0;
const LINE: f32 = 3.0;
const MARGIN: f32 = ROAD + OUTLINE + 2.0;

/// From the ground, in metres, to the picture. North is up, whatever the direction of a kart.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chart {
    corner: Vec2,
    /// Pixels in a metre.
    scale: f32,
    /// In pixels.
    size: Vec2,
}

/// The map of the prepared race.
#[derive(Resource)]
pub(crate) struct Map {
    pub(crate) chart: Chart,
    pub(crate) picture: Handle<Image>,
}

/// The roads that players are told about.
fn announced(track: &Track) -> impl Iterator<Item = &[Sample]> {
    let forks = track.openings().zip(track.forks());
    let forks = forks.filter(|((way, _), _)| !track.is_hidden(*way));
    std::iter::once(track.samples()).chain(forks.map(|(_, road)| road))
}

/// A kart on a hidden road shows beside it on the lap, which would otherwise tell where it is.
pub(crate) fn shown(track: &Track, spot: Spot, position: Vec3) -> Vec3 {
    if track.is_hidden(spot.way) {
        track.at(spot.distance).position
    } else {
        position
    }
}

impl Chart {
    pub(crate) fn of(track: &Track) -> Self {
        let points = || announced(track).flatten().map(|s| s.position.xz());
        let low = points().fold(Vec2::MAX, Vec2::min);
        let high = points().fold(Vec2::MIN, Vec2::max);
        let extent = high - low;
        let scale = (SIDE - 2.0 * MARGIN) / extent.max_element();
        Self {
            corner: low - MARGIN / scale,
            scale,
            size: (extent * scale + 2.0 * MARGIN).ceil(),
        }
    }

    /// Both sides, the longest being 1.
    pub(crate) fn shape(&self) -> Vec2 {
        self.size / self.size.max_element()
    }

    /// From the top left, 0, to the bottom right, 1.
    pub(crate) fn at(&self, point: Vec3) -> Vec2 {
        self.pixel(point) / self.size
    }

    fn pixel(&self, point: Vec3) -> Vec2 {
        (point.xz() - self.corner) * self.scale
    }

    /// The part of the picture that shows this part of the ground.
    pub(crate) fn part(&self, from: Vec2, to: Vec2) -> Rect {
        let [from, to] = [from, to].map(|at| self.pixel(vec3(at.x, 0.0, at.y)));
        Rect::from_corners(from, to).intersect(Rect::from_corners(Vec2::ZERO, self.size))
    }

    pub(crate) fn draw(&self, track: &Track) -> Image {
        let mut roads = Layer::new(self.size);
        let mut outline = Layer::new(self.size);
        for sample in announced(track).flatten() {
            let at = self.pixel(sample.position);
            roads.stamp(at, ROAD);
            outline.stamp(at, ROAD + OUTLINE);
        }
        let mut line = Layer::new(self.size);
        let start = track.at(0.0);
        let across = start.right.xz().normalize_or_zero();
        for step in -(ROAD as i32)..=ROAD as i32 {
            let step = Vec2::splat(step as f32);
            line.stamp(across.mul_add(step, self.pixel(start.position)), LINE);
        }
        let layers = roads.0.iter().zip(&line.0).zip(&outline.0);
        let pixels = layers.flat_map(|((road, line), outline)| {
            INK.mix(&PAPER, road * (1.0 - line))
                .with_alpha(*outline)
                .to_srgba()
                .to_u8_array()
        });
        let size = self.size.as_uvec2();
        Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                ..default()
            },
            TextureDimension::D2,
            pixels.collect(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}

/// How much of each pixel is covered, from 0 to 1.
struct Layer(Vec<f32>, IVec2);

impl Layer {
    fn new(size: Vec2) -> Self {
        let size = size.as_ivec2();
        Self(vec![0.0; size.element_product() as usize], size)
    }

    fn stamp(&mut self, centre: Vec2, radius: f32) {
        let low = (centre - radius).as_ivec2().max(IVec2::ZERO);
        let high = (centre + radius).as_ivec2().min(self.1 - 1);
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                let pixel = ivec2(x, y).as_vec2() + vec2(0.5, 0.5);
                let covered = (radius + 0.5 - pixel.distance(centre)).clamp(0.0, 1.0);
                let old = &mut self.0[(y * self.1.x + x) as usize];
                *old = old.max(covered);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    fn hidden() -> Track {
        let hidden = HOUSE.replace("[[forks]]", "[[forks]]\nvisibility = \"hidden\"");
        Track::parse(&hidden).unwrap()
    }

    fn color(chart: &Chart, image: &Image, point: Vec3) -> [u8; 4] {
        let at = chart.pixel(point).as_uvec2();
        let bytes = image.pixel_bytes(at.extend(0)).unwrap();
        bytes.try_into().unwrap()
    }

    #[test]
    fn a_part_of_the_ground_is_cut_by_the_edges_of_the_map() {
        let chart = Chart {
            corner: vec2(-10.0, 20.0),
            scale: 2.0,
            size: vec2(100.0, 80.0),
        };
        let inside = chart.part(vec2(0.0, 30.0), vec2(5.0, 40.0));
        assert_eq!(inside, Rect::new(20.0, 20.0, 30.0, 40.0));
        let across = chart.part(vec2(-50.0, 50.0), vec2(0.0, 90.0));
        assert_eq!(across, Rect::new(0.0, 60.0, 20.0, 80.0));
    }

    #[test]
    fn a_stamp_is_a_smooth_disc_cut_by_the_edges() {
        let size = vec2(24.0, 16.0);
        let stamps = [
            (vec2(12.3, 7.6), 5.0),
            (vec2(2.0, 1.2), 1.5),
            (vec2(1.0, 1.0), 1.5),
            (vec2(23.4, 15.3), 1.5),
        ];
        for (centre, radius) in stamps {
            let mut layer = Layer::new(size);
            layer.stamp(centre, radius);
            for (i, covered) in layer.0.iter().enumerate() {
                let middle = vec2((i % 24) as f32 + 0.5, (i / 24) as f32 + 0.5);
                let inside = radius - middle.distance(centre);
                let expected = (inside + 0.5).clamp(0.0, 1.0);
                assert!((covered - expected).abs() < 1e-5, "{centre} at {middle}");
            }
        }
    }

    #[test]
    fn north_is_up_and_the_whole_track_shows() {
        let track = Track::parse(HOUSE).unwrap();
        let chart = Chart::of(&track);
        assert_eq!(chart.size.max_element(), SIDE);
        assert_eq!(chart.shape().max_element(), 1.0);
        assert!(chart.shape().min_element() < 0.9);
        for sample in announced(&track).flatten() {
            let at = chart.pixel(sample.position);
            assert!(at.min_element() >= MARGIN - 0.1, "{at}");
            assert!((chart.size - at).min_element() >= MARGIN - 0.1, "{at}");
        }
        let points = || announced(&track).flatten().map(|s| s.position);
        let nearest = points().map(|p| chart.pixel(p)).fold(Vec2::MAX, Vec2::min);
        assert!(nearest.distance(Vec2::splat(17.0)) < 0.1, "{nearest}");
        for point in points() {
            let whole = chart.at(point) * chart.shape() * SIDE;
            assert!(whole.distance(chart.pixel(point)) < 0.01, "{point}");
        }
        let (here, north) = (chart.at(Vec3::ZERO), chart.at(vec3(0.0, 0.0, -10.0)));
        let east = chart.at(vec3(10.0, 0.0, 0.0));
        assert!(north.y < here.y && east.x > here.x);
        assert_eq!((north.x, east.y), (here.x, here.y));
    }

    #[test]
    fn roads_are_light_with_a_dark_edge_and_a_start_line() {
        let track = Track::parse(HOUSE).unwrap();
        let chart = Chart::of(&track);
        let image = chart.draw(&track);
        let [paper, ink] = [PAPER, INK].map(|c| c.to_srgba().to_u8_array());
        let road = track.at(150.0);
        let beside = |pixels: f32| road.position + road.right * pixels / chart.scale;
        assert_eq!(color(&chart, &image, beside(0.0)), paper);
        for side in [-1.0, 1.0] {
            let edge = beside(side * (ROAD + OUTLINE / 2.0));
            assert_eq!(color(&chart, &image, edge), ink);
            let outside = beside(side * (ROAD + OUTLINE + 3.0));
            assert_eq!(color(&chart, &image, outside)[3], 0);
        }
        let start = track.at(0.0);
        for offset in [-7.0, 0.0, 7.0] {
            let line = start.position + start.right * offset / chart.scale;
            assert_eq!(color(&chart, &image, line), ink);
        }
        assert_eq!(color(&chart, &image, track.at(6.0).position), paper);
    }

    #[test]
    fn a_part_stays_in_the_picture() {
        let chart = Chart::of(&Track::parse(HOUSE).unwrap());
        let middle = chart.part(Vec2::ZERO, vec2(20.0, 10.0));
        assert!((middle.size() - vec2(20.0, 10.0) * chart.scale).length() < 0.01);
        let whole = chart.part(Vec2::splat(-1e4), Vec2::splat(1e4));
        assert_eq!(whole, Rect::from_corners(Vec2::ZERO, chart.size));
    }

    #[test]
    fn a_hidden_road_is_not_told_by_the_map() {
        let (open, hidden) = (Track::parse(HOUSE).unwrap(), hidden());
        let middle = |track: &Track| {
            let road = track.forks().next().unwrap();
            road[road.len() / 2].position
        };
        let alpha = |track: &Track| {
            let chart = Chart::of(track);
            color(&chart, &chart.draw(track), middle(track))[3]
        };
        assert_eq!((alpha(&open), alpha(&hidden)), (255, 0));

        let along = |track: &Track| {
            let (way, [leaves, joins]) = track.openings().next().unwrap();
            let distance = (leaves.end() + joins.start()) / 2.0;
            let spot = Spot { distance, way };
            let there = track.at(spot).position;
            (
                there,
                shown(track, spot, there),
                track.at(distance).position,
            )
        };
        let (there, seen, _) = along(&open);
        assert_eq!(seen, there);
        let (there, seen, lap) = along(&hidden);
        assert_eq!(seen, lap);
        assert!(there.distance(lap) > 5.0);
    }
}
