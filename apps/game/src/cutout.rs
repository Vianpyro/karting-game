//! What the tiles show the race with: a window cut in the cardboard, through which the race drawn
//! below is seen, and faded pictures of it.

use bevy::asset::embedded_asset;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

pub(super) fn plugin(app: &mut App) {
    if !app.world().contains_resource::<Assets<Shader>>() {
        return;
    }
    embedded_asset!(app, "cutout.wesl");
    embedded_asset!(app, "faded.wesl");
    app.add_plugins((
        UiMaterialPlugin::<Cutout>::default(),
        UiMaterialPlugin::<Faded>::default(),
    ));
}

/// A sheet with a hole, and its shadow around it.
#[derive(AsBindGroup, Asset, Clone, Debug, PartialEq, TypePath)]
pub(crate) struct Cutout {
    #[uniform(0)]
    pub(crate) cut: Cut,
}

/// As in cutout.wesl.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Cut {
    pub(crate) color: Vec4,
    pub(crate) shadow: Vec4,
    pub(crate) sheet: Vec4,
    /// Only one race plays at a time.
    pub(crate) hole: Vec4,
    pub(crate) radii: Vec2,
    pub(crate) fall: Vec2,
}

impl UiMaterial for Cutout {
    fn fragment_shader() -> ShaderRef {
        "embedded://game/cutout.wesl".into()
    }
}

/// A picture with less colour and light than the race that plays.
#[derive(AsBindGroup, Asset, Clone, Debug, PartialEq, TypePath)]
pub(crate) struct Faded {
    #[texture(0)]
    #[sampler(1)]
    pub(crate) picture: Handle<Image>,
    /// How much it hides what is below it, from 0 to 1.
    #[uniform(2)]
    pub(crate) cover: f32,
}

impl UiMaterial for Faded {
    fn fragment_shader() -> ShaderRef {
        "embedded://game/faded.wesl".into()
    }
}
