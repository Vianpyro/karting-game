//! The windows of the workshop, and what they change in the picture.

use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::dev_tools::render_debug::{
    GlobalRenderDebugOverlay, RenderDebugMode, RenderDebugOverlay,
};
use bevy::diagnostic::DiagnosticsStore;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::pbr::wireframe::{WireframeConfig, WireframePlugin};
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::ui_render::GlobalUiDebugOptions;
use bevy_egui::EguiPrimaryContextPass;
use bevy_egui::egui::{self, RichText};
use bevy_egui::input::EguiWantsInput;
use sim::{KNOBS, TICKS_PER_SECOND, Tuning, Unit};

use super::command::{Action, Command};
use super::control::Inspected;
use super::tool::Tool;
use super::windows::{Panel, table, visible};
use super::workshop::{Bench, ELSEWHERE, SPEEDS, Source, tuning_text};
use crate::Screen;
use crate::direct::Direct;
use crate::race::Driving;
use crate::views::{View, lens};

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((WireframePlugin::default(), RenderDiagnosticsPlugin))
        .init_resource::<Picture>()
        .add_systems(
            EguiPrimaryContextPass,
            (
                time.run_if(visible(Tool::Time).and_then(resource_exists::<Driving>)),
                tuning.run_if(visible(Tool::Tuning).and_then(resource_exists::<Driving>)),
                picture.run_if(visible(Tool::Picture)),
            )
                .chain(),
        )
        .add_systems(
            Update,
            (show_picture.run_if(resource_changed::<Picture>), fly).chain(),
        )
        .add_systems(OnEnter(Screen::Race), |mut picture: ResMut<Picture>| {
            // The new cameras have none of it yet.
            picture.camera = Eye::Players;
            picture.set_changed();
        });
}

const SECOND: usize = TICKS_PER_SECOND as usize;

fn time(
    mut panel: Panel,
    driving: Res<Driving>,
    bench: Res<Bench>,
    clock: Res<Time<Virtual>>,
    inspected: Res<Inspected>,
    mut place: Local<f32>,
    mut commands: MessageWriter<Command>,
) -> Result {
    panel.window(Tool::Time, 420.0, |ui| {
        let mut act = |action| {
            commands.write(Command::Act(action));
        };
        let Some(recording) = driving.recording() else {
            ui.label(ELSEWHERE);
            return;
        };
        let (tick, length) = (driving.tick(), recording.len());
        ui.label(match (bench.source(), clock.is_paused()) {
            (Source::Players, false) => "Les joueurs conduisent.",
            (Source::Players, true) => "En pause, les joueurs conduisent.",
            (Source::Recording, false) => "L'enregistrement est rejoué.",
            (Source::Recording, true) => "En pause dans l'enregistrement.",
        });
        ui.horizontal(|ui| {
            for (sign, by) in [("−1 s", SECOND), ("−1 tick", 1)] {
                if ui.button(sign).clicked() {
                    act(Action::Seek(tick.saturating_sub(by)));
                }
            }
            if clock.is_paused() {
                if ui.button("Reprendre").clicked() {
                    act(Action::Resume);
                }
            } else if ui.button("Pause").clicked() {
                act(Action::Pause);
            }
            for (sign, ticks) in [("+1 tick", 1), ("+1 s", TICKS_PER_SECOND)] {
                if ui.button(sign).clicked() {
                    act(Action::Step(ticks));
                }
            }
        });
        let mut wanted = tick;
        ui.spacing_mut().slider_width = 300.0;
        let slider = egui::Slider::new(&mut wanted, 0..=length.max(1)).text("tick");
        if ui.add(slider).changed() {
            act(Action::Seek(wanted));
        }
        ui.horizontal(|ui| {
            let mut speed = clock.relative_speed();
            let slider = egui::Slider::new(&mut speed, SPEEDS)
                .logarithmic(true)
                .text("vitesse");
            if ui.add(slider).changed() {
                act(Action::Speed(speed));
            }
            if ui.button("× 1").clicked() {
                act(Action::Speed(1.0));
            }
        });
        if bench.source() == Source::Recording {
            ui.horizontal(|ui| {
                if ui.button("Rejouer d'ici").clicked() {
                    act(Action::Watch);
                }
                let lost = (length - tick) as f32 / SECOND as f32;
                let label = format!("Conduire d'ici (oublie {lost:.1} s)");
                if ui.button(label).clicked() {
                    act(Action::TakeOver);
                }
            });
            return;
        }
        let Some(kart) = inspected.among(driving.race()) else {
            return;
        };
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(format!("Kart {}", kart.index() + 1));
            let held = if bench.is_held(kart) {
                "Libérer"
            } else {
                "Figer"
            };
            if ui.button(held).clicked() {
                act(Action::Hold(kart.index()));
            }
            let length = driving.race().track().length();
            ui.add(
                egui::DragValue::new(&mut *place)
                    .range(0.0..=length)
                    .suffix(" m"),
            );
            if ui.button("Poser à cette distance").clicked() {
                act(Action::Place {
                    kart: kart.index(),
                    distance: *place,
                });
            }
        });
    })
}

fn unit(unit: Unit) -> &'static str {
    match unit {
        Unit::Metres => " m",
        Unit::Seconds => " s",
        Unit::Speed => " m/s",
        Unit::Acceleration => " m/s²",
        Unit::TurnRate => " rad/s",
        Unit::PerSecond => " /s",
        Unit::Share => "",
    }
}

fn tuning(
    mut panel: Panel,
    driving: Res<Driving>,
    bench: Res<Bench>,
    mut refused: Local<Option<String>>,
    mut commands: MessageWriter<Command>,
) -> Result {
    panel.window(Tool::Tuning, 380.0, |ui| {
        let (now, usual) = (bench.values(&driving), Tuning::default());
        if bench.source() == Source::Recording {
            ui.label("Valeurs de l'enregistrement. Reprenez la conduite pour les changer.");
            ui.disable();
        }
        ui.horizontal(|ui| {
            let mut act = |action| {
                commands.write(Command::Act(action));
            };
            if ui
                .add_enabled(bench.can_undo(), egui::Button::new("Annuler"))
                .clicked()
            {
                act(Action::Untune);
            }
            if ui.button("Valeurs du jeu").clicked() {
                act(Action::ResetTuning);
            }
            if ui.button("Copier").clicked() {
                ui.ctx().copy_text(tuning_text(&now));
            }
            if ui.button("Exporter").clicked() {
                act(Action::ExportTuning);
            }
        });
        if let Some(refused) = &*refused {
            ui.colored_label(ui.visuals().warn_fg_color, refused);
        }
        let lines = egui::ScrollArea::vertical().max_height(480.0);
        lines.show(ui, |ui| {
            egui::Grid::new("reglages")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for knob in KNOBS {
                        let (mut value, before) = ((knob.get)(&now), (knob.get)(&usual));
                        let name = RichText::new(knob.name).monospace();
                        let name = if value == before { name } else { name.strong() };
                        ui.label(name).on_hover_text(knob.help);
                        let span = knob.range.end() - knob.range.start();
                        let drag = egui::DragValue::new(&mut value)
                            .range(knob.range.clone())
                            .speed(span / 1000.0)
                            .max_decimals(3)
                            .suffix(unit(knob.unit));
                        if ui.add(drag).changed() {
                            let mut wanted = *now;
                            (knob.set)(&mut wanted, value);
                            match Tuning::new(wanted) {
                                Ok(wanted) => {
                                    *refused = None;
                                    commands.write(Command::Act(Action::Tune(wanted)));
                                }
                                Err(e) => *refused = Some(e.to_string()),
                            }
                        }
                        ui.weak(if value == before {
                            String::new()
                        } else {
                            format!("jeu : {before}")
                        });
                        ui.end_row();
                    }
                });
        });
    })
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Surface {
    #[default]
    Normal,
    Wireframe,
    Depth,
    Normals,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Eye {
    #[default]
    Players,
    Free,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Borders {
    #[default]
    Hidden,
    Shown,
}

#[derive(Clone, Copy, Default, PartialEq, Resource)]
struct Picture {
    surface: Surface,
    borders: Borders,
    camera: Eye,
}

fn picture(
    mut panel: Panel,
    mut picture: ResMut<Picture>,
    diagnostics: Res<DiagnosticsStore>,
) -> Result {
    panel.window(Tool::Picture, 420.0, |ui| {
        let mut wanted = *picture;
        ui.horizontal(|ui| {
            for (surface, name) in [
                (Surface::Normal, "Jeu"),
                (Surface::Wireframe, "Fil de fer"),
                (Surface::Depth, "Profondeur"),
                (Surface::Normals, "Normales"),
            ] {
                ui.selectable_value(&mut wanted.surface, surface, name);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Bords de l'interface");
            ui.selectable_value(&mut wanted.borders, Borders::Hidden, "cachés");
            ui.selectable_value(&mut wanted.borders, Borders::Shown, "visibles");
        });
        ui.horizontal(|ui| {
            ui.label("Caméra");
            ui.selectable_value(&mut wanted.camera, Eye::Players, "des joueurs");
            ui.selectable_value(&mut wanted.camera, Eye::Free, "libre");
        });
        if wanted.camera == Eye::Free {
            ui.weak("Bouton droit : tourner. Bouton du milieu : glisser. Molette : avancer.");
        }
        if wanted != *picture {
            *picture = wanted;
        }
        ui.separator();
        ui.strong("Temps de la carte graphique par passe");
        let mut passes: Vec<_> = diagnostics
            .iter()
            .filter_map(|d| {
                let path = d.path().as_str();
                let name = path.strip_prefix("render/")?.strip_suffix("/elapsed_gpu")?;
                Some((name, d.smoothed()?))
            })
            .collect();
        if passes.is_empty() {
            ui.label("La carte graphique ou son pilote ne donne pas ses temps.");
        }
        passes.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total: f64 = passes.iter().map(|(_, time)| time).sum();
        let lines = std::iter::once(("Total", total)).chain(passes);
        let lines = lines.map(|(name, time)| (name.to_owned(), format!("{time:.3} ms")));
        let area = egui::ScrollArea::vertical().max_height(260.0);
        area.show(ui, |ui| table(ui, "passes", lines));
    })
}

/// The camera that no player drives.
#[derive(Component)]
struct Free;

type OfPlayers<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Camera, &'static GlobalTransform),
    (With<View>, Without<Free>),
>;

fn show_picture(
    mut commands: Commands,
    picture: Res<Picture>,
    mut wireframe: ResMut<WireframeConfig>,
    mut buffers: ResMut<GlobalRenderDebugOverlay>,
    mut borders: ResMut<GlobalUiDebugOptions>,
    mut views: OfPlayers,
    free: Query<Entity, With<Free>>,
) {
    wireframe.global = picture.surface == Surface::Wireframe;
    borders.enabled = picture.borders == Borders::Shown;
    let mode = match picture.surface {
        Surface::Depth => Some(RenderDebugMode::Depth),
        Surface::Normals => Some(RenderDebugMode::Normal),
        Surface::Normal | Surface::Wireframe => None,
    };
    buffers.enabled = mode.is_some();
    buffers.mode = mode.unwrap_or_default();
    buffers.opacity = 1.0;
    let overlay = RenderDebugOverlay {
        enabled: buffers.enabled,
        mode: buffers.mode,
        opacity: 1.0,
    };

    let mut start = None;
    for (view, mut camera, at) in &mut views {
        camera.is_active = picture.camera == Eye::Players;
        start = start.or(Some(at.compute_transform()));
        let mut view = commands.entity(view);
        view.insert(overlay.clone());
        if picture.surface == Surface::Normal {
            view.insert(Direct);
        } else {
            view.remove::<Direct>();
        }
        if mode.is_some() {
            view.insert((DepthPrepass, NormalPrepass));
        } else {
            view.remove::<(DepthPrepass, NormalPrepass)>();
        }
    }
    match (picture.camera, free.iter().next(), start) {
        (Eye::Free, None, Some(start)) => {
            let mut eye = commands.spawn((
                DespawnOnExit(Screen::Race),
                Free,
                lens(),
                Camera {
                    order: 50,
                    ..default()
                },
                overlay,
                start,
            ));
            if mode.is_some() {
                eye.insert((DepthPrepass, NormalPrepass));
            }
        }
        (Eye::Free, Some(eye), _) => {
            let mut eye = commands.entity(eye);
            eye.insert(overlay);
            if mode.is_some() {
                eye.insert((DepthPrepass, NormalPrepass));
            } else {
                eye.remove::<(DepthPrepass, NormalPrepass)>();
            }
        }
        (Eye::Players, Some(eye), _) => commands.entity(eye).despawn(),
        _ => {}
    }
}

fn fly(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    wants: Res<EguiWantsInput>,
    mut eyes: Query<&mut Transform, With<Free>>,
) {
    if wants.wants_any_pointer_input() {
        return;
    }
    for mut eye in &mut eyes {
        if buttons.pressed(MouseButton::Right) {
            let (yaw, pitch, _) = eye.rotation.to_euler(EulerRot::YXZ);
            let pitch = (pitch - motion.delta.y * 0.003).clamp(-1.54, 1.54);
            eye.rotation =
                Quat::from_euler(EulerRot::YXZ, yaw - motion.delta.x * 0.003, pitch, 0.0);
        }
        if buttons.pressed(MouseButton::Middle) {
            let slide = eye.right() * -motion.delta.x + eye.up() * motion.delta.y;
            eye.translation += slide * 0.03;
        }
        let ahead = eye.forward() * scroll.delta.y * 2.0;
        eye.translation += ahead;
    }
}
