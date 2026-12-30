//! What the house and its light look like in each look. The numbers come from
//! `spikes/art/scene.py`, whose pictures the owner chose.

use bevy::prelude::*;

use crate::matter::Matter;
use crate::settings::Look;
use crate::sunlight::Light;

pub type Coat = (Color, Matter);

pub struct Dress {
    pub light: Light,
    /// Behind everything.
    pub distance: Color,
    pub road: Coat,
    pub line: Coat,
    /// The ground that slows karts, in bands.
    pub verge: [Coat; 2],
    pub kerbs: [Coat; 2],
    /// The sides of the road, down to its slab.
    pub side: Coat,
    pub planks: [Coat; 4],
    /// In the order of [`track::Paint`].
    pub paints: [Color; 8],
    pub wood: Coat,
    /// Of furniture.
    pub varnish: Coat,
    /// What is seen through the windows.
    pub glass: Coat,
    /// Of the lamps of a room, warm then cold.
    pub glow: [Coat; 2],
    pub tunnel: Coat,
    pub wall: Coat,
    /// Paler than plaster, since only the light of the floor reaches it.
    pub ceiling: Coat,
    pub boost: Coat,
}

/// A colour of a picture on the screen.
const fn code(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// A colour that shines, which the picture makes paler.
const fn shining(red: f32, green: f32, blue: f32) -> Color {
    Color::linear_rgb(red, green, blue)
}

pub const BULB: Color = shining(5.0, 2.1, 0.5);
pub const HEADLIGHT: Color = shining(7.0, 5.6, 3.6);

pub const PAPER: Color = code(0xefe6d2);
pub const TEA: Color = code(0x5a3420);
pub const TAPE: Color = code(0xb08650);
pub const BRASS: Color = Color::srgb(0.95, 0.71, 0.2);

pub fn dress(look: Look) -> Dress {
    use Matter::{Bulb, Card, Ceramic, Felt, Plaster, Sugar, Wood};
    match look {
        Look::Workshop => Dress {
            light: Light {
                from: Vec3::new(-0.5, 0.75, 0.62),
                sun: Vec3::new(2.1, 1.6, 1.08),
                sky: Vec3::new(0.52, 0.57, 0.7),
                ground: Vec3::new(0.33, 0.25, 0.18),
                lamps: Vec3::ZERO,
                beams: Vec3::ZERO,
            },
            distance: code(0xc9cfd6),
            road: (code(0x35525a), Felt),
            line: (code(0xf0dcae), Felt),
            verge: [(code(0x7f8f52), Felt), (code(0x74854b), Felt)],
            kerbs: [(code(0xc4553c), Sugar), (code(0xf1e6cf), Sugar)],
            side: (code(0x8a5a34), Wood),
            planks: [0xa9713f, 0x9c6436, 0xb57c48, 0xa36b3b].map(|c| (code(c), Wood)),
            paints: [
                0xd9482f, 0xdd7434, 0xe0a33c, 0x6f9a4a, 0x3f9a94, 0x3f6fa5, 0x8a4f7d, 0xf1e6cf,
            ]
            .map(code),
            wood: (code(0xd2a06a), Wood),
            varnish: (code(0x7d4a2a), Wood),
            glass: (shining(1.7, 2.0, 2.4), Bulb),
            glow: [(PAPER, Ceramic); 2],
            tunnel: (code(0xc99a62), Card),
            wall: (code(0xe3d6bc), Plaster),
            ceiling: (shining(1.35, 1.6, 2.0), Plaster),
            boost: (shining(2.4, 0.95, 0.06), Bulb),
        },
        Look::Night => Dress {
            light: Light {
                from: Vec3::new(0.45, 0.8, 0.4),
                sun: Vec3::new(0.24, 0.3, 0.42),
                sky: Vec3::new(0.17, 0.19, 0.27),
                ground: Vec3::new(0.09, 0.075, 0.09),
                lamps: Vec3::new(1.0, 0.56, 0.24),
                beams: Vec3::new(9.0, 7.0, 4.4),
            },
            distance: code(0x141a33),
            road: (code(0x4b4b66), Felt),
            line: (code(0xffdf9a), Felt),
            verge: [(code(0x4f6a4c), Felt), (code(0x476044), Felt)],
            kerbs: [(code(0xb8485f), Sugar), (code(0xd9d3e6), Sugar)],
            side: (code(0x6b4630), Wood),
            planks: [0x7d5136, 0x71482f, 0x875a3d, 0x784d33].map(|c| (code(c), Wood)),
            paints: [
                0xc4412f, 0xc96a2f, 0xd99a35, 0x5a8a50, 0x3f8a8a, 0x4a6aa8, 0x7f4a80, 0xd9d3e6,
            ]
            .map(code),
            wood: (code(0xa9744a), Wood),
            varnish: (code(0x5e3823), Wood),
            glass: (code(0x2a3a6b), Bulb),
            glow: [(BULB, Bulb), (shining(2.6, 3.4, 4.6), Bulb)],
            tunnel: (code(0xa87c50), Card),
            wall: (code(0x8f8aa3), Plaster),
            ceiling: (code(0xc9c4dc), Plaster),
            boost: (shining(2.4, 0.95, 0.06), Bulb),
        },
        Look::Flat => Dress {
            light: Light {
                from: Vec3::new(-0.35, 0.8, 0.48),
                sun: Vec3::new(0.5, 0.48, 0.44),
                sky: Vec3::splat(0.62),
                ground: Vec3::splat(0.5),
                lamps: Vec3::ZERO,
                beams: Vec3::ZERO,
            },
            distance: code(0xcfe6ff),
            road: (code(0x3c3f8f), Felt),
            line: (code(0xffffff), Felt),
            verge: [(code(0x6fd6a4), Felt), (code(0x62c997), Felt)],
            kerbs: [(code(0xff5d73), Sugar), (code(0xffffff), Sugar)],
            side: (code(0x2b2d6b), Wood),
            planks: [0xffb65c, 0xffb157, 0xffba63, 0xffb35a].map(|c| (code(c), Wood)),
            paints: [
                0xff6b6b, 0xff8f6b, 0xffd75e, 0x6fd68a, 0x6fd6c4, 0x8fb8ff, 0xc79bff, 0xfff0c4,
            ]
            .map(code),
            wood: (code(0xffcf9a), Wood),
            varnish: (code(0xd98f5a), Wood),
            glass: (code(0xe6f5ff), Bulb),
            glow: [(code(0xfff3d0), Bulb), (code(0xe6f5ff), Bulb)],
            tunnel: (code(0xc9b8ff), Card),
            wall: (code(0xfff0c4), Plaster),
            ceiling: (code(0xffffff), Plaster),
            boost: (code(0xffc033), Bulb),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn karts_find_the_edge_of_the_road_in_every_look() {
        for look in [Look::Workshop, Look::Night, Look::Flat] {
            let dress = dress(look);
            let brightness = |(color, _): Coat| color.luminance() + 0.05;
            for coat in [dress.line, dress.kerbs[1]] {
                let contrast = brightness(coat) / brightness(dress.road);
                assert!(contrast > 4.0, "{look:?} {contrast}");
            }
        }
    }
}
