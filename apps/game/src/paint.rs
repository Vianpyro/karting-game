//! Colours, and the font shared by every text.

use bevy::prelude::*;
use bevy::text::FontSource;

use crate::settings::Theme;

/// One per place on the grid, the easiest to tell apart first. Colour-blind players have to tell
/// them apart too, which the tests below check.
pub(crate) const PLAYERS: [Color; 10] = [
    Color::srgb_u8(253, 221, 4),
    Color::srgb_u8(212, 94, 181),
    Color::srgb_u8(195, 176, 252),
    Color::srgb_u8(248, 248, 248),
    Color::srgb_u8(254, 159, 97),
    Color::srgb_u8(88, 133, 248),
    Color::srgb_u8(66, 199, 177),
    Color::srgb_u8(163, 134, 108),
    Color::srgb_u8(108, 254, 158),
    Color::srgb_u8(255, 69, 31),
];

/// Beside the colour of each place, on its kart and on the clothes of its driver.
pub(crate) const ACCENTS: [Color; 10] = [
    Color::srgb_u8(36, 80, 107),
    Color::srgb_u8(255, 226, 163),
    Color::srgb_u8(75, 42, 99),
    Color::srgb_u8(217, 72, 47),
    Color::srgb_u8(40, 64, 107),
    Color::srgb_u8(255, 240, 201),
    Color::srgb_u8(255, 201, 77),
    Color::srgb_u8(143, 217, 196),
    Color::srgb_u8(31, 90, 72),
    Color::srgb_u8(255, 240, 201),
];

/// What a screen is drawn with. On the colour of a kart, texts are always in [`INK`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Palette {
    pub(crate) ground: Color,
    pub(crate) text: Color,
    /// Cardboard, on which texts are in the same colour.
    pub(crate) card: Color,
    /// Where cardboard was cut, or drawn on.
    pub(crate) cut: Color,
    /// Paper glued on cardboard. Texts on it are in [`INK`].
    pub(crate) paper: Color,
    /// Around what is chosen.
    pub(crate) mark: Color,
    pub(crate) shadow: Color,
}

impl Theme {
    pub(crate) const fn palette(self) -> Palette {
        match self {
            Self::Light => Palette {
                ground: PAPER,
                text: INK,
                card: Color::srgb_u8(216, 176, 128),
                cut: Color::srgb_u8(168, 122, 72),
                paper: Color::srgb_u8(255, 253, 246),
                mark: Color::srgb_u8(226, 69, 44),
                shadow: Color::srgba_u8(74, 48, 20, 82),
            },
            Self::Dark => Palette {
                ground: Color::srgb_u8(16, 18, 37),
                text: Color::srgb_u8(245, 234, 209),
                card: Color::srgb_u8(94, 69, 43),
                cut: Color::srgb_u8(141, 106, 68),
                paper: Color::srgb_u8(245, 234, 209),
                mark: Color::srgb_u8(255, 217, 138),
                shadow: Color::srgba_u8(0, 0, 0, 140),
            },
        }
    }
}

pub(crate) const INK: Color = Color::srgb(0.13, 0.12, 0.2);
pub(crate) const PAPER: Color = Color::srgb(0.98, 0.96, 0.9);

#[derive(Resource)]
pub(crate) struct GameFont(FontSource);

impl GameFont {
    pub(crate) fn sized(&self, size: FontSize) -> TextFont {
        TextFont {
            font: self.0.clone(),
            font_size: size,
            weight: FontWeight::SEMIBOLD,
            ..default()
        }
    }
}

// The first screen opens before any startup system runs.
impl FromWorld for GameFont {
    fn from_world(world: &mut World) -> Self {
        let font = Font::from_bytes(include_bytes!("../assets/fonts/Fredoka.ttf").to_vec());
        Self(world.resource_mut::<Assets<Font>>().add(font).into())
    }
}

#[cfg(test)]
mod tests {
    use bevy::color::{Luminance, color_difference::EuclideanDistance};
    use bevy::math::Mat3;

    use super::*;

    /// Machado, Oliveira and Fernandes, 2009, for a complete deficiency.
    const SIGHTS: [(&str, Mat3, f32); 4] = [
        ("full", Mat3::IDENTITY, 0.16),
        (
            "protanopia",
            Mat3::from_cols_array(&[
                0.152_286, 0.114_503, -0.003_882, 1.052_583, 0.786_281, -0.048_116, -0.204_868,
                0.099_216, 1.051_998,
            ]),
            0.095,
        ),
        (
            "deuteranopia",
            Mat3::from_cols_array(&[
                0.367_322, 0.280_085, -0.011_82, 0.860_646, 0.672_501, 0.042_94, -0.227_968,
                0.047_413, 0.968_881,
            ]),
            0.095,
        ),
        (
            "tritanopia",
            Mat3::from_cols_array(&[
                1.255_528, -0.078_411, 0.004_733, -0.076_749, 0.930_809, 0.691_367, -0.178_779,
                0.147_602, 0.303_9,
            ]),
            0.095,
        ),
    ];

    #[test]
    fn every_sight_tells_the_karts_apart() {
        for (sight, matrix, apart) in SIGHTS {
            let seen = PLAYERS.map(|color| {
                let seen = (matrix * color.to_linear().to_vec3()).clamp(Vec3::ZERO, Vec3::ONE);
                Oklaba::from(LinearRgba::from_vec3(seen))
            });
            for (i, a) in seen.iter().enumerate() {
                for (j, b) in seen.iter().enumerate().skip(i + 1) {
                    let gap = a.distance(b);
                    assert!(gap >= apart, "{sight}: {} and {}, {gap}", i + 1, j + 1);
                }
            }
        }
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn texts_can_be_read_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let palette = theme.palette();
            for (ground, text) in [
                (palette.ground, palette.text),
                (palette.card, palette.text),
                (palette.paper, INK),
            ] {
                let contrast = contrast(ground, text);
                assert!(contrast >= 7.0, "{theme:?}: {contrast}");
            }
        }
        let brightness = |theme: Theme| theme.palette().ground.luminance();
        assert!(brightness(Theme::Light) > brightness(Theme::Dark));
    }

    #[test]
    fn a_number_can_be_read_on_every_kart_colour() {
        for (i, color) in PLAYERS.iter().enumerate() {
            let contrast = contrast(*color, INK);
            assert!(contrast >= 4.5, "{}: {contrast}", i + 1);
        }
    }
}
