//! The windows, drawn above the views.

use bevy::camera::CameraOutputMode;
use bevy::camera::visibility::RenderLayers;
use bevy::diagnostic::{DiagnosticsStore, SystemInformationDiagnosticsPlugin as Sysinfo};
use bevy::ecs::entity::Entities;
use bevy::ecs::system::SystemParam;
use bevy::log::Level;
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::window::PrimaryWindow;
use bevy_egui::egui::{self, Color32, Id, RichText, Ui};
use bevy_egui::input::EguiWantsInput;
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPostUpdateSet, EguiPreUpdateSet,
    EguiPrimaryContextPass, PrimaryEguiContext,
};

use super::command::{Command, complete};
use super::control::{FirstLayout, Inspected, ReadKeys, Replies, budget};
use super::facts;
use super::files::Folders;
use super::journal::{Events, Logs, concerns, tell};
use super::metrics::{Cost, Metrics, Phase};
use super::plot::{BLUE, Curve, GREEN, ORANGE, Plot};
use super::preferences::{Mode, Preferences, Shown, Views};
use super::report::CONTENTS;
use super::telemetry::{Sample, Telemetry, gained};
use super::tool::{Accuracy, Category, Kind, Profile, Tool};
use crate::players::{LocalPlayer, LocalPlayers};
use crate::race::{Driving, Inputs};
use crate::views::{Place, View};

pub(super) fn plugin(app: &mut App) {
    // Bevy gives the flat cameras of a window one depth buffer, so their samples cannot differ.
    app.register_required_components_with::<Camera2d, Msaa>(|| Msaa::Off)
        .add_plugins(EguiPlugin::default())
        .insert_resource(EguiGlobalSettings {
            auto_create_primary_context: false,
            // While a text is written, the keys do not drive.
            enable_absorb_bevy_input_system: true,
            ..default()
        })
        .init_resource::<Search>()
        .configure_sets(PreUpdate, ReadKeys.before(EguiPreUpdateSet::ProcessInput))
        .configure_sets(PostUpdate, FirstLayout.before(EguiPostUpdateSet::EndPass))
        .add_systems(PreUpdate, open_search.in_set(ReadKeys))
        .add_systems(Update, (keep_screen, pick))
        .add_systems(
            EguiPrimaryContextPass,
            (
                menu.run_if(resource_equals(Mode::Open)),
                race.run_if(visible(Tool::Race)),
                kart.run_if(visible(Tool::Kart)),
                telemetry.run_if(visible(Tool::Telemetry)),
                events.run_if(visible(Tool::Events)),
                performance.run_if(visible(Tool::Performance)),
                logs.run_if(visible(Tool::Logs)),
                console.run_if(visible(Tool::Console)),
                report.run_if(visible(Tool::Report)),
            )
                .chain(),
        );
}

pub(super) fn visible(tool: Tool) -> impl Fn(Res<Preferences>, Res<Mode>) -> bool + Clone {
    move |preferences, mode| preferences.is_visible(tool, *mode)
}

/// The windows have a camera of their own, which exists only while something is shown.
#[derive(Component)]
struct DebugScreen;

fn keep_screen(
    mut commands: Commands,
    mode: Res<Mode>,
    preferences: Res<Preferences>,
    screens: Query<Entity, With<DebugScreen>>,
) {
    let window = |t: &Tool| t.describe().kind == Kind::Window && preferences.is_visible(*t, *mode);
    let wanted = *mode == Mode::Open || Tool::ALL.iter().any(window);
    match (wanted, screens.iter().next()) {
        (true, None) => {
            commands.spawn((
                DebugScreen,
                PrimaryEguiContext,
                Camera2d,
                Camera {
                    order: 100,
                    output_mode: CameraOutputMode::Write {
                        blend_state: Some(BlendState::ALPHA_BLENDING),
                        clear_color: ClearColorConfig::None,
                    },
                    clear_color: ClearColorConfig::Custom(Color::NONE),
                    ..default()
                },
                RenderLayers::none(),
            ));
        }
        (false, Some(screen)) => commands.entity(screen).despawn(),
        _ => {}
    }
}

/// What each window needs. Its time counts as time of the debug mode.
#[derive(SystemParam)]
pub(super) struct Panel<'w, 's> {
    contexts: EguiContexts<'w, 's>,
    preferences: ResMut<'w, Preferences>,
    cost: Res<'w, Cost>,
}

/// The pass when a window last appeared for the first time, forgotten with the interface.
#[derive(Clone, Copy)]
struct Opened(u64);

/// Lets one new window appear at a time.
fn turn(context: &egui::Context) -> bool {
    let (last, pass) = (Id::new("opened"), context.cumulative_pass_nr());
    context.data_mut(|d| {
        let free = d.get_temp(last).is_none_or(|Opened(at)| pass >= at + 2);
        if free {
            d.insert_temp(last, Opened(pass));
        }
        free
    })
}

impl Panel<'_, '_> {
    /// Opens a window where it was left.
    pub(super) fn window(&mut self, tool: Tool, width: f32, add: impl FnOnce(&mut Ui)) -> Result {
        let _cost = self.cost.measure();
        let about = tool.describe();
        let (context, id) = (self.contexts.ctx_mut()?, Id::new(about.id));
        // egui finds room for a window once it knows the size of the others.
        if context.memory(|m| m.area_rect(id)).is_none() && !turn(context) {
            return Ok(());
        }
        let mut window = egui::Window::new(about.name).id(id).default_width(width);
        // Otherwise where there is room.
        if let Some(at) = self.preferences.look(tool).at {
            window = window.default_pos(at);
        }
        let shown = window.show(context, |ui| {
            if let Accuracy::Estimate(why) = about.accuracy {
                ui.weak(format!("≈ {why}."));
            }
            add(ui);
        });
        if let Some(moved) = shown
            .map(|s| s.response)
            .filter(|r| r.dragged() || r.drag_stopped())
        {
            self.preferences.look_mut(tool).at = Some(moved.rect.min.into());
        }
        Ok(())
    }
}

#[derive(Default, Resource)]
struct Search {
    text: String,
    wants_focus: Option<()>,
}

fn open_search(
    keys: Res<ButtonInput<KeyCode>>,
    letters: Res<ButtonInput<bevy::input::keyboard::Key>>,
    mut mode: ResMut<Mode>,
    mut search: ResMut<Search>,
) {
    let p = bevy::input::keyboard::Key::Character("p".into());
    if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) && letters.just_pressed(p) {
        *mode = Mode::Open;
        search.wants_focus = Some(());
    }
}

fn menu(
    mut contexts: EguiContexts,
    mut preferences: ResMut<Preferences>,
    mut mode: ResMut<Mode>,
    mut search: ResMut<Search>,
    mut commands: MessageWriter<Command>,
    cost: Res<Cost>,
    mut waiting: Local<Option<Tool>>,
) -> Result {
    let _cost = cost.measure();
    let context = contexts.ctx_mut()?;
    egui::Window::new("Mode debug")
        .default_pos([12.0, 12.0])
        .default_width(330.0)
        .default_height(560.0)
        .show(context, |ui| {
            let field = egui::TextEdit::singleline(&mut search.text)
                .hint_text("Chercher un outil ou une commande (Ctrl+P)");
            let field = ui.add(field.desired_width(f32::INFINITY));
            if search.wants_focus.take().is_some() {
                field.request_focus();
            }
            ui.horizontal_wrapped(|ui| {
                for profile in Profile::ALL {
                    if ui.button(profile.name()).clicked() {
                        commands.write(Command::Apply(*profile));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Tracés dans");
                let mut views = preferences.views;
                ui.selectable_value(&mut views, Views::All, "toutes les vues");
                ui.selectable_value(&mut views, Views::Inspected, "la vue du kart inspecté");
                if views != preferences.views {
                    preferences.views = views;
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for category in Category::ALL {
                    let tools = Tool::ALL
                        .iter()
                        .copied()
                        .filter(|t| t.describe().category == *category && t.matches(&search.text));
                    let tools: Vec<_> = tools.collect();
                    if tools.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(category.name())
                        .default_open(true)
                        .show(ui, |ui| {
                            for tool in tools {
                                tool_line(ui, &mut preferences, tool, &mut waiting);
                            }
                        });
                }
                if !search.text.trim().is_empty() {
                    ui.separator();
                    for line in super::command::help(&search.text) {
                        ui.weak(line);
                    }
                }
            });
            ui.separator();
            ui.weak("F3 ouvre et ferme. F3 + lettre montre ou cache un outil.");
            #[cfg(feature = "workshop")]
            ui.weak("F5 pause, F6 un tick, F7 une seconde en arrière.");
            if ui.button("Fermer").clicked() {
                *mode = Mode::Closed;
            }
        });
    Ok(())
}

fn tool_line(
    ui: &mut Ui,
    preferences: &mut ResMut<Preferences>,
    tool: Tool,
    waiting: &mut Option<Tool>,
) {
    let about = tool.describe();
    let mut look = *preferences.look(tool);
    ui.horizontal(|ui| {
        for shown in Shown::ALL {
            let (sign, meaning) = match shown {
                Shown::Always => ("T", "Toujours visible, même mode debug fermé"),
                Shown::WithDebug => ("D", "Visible quand le mode debug est ouvert"),
                Shown::Never => ("–", "Caché"),
            };
            ui.selectable_value(&mut look.shown, shown, sign)
                .on_hover_text(meaning);
        }
        if let Kind::Drawing(_) = about.kind {
            ui.color_edit_button_srgb(&mut look.color);
        }
        let key = match (look.key, *waiting == Some(tool)) {
            (_, true) => "…".into(),
            (Some(key), _) => key.to_uppercase().to_string(),
            (None, _) => "·".into(),
        };
        let key = ui.small_button(RichText::new(key).monospace());
        if key
            .on_hover_text("Lettre à taper avec F3. Cliquez puis tapez une lettre pour la changer.")
            .clicked()
        {
            *waiting = Some(tool);
        }
        let name = match about.accuracy {
            Accuracy::Exact => about.name.to_owned(),
            Accuracy::Estimate(_) => format!("{} ≈", about.name),
        };
        ui.label(name).on_hover_ui(|ui| {
            ui.label(about.help);
            if let Accuracy::Estimate(why) = about.accuracy {
                ui.label(format!("Estimation : {why}."));
            }
        });
    });
    if look != *preferences.look(tool) {
        *preferences.look_mut(tool) = look;
    }
    if *waiting == Some(tool) {
        let typed = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Text(text) => text.chars().next(),
                _ => None,
            })
        });
        if let Some(letter) = typed.map(|c| c.to_ascii_lowercase()) {
            *waiting = None;
            if letter.is_ascii_lowercase() {
                // A key that is taken stays with the tool that has it.
                let _ = preferences.set_key(tool, letter);
            }
        }
    }
}

/// Two columns of names and values, copied by a click.
pub(super) fn table(ui: &mut Ui, id: &str, lines: impl IntoIterator<Item = (String, String)>) {
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (name, value) in lines {
                ui.label(name);
                let cell =
                    egui::Label::new(RichText::new(&value).monospace()).sense(egui::Sense::click());
                if ui.add(cell).on_hover_text("Cliquer pour copier").clicked() {
                    ui.ctx().copy_text(value);
                }
                ui.end_row();
            }
        });
}

fn race(
    mut panel: Panel,
    driving: Option<Res<Driving>>,
    players: Res<LocalPlayers>,
    inputs: Res<Inputs>,
    mut inspected: ResMut<Inspected>,
) -> Result {
    panel.window(Tool::Race, 380.0, |ui| {
        let Some(driving) = driving else {
            ui.label("Aucune course. Les joueurs se préparent.");
            return;
        };
        let (race, timeline) = (driving.race(), driving.timeline());
        let changes = timeline.recording().interventions().len();
        table(
            ui,
            "course",
            [
                ("Horloge", format!("{:.3} s", race.clock())),
                (
                    "Tick",
                    format!("{} / {}", timeline.tick(), timeline.recording().len()),
                ),
                (
                    "Piste",
                    format!("{}, {:.1} m", race.track().theme(), race.track().length()),
                ),
                (
                    "Empreinte",
                    format!("{:016x}", race.fingerprint().to_bits()),
                ),
                ("Changements à la main", changes.to_string()),
            ]
            .map(|(name, value)| (name.into(), value)),
        );
        ui.separator();
        let current = inspected.among(race);
        egui::Grid::new("classement")
            .num_columns(6)
            .striped(true)
            .show(ui, |ui| {
                for title in ["Rang", "Kart", "Tour", "Vitesse", "Appareil", "Commandes"] {
                    ui.strong(title);
                }
                ui.end_row();
                for (rank, id) in race.ranking().into_iter().enumerate() {
                    let Some(kart) = race.kart(id) else { continue };
                    ui.monospace((rank + 1).to_string());
                    let name = (id.index() + 1).to_string();
                    if ui.selectable_label(current == Some(id), name).clicked() {
                        inspected.choose(id);
                    }
                    ui.monospace((kart.progress().laps + 1).to_string());
                    ui.monospace(format!("{:.1}", kart.body().speed()));
                    let player = players.iter().nth(id.index());
                    ui.label(player.map_or("aucun", LocalPlayer::controller));
                    let input = inputs.0.get(id.index()).copied().unwrap_or_default();
                    ui.monospace(facts::asked(input));
                    ui.end_row();
                }
            });
    })
}

/// What the driver of a kart asks for: of the recording when it is played again.
pub(super) fn input_of(driving: &Driving, inputs: &Inputs, kart: sim::KartId) -> input::DriveInput {
    let timeline = driving.timeline();
    let recorded = timeline.recording().inputs(timeline.tick());
    let from = if recorded.is_empty() {
        &inputs.0
    } else {
        recorded
    };
    from.get(kart.index()).copied().unwrap_or_default()
}

fn kart(
    mut panel: Panel,
    driving: Option<Res<Driving>>,
    inputs: Res<Inputs>,
    inspected: Res<Inspected>,
) -> Result {
    panel.window(Tool::Kart, 360.0, |ui| {
        let Some((driving, id)) = driving
            .as_deref()
            .and_then(|d| Some((d, inspected.among(d.race())?)))
        else {
            ui.label("Aucune course.");
            return;
        };
        ui.strong(format!("Kart {}", id.index() + 1));
        let input = input_of(driving, &inputs, id);
        let facts = facts::of(driving, id, Some(input));
        if ui.small_button("Copier tout").clicked() {
            let lines = facts.iter().map(|f| format!("{} : {}\n", f.name, f.value));
            ui.ctx().copy_text(lines.collect());
        }
        table(
            ui,
            "kart",
            facts.into_iter().map(|f| (f.name.into(), f.value)),
        );
    })
}

/// A point of a kart picked by a click, this close in metres.
const PICK: f32 = 1.8;

fn pick(
    mode: Res<Mode>,
    buttons: Res<ButtonInput<MouseButton>>,
    wants: Res<EguiWantsInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform, Option<&Place>), With<Camera3d>>,
    driving: Option<Res<Driving>>,
    mut inspected: ResMut<Inspected>,
) {
    let over = wants.wants_any_pointer_input() || wants.is_pointer_over_area();
    if *mode == Mode::Closed || over || !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let (Some(driving), Some(cursor)) = (
        driving,
        windows
            .iter()
            .next()
            .and_then(Window::physical_cursor_position),
    ) else {
        return;
    };
    // A free camera has the whole screen.
    let views = cameras.iter().filter_map(|(camera, at, place)| {
        let area = match place {
            Some(place) => place.area.as_rect(),
            None => Rect::from_corners(Vec2::ZERO, camera.physical_target_size()?.as_vec2()),
        };
        if !camera.is_active || !area.contains(cursor) {
            return None;
        }
        let inside = (cursor - area.min) / camera.target_scaling_factor()?;
        Some((camera, at, inside))
    });
    // The topmost one.
    let Some((camera, at, cursor)) = views.max_by_key(|(camera, ..)| camera.order) else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(at, cursor) else {
        return;
    };
    let karts = driving.race().karts().filter_map(|(id, kart)| {
        let away = kart.body().position + Vec3::Y * 0.5 - ray.origin;
        let along = away.dot(*ray.direction);
        let apart = (away - *ray.direction * along).length();
        (along > 0.0 && apart < PICK).then_some((id, along))
    });
    if let Some((id, _)) = karts.min_by(|a, b| a.1.total_cmp(&b.1)) {
        inspected.choose(id);
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Axis {
    #[default]
    Time,
    Laps,
}

#[derive(Default)]
struct Chosen {
    axis: Axis,
    laps: [usize; 2],
}

/// Seconds shown.
const RECENT: f32 = 20.0;

fn telemetry(
    mut panel: Panel,
    telemetry: Res<Telemetry>,
    driving: Option<Res<Driving>>,
    mut chosen: Local<Chosen>,
) -> Result {
    panel.window(Tool::Telemetry, 520.0, |ui| {
        let samples = telemetry.samples();
        let (Some(driving), false) = (driving, samples.is_empty()) else {
            ui.label("Rien d'enregistré pour l'instant.");
            return;
        };
        ui.horizontal(|ui| {
            ui.selectable_value(&mut chosen.axis, Axis::Time, "Au cours du temps");
            ui.selectable_value(&mut chosen.axis, Axis::Laps, "Comparer deux tours");
            if ui.button("Copier en CSV").clicked() {
                ui.ctx().copy_text(telemetry.to_csv());
            }
        });
        match chosen.axis {
            Axis::Time => over_time(ui, samples, driving.race().clock()),
            Axis::Laps => over_laps(ui, &telemetry, &mut chosen.laps),
        }
    })
}

fn plot<'a>(title: &'a str, unit: &'a str, range: (f32, f32)) -> Plot<'a> {
    Plot {
        title,
        unit,
        height: 74.0,
        range,
        marks: &[],
        cursor: None,
    }
}

fn over_time(ui: &mut Ui, samples: &[Sample], now: f32) {
    let from = samples.partition_point(|s| s.clock < now - RECENT);
    let to = samples.partition_point(|s| s.clock <= now + RECENT / 4.0);
    let shown = &samples[from..to];
    let read = |value: fn(&Sample) -> f32| -> Vec<(f32, f32)> {
        shown.iter().map(|s| (s.clock, value(s))).collect()
    };
    let one = |color, points| Curve {
        name: "valeur",
        color,
        points,
    };
    let at = |plot: Plot<'static>| Plot {
        cursor: Some(now),
        ..plot
    };
    let speed = read(|s| s.speed);
    at(plot("Vitesse", "m/s", (0.0, 25.0))).show(ui, &[one(BLUE, &speed)]);
    let steer = read(|s| s.steer);
    at(plot("Direction", "gauche −1, droite +1", (-1.0, 1.0))).show(ui, &[one(BLUE, &steer)]);
    let slip = read(|s| s.slip);
    at(plot("Glisse", "degrés", (-10.0, 10.0))).show(ui, &[one(BLUE, &slip)]);
    let (charge, boost) = (read(|s| s.charge), read(|s| s.boost));
    at(plot("Dérapage et boost", "s", (0.0, 2.0))).show(
        ui,
        &[
            Curve {
                name: "charge du dérapage",
                color: ORANGE,
                points: &charge,
            },
            Curve {
                name: "boost restant",
                color: GREEN,
                points: &boost,
            },
        ],
    );
    ui.weak(format!(
        "De {:.1} à {:.1} s. Le trait vertical est l'instant affiché.",
        shown.first().map_or(0.0, |s| s.clock),
        shown.last().map_or(0.0, |s| s.clock)
    ));
}

fn over_laps(ui: &mut Ui, telemetry: &Telemetry, chosen: &mut [usize; 2]) {
    let laps = telemetry.laps();
    if laps.len() < 2 {
        ui.label("Il faut au moins deux tours commencés.");
        return;
    }
    let samples = telemetry.samples();
    if chosen[0] == chosen[1] || chosen.iter().any(|lap| *lap >= laps.len()) {
        *chosen = [laps.len() - 1, laps.len() - 2];
    }
    for (name, lap) in ["Tour", "Référence"].into_iter().zip(&mut *chosen) {
        ui.horizontal(|ui| {
            ui.label(name);
            for (number, range) in laps.iter().enumerate() {
                let part = &samples[range.clone()];
                let time = part[part.len() - 1].clock - part[0].clock;
                ui.selectable_value(lap, number, format!("{} ({time:.2} s)", number + 1));
            }
        });
    }
    let [lap, reference] = chosen.map(|lap| &samples[laps[lap].clone()]);
    let read = |part: &[Sample], value: fn(&Sample) -> f32| -> Vec<(f32, f32)> {
        part.iter().map(|s| (s.distance, value(s))).collect()
    };
    let pair = |ui: &mut Ui, plot: Plot, value: fn(&Sample) -> f32| {
        let (a, b) = (read(lap, value), read(reference, value));
        let curve = |name, color, points| Curve {
            name,
            color,
            points,
        };
        plot.show(
            ui,
            &[curve("tour", BLUE, &a), curve("référence", ORANGE, &b)],
        );
    };
    pair(ui, plot("Vitesse", "m/s", (0.0, 25.0)), |s| s.speed);
    pair(ui, plot("Écart au centre", "m", (-3.0, 3.0)), |s| s.offset);
    let gains = gained(lap, reference);
    plot("Temps gagné sur la référence", "s", (-0.2, 0.2)).show(
        ui,
        &[Curve {
            name: "gain",
            color: GREEN,
            points: &gains,
        }],
    );
    ui.weak("Selon la distance depuis la ligne de départ.");
}

#[derive(Clone, Copy, Default, PartialEq)]
enum About {
    #[default]
    Everyone,
    Inspected,
}

fn events(
    mut panel: Panel,
    events: Res<Events>,
    inspected: Res<Inspected>,
    driving: Option<Res<Driving>>,
    mut about: Local<About>,
    mut search: Local<String>,
) -> Result {
    panel.window(Tool::Events, 380.0, |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut *about, About::Everyone, "Tous");
            ui.selectable_value(&mut *about, About::Inspected, "Kart inspecté");
            ui.add(egui::TextEdit::singleline(&mut *search).hint_text("Filtrer"));
        });
        let kart = driving.and_then(|d| inspected.among(d.race()));
        let wanted = super::tool::plain(&search);
        let lines: Vec<_> = events
            .iter()
            .filter(|e| match (*about, kart) {
                (About::Inspected, Some(kart)) => concerns(&e.event, kart),
                _ => true,
            })
            .map(|e| format!("{:8.3} s  {}", e.clock, tell(&e.event)))
            .filter(|line| super::tool::plain(line).contains(&wanted))
            .collect();
        long_list(ui, &lines, |ui, line| {
            ui.monospace(line);
        });
    })
}

/// Only lays out the lines on screen.
fn long_list<T>(ui: &mut Ui, lines: &[T], mut show: impl FnMut(&mut Ui, &T)) {
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .auto_shrink([false, true])
        .show_rows(ui, height, lines.len(), |ui, rows| {
            for line in &lines[rows] {
                show(ui, line);
            }
        });
}

/// Seconds between two readings of the numbers, which could not be read any faster.
const REFRESH: f32 = 0.1;

#[derive(SystemParam)]
struct Memory<'w> {
    entities: &'w Entities,
    meshes: Res<'w, Assets<Mesh>>,
    images: Res<'w, Assets<Image>>,
    diagnostics: Res<'w, DiagnosticsStore>,
}

fn performance(
    mut panel: Panel,
    metrics: Res<Metrics>,
    driving: Option<Res<Driving>>,
    time: Res<Time<Real>>,
    memory: Memory,
    mut commands: MessageWriter<Command>,
    mut read: Local<(f32, Option<super::metrics::Summary>)>,
) -> Result {
    let now = time.elapsed_secs();
    if read.1.is_none() || now - read.0 > REFRESH {
        *read = (now, metrics.summary());
    }
    let summary = read.1;
    panel.window(Tool::Performance, 460.0, |ui| {
        let (Some(summary), Some(driving)) = (summary, driving) else {
            ui.label("Mesures prises pendant une course seulement.");
            return;
        };
        let goal = budget(driving.race().grid().get());
        let frames = metrics.frames().enumerate();
        let recent = metrics.frames().len().saturating_sub(720);
        let times: Vec<_> = frames
            .skip(recent)
            .map(|(i, f)| (i as f32, f.total))
            .collect();
        Plot {
            marks: &[(goal, "objectif")],
            height: 90.0,
            ..plot("Temps par image", "ms", (0.0, goal * 1.5))
        }
        .show(
            ui,
            &[Curve {
                name: "image",
                color: BLUE,
                points: &times,
            }],
        );
        let ms = |value: f32| format!("{value:.2} ms");
        let rate = |value: f32| format!("{value:.2} ms  ({:.0} images/s)", 1e3 / value);
        let used = memory
            .diagnostics
            .get(&Sysinfo::PROCESS_MEM_USAGE)
            .and_then(|d| d.value());
        let mut lines = vec![
            ("Moyenne".to_owned(), rate(summary.average)),
            ("Médiane".into(), rate(summary.median)),
            ("99e centile".into(), rate(summary.slowest_1)),
            ("99,9e centile".into(), rate(summary.slowest_01)),
            ("Plus longue".into(), ms(summary.longest)),
            ("Mode debug".into(), ms(summary.debug)),
        ];
        let phases = Phase::ALL.map(|p| (p.name().into(), ms(summary.phases[p as usize])));
        lines.extend(phases);
        lines.extend([
            ("Ticks par image".into(), format!("{:.2}", summary.ticks)),
            (
                "Course non simulée".into(),
                format!("{:.2} s", metrics.dropped),
            ),
            (
                format!("Images au-delà de {goal:.2} ms"),
                metrics.slow_count.to_string(),
            ),
            (
                "Mémoire du jeu".into(),
                used.map_or("en attente".into(), |m| format!("{m:.2} Gio")),
            ),
            (
                "Entités, maillages, images".into(),
                format!(
                    "{}, {}, {}",
                    memory.entities.count_spawned(),
                    memory.meshes.len(),
                    memory.images.len()
                ),
            ),
        ]);
        table(ui, "mesures", lines);
        if ui.button("Remettre à zéro").clicked() {
            commands.write(Command::ClearMetrics);
        }
        ui.collapsing("Dernières images lentes", |ui| {
            for slow in metrics.slow() {
                ui.monospace(format!(
                    "{:8.1} s  {:6.2} ms  surtout : {}",
                    slow.at,
                    slow.frame.total,
                    slow.frame.longest().name()
                ));
            }
        });
    })
}

fn logs(mut panel: Panel, logs: Res<Logs>, mut search: Local<String>) -> Result {
    panel.window(Tool::Logs, 560.0, |ui| {
        ui.add(egui::TextEdit::singleline(&mut *search).hint_text("Filtrer"));
        let wanted = super::tool::plain(&search);
        let lines: Vec<_> = logs.with(|book| {
            let kept = book.iter().filter(|line| {
                super::tool::plain(&format!("{} {}", line.target, line.message)).contains(&wanted)
            });
            kept.cloned().collect()
        });
        long_list(ui, &lines, |ui, line| {
            let color = match line.level {
                Level::ERROR => Color32::LIGHT_RED,
                Level::WARN => Color32::YELLOW,
                _ => ui.visuals().text_color(),
            };
            let first = line.message.lines().next().unwrap_or_default();
            let text = format!("{:4}× {:5} {first}", line.count, line.level);
            let label = egui::Label::new(RichText::new(text).monospace().color(color)).truncate();
            ui.add(label)
                .on_hover_text(format!("{}\n{}", line.target, line.message));
        });
    })
}

#[derive(Default)]
struct Typing {
    line: String,
    past: Vec<String>,
    /// How far back in `past`.
    back: usize,
}

fn console(
    mut panel: Panel,
    mut replies: ResMut<Replies>,
    mut commands: MessageWriter<Command>,
    mut typing: Local<Typing>,
) -> Result {
    panel.window(Tool::Console, 520.0, |ui| {
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .auto_shrink([false, true])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in replies.iter() {
                    ui.monospace(line);
                }
            });
        let typing = &mut *typing;
        let field = egui::TextEdit::singleline(&mut typing.line)
            .hint_text("aide")
            .font(egui::TextStyle::Monospace)
            .lock_focus(true)
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        if field.lost_focus() && pressed(egui::Key::Enter) {
            let line = std::mem::take(&mut typing.line);
            commands.write_batch(replies.ask(&line));
            typing.past.push(line);
            typing.back = 0;
            field.request_focus();
        } else if field.has_focus() {
            let most = typing.past.len();
            let back = match (pressed(egui::Key::ArrowUp), pressed(egui::Key::ArrowDown)) {
                (true, _) => (typing.back + 1).min(most),
                (_, true) => typing.back.saturating_sub(1),
                _ => typing.back,
            };
            if back != typing.back {
                typing.back = back;
                let line = typing.past.get(most - back);
                typing.line = line.cloned().unwrap_or_default();
            }
        }
        if !typing.line.is_empty() {
            let follow = complete(&typing.line);
            if pressed(egui::Key::Tab)
                && let Some(first) = follow.first()
            {
                typing.line = format!("{first} ");
            }
            for line in follow.iter().take(8) {
                ui.weak(line);
            }
        }
    })
}

fn report(
    mut panel: Panel,
    replies: Res<Replies>,
    folders: Option<Res<Folders>>,
    mut commands: MessageWriter<Command>,
) -> Result {
    panel.window(Tool::Report, 420.0, |ui| {
        ui.label(CONTENTS);
        if let Some(folders) = folders {
            ui.monospace(folders.reports().display().to_string());
        }
        if ui.button("Enregistrer un rapport").clicked() {
            commands.write(Command::Report);
        }
        if let Some(last) = replies.iter().rfind(|line| line.starts_with("Rapport ")) {
            ui.label(last);
        }
    })
}

/// The view that follows a kart.
pub(super) fn view_of(views: &Query<(Entity, &View)>, kart: sim::KartId) -> Option<Entity> {
    let mut all = views.iter();
    all.find(|(_, view)| view.kart == kart).map(|(e, _)| e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_cameras_have_the_same_samples() {
        let mut app = App::new();
        app.register_required_components::<Camera, Msaa>();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Shader>()
            .add_plugins(plugin);
        let camera = app.world_mut().spawn(Camera2d).id();
        assert_eq!(app.world().get::<Msaa>(camera), Some(&Msaa::Off));
    }

    #[test]
    fn new_windows_wait_for_each_other_but_not_for_a_closed_interface() {
        let pass = |context: &egui::Context| {
            let mut output = context.run_ui(egui::RawInput::default(), |_| {});
            output.textures_delta.clear();
        };
        let first = egui::Context::default();
        (0..5).for_each(|_| pass(&first));
        assert!(turn(&first));
        pass(&first);
        assert!(!turn(&first));
        pass(&first);
        assert!(turn(&first));
        assert!(turn(&egui::Context::default()));
    }
}
