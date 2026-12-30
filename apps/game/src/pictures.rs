//! What each item looks like on the screen, drawn from how far a point is from its shapes.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::Item;

use crate::dress::BRASS;
use crate::paint::INK;

/// In pixels.
const SIDE: u32 = 160;
/// How wide the line around a picture is. Lengths are shares of half of its side.
const LINE: f32 = 0.07;
const BRICK: Color = Color::srgb(0.88, 0.25, 0.2);
const SOAP: Color = Color::srgb(0.55, 0.82, 0.96);

/// A colour, and how far a point is from it, negative inside.
type Shape = (Color, f32);

#[derive(Resource)]
pub(crate) struct Pictures([Handle<Image>; Item::ALL.len()]);

impl Pictures {
    pub(crate) fn of(&self, item: Item) -> &Handle<Image> {
        &self.0[item as usize]
    }
}

impl FromWorld for Pictures {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.get_resource_or_init::<Assets<Image>>();
        Self(Item::ALL.map(|item| images.add(picture(item))))
    }
}

fn circle(at: Vec2, middle: Vec2, radius: f32) -> f32 {
    at.distance(middle) - radius
}

fn plate(at: Vec2, middle: Vec2, half: Vec2, radius: f32) -> f32 {
    let q = (at - middle).abs() - half + radius;
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - radius
}

/// From the back to the front. `at` goes down and to the right.
fn shapes(item: Item, at: Vec2) -> Vec<Shape> {
    let aside = vec2(at.x.abs(), at.y);
    match item {
        Item::Key => {
            let wing = circle(aside, vec2(0.33, -0.36), 0.33);
            let wing = wing.max(-circle(aside, vec2(0.36, -0.36), 0.14));
            let shaft = plate(at, vec2(0.0, 0.18), vec2(0.11, 0.58), 0.05);
            let teeth = plate(at, vec2(0.17, 0.58), vec2(0.17, 0.14), 0.04);
            vec![(BRASS, wing.min(shaft).min(teeth))]
        }
        Item::Brick => {
            let studs = [-0.44, 0.0, 0.44]
                .map(|x| plate(at, vec2(x, -0.3), vec2(0.15, 0.2), 0.05))
                .into_iter()
                .fold(f32::MAX, f32::min);
            let body = plate(at, vec2(0.0, 0.17), vec2(0.76, 0.4), 0.07);
            let shade = plate(at, vec2(0.0, 0.42), vec2(0.69, 0.08), 0.05);
            let dark = BRICK.mix(&INK, 0.25);
            vec![(BRICK, studs), (BRICK, body), (dark, shade)]
        }
        Item::Bubble => {
            let light = circle(at, vec2(-0.28, -0.3), 0.15);
            let small = circle(at, vec2(-0.45, 0.0), 0.06);
            vec![
                (SOAP, circle(at, Vec2::ZERO, 0.76)),
                (Color::WHITE, light.min(small)),
            ]
        }
    }
}

fn picture(item: Item) -> Image {
    let pixel = 2.0 / SIDE as f32;
    let covers = |away: f32| (0.5 - away / pixel).clamp(0.0, 1.0);
    let pixels = (0..SIDE * SIDE).flat_map(|n| {
        let at = (uvec2(n % SIDE, n / SIDE).as_vec2() + 0.5) * pixel - 1.0;
        let shapes = shapes(item, at);
        let edge = shapes
            .iter()
            .map(|(_, away)| *away)
            .fold(f32::MAX, f32::min);
        let color = shapes
            .iter()
            .fold(INK, |below, (color, away)| below.mix(color, covers(*away)));
        color
            .with_alpha(covers(edge - LINE))
            .to_srgba()
            .to_u8_array()
    });
    Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            ..default()
        },
        TextureDimension::D2,
        pixels.collect(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_fits_and_is_like_no_other() {
        let drawn = Item::ALL.map(|item| picture(item).data.unwrap());
        for data in &drawn {
            let alpha = |x: u32, y: u32| data[((y * SIDE + x) * 4 + 3) as usize];
            let edge = (0..SIDE).flat_map(|n| [(n, 0), (n, SIDE - 1), (0, n), (SIDE - 1, n)]);
            assert!(edge.into_iter().all(|(x, y)| alpha(x, y) == 0));
            assert_eq!(drawn.iter().filter(|other| *other == data).count(), 1);
        }
    }
}
