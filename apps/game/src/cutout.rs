//! What the tiles show the race with: a window cut in the cardboard, through which the race drawn
//! below is seen, and faded pictures of it.

use std::hash::Hash;

use bevy::asset::embedded_asset;
use bevy::ecs::schedule::ScheduleCleanupPolicy::RemoveSystemsOnly;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::ShaderRef;
use bevy::ui_render::{
    ExtractedUiMaterialNodes, prepare_uimaterial_nodes, queue_ui_material_nodes,
};

use crate::cardboard::{EDGE, Sheet};
use crate::paint::Palette;

pub(super) fn plugin(app: &mut App) {
    if !app.world().contains_resource::<Assets<Shader>>() {
        return;
    }
    embedded_asset!(app, "cutout.wesl");
    embedded_asset!(app, "faded.wesl");
    show::<Cutout>(app);
    show::<Faded>(app);
}

/// Bevy prepares a material on every frame, those of a race too.
fn show<M: UiMaterial>(app: &mut App)
where
    M::Data: Clone + Eq + Hash,
{
    app.add_plugins(UiMaterialPlugin::<M>::default());
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    // Systems get a condition only where they are added.
    let queue = queue_ui_material_nodes::<M>;
    let prepare = prepare_uimaterial_nodes::<M>;
    let removed = [
        render.remove_systems_in_set(Render, queue, RemoveSystemsOnly),
        render.remove_systems_in_set(Render, prepare, RemoveSystemsOnly),
    ];
    assert!(
        removed.iter().all(|count| matches!(count, Ok(1))),
        "Bevy no longer has the systems that this replaces: {removed:?}"
    );
    render.add_systems(
        Render,
        (
            queue.in_set(RenderSystems::Queue),
            prepare.in_set(RenderSystems::PrepareBindGroups),
        )
            .distributive_run_if(is_drawn::<M>),
    );
}

fn is_drawn<M: UiMaterial>(nodes: Res<ExtractedUiMaterialNodes<M>>) -> bool {
    !nodes.uinodes.is_empty()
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

impl Cut {
    /// `unit` is the hundredth of the smaller side of the window. A sheet without a hole is only
    /// drawn for its pipeline, below the card that it replaces.
    pub(crate) fn new(
        sheet: Sheet,
        palette: Palette,
        unit: f32,
        place: Rect,
        hole: Option<Rect>,
    ) -> Self {
        let corners = |rect: Rect| Vec4::from((rect.min, rect.max));
        let (color, dark) = sheet.colors(palette);
        Self {
            color: color.to_linear().to_vec4(),
            shadow: hole.map_or(Color::NONE, |_| dark).to_linear().to_vec4(),
            sheet: corners(place),
            hole: hole.map_or(Vec4::ZERO, corners),
            radii: match sheet {
                Sheet::Ground => Vec2::ZERO,
                Sheet::Card => vec2(1.4, 0.8) * unit,
            },
            fall: vec2(EDGE + 0.6, 1.4) * unit,
        }
    }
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

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

    use super::*;
    use crate::direct::tests::{develop, snap, studio};
    use crate::engine;

    fn stage() -> App {
        let mut app = studio(engine::plugins());
        app.add_plugins(plugin);
        app.finish();
        app.cleanup();
        app.world_mut().spawn(Camera2d);
        app
    }

    fn whole() -> Node {
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        }
    }

    #[test]
    fn a_picture_loses_some_of_its_colour_and_light() {
        let mut app = stage();
        let red = Image::new_fill(
            Extent3d::default(),
            TextureDimension::D2,
            &[255, 0, 0, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        let picture = app.world_mut().resource_mut::<Assets<Image>>().add(red);
        let mut pictures = app.world_mut().resource_mut::<Assets<Faded>>();
        let faded = pictures.add(Faded {
            picture,
            cover: 1.0,
        });
        app.world_mut().spawn((whole(), MaterialNode(faded)));
        let pixels = develop(&mut app).pixels;
        let middle = pixels.len() / 8 * 4;
        let [blue, green, red] = [0, 1, 2].map(|channel| pixels[middle + channel]);
        assert!((120..150).contains(&red), "{red}");
        assert!((15..45).contains(&green), "{green}");
        assert_eq!(blue, green);
    }

    #[test]
    fn a_sheet_comes_and_goes_with_its_node() {
        let mut app = stage();
        let empty = develop(&mut app).pixels;
        let mut sheets = app.world_mut().resource_mut::<Assets<Cutout>>();
        let sheet = sheets.add(Cutout {
            cut: Cut {
                color: Vec4::ONE,
                sheet: Vec4::new(0.0, 0.0, 64.0, 64.0),
                ..default()
            },
        });
        for time in ["first", "second"] {
            let node = (whole(), MaterialNode(sheet.clone()));
            let node = app.world_mut().spawn(node).id();
            assert_ne!(
                develop(&mut app).pixels,
                empty,
                "the {time} one is not seen"
            );
            app.world_mut().despawn(node);
            app.update();
            assert_eq!(snap(&mut app), empty, "the {time} one stays");
            let render = app.sub_app_mut(RenderApp).world_mut();
            let drawn = render.run_system_once(is_drawn::<Cutout>).unwrap();
            assert!(!drawn, "it is prepared for nothing");
        }
    }
}
