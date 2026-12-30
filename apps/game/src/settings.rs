//! What was chosen on this computer, kept between two runs.

mod card;
mod frames;
mod levels;
mod picture;
mod seen;

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowTheme, WindowThemeChanged};
use directories::ProjectDirs;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use sim::{Governance, Items, Wish};
use sound::Layer;

pub use card::Card;
pub use frames::{Focus, Frames, Moment, Rate};
pub use levels::{Levels, Preset, Volume};
pub(crate) use picture::Rays;
pub use picture::{Detail, Headlights, Look};
pub use seen::{SeenSounds, SoundShapes};

use crate::choice::Choice;
use crate::files;
use crate::texts::{Language, Texts};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputDisplay {
    #[default]
    Hidden,
    Shown,
}

impl InputDisplay {
    fn other(self) -> Self {
        match self {
            Self::Hidden => Self::Shown,
            Self::Shown => Self::Hidden,
        }
    }
}

/// Whether the race behind the menu plays in the tile that is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Previews {
    #[default]
    Moving,
    Still,
}

impl Previews {
    fn other(self) -> Self {
        match self {
            Self::Moving => Self::Still,
            Self::Still => Self::Moving,
        }
    }
}

/// Whether Discord tells friends about the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiscordStatus {
    #[default]
    Shown,
    Hidden,
}

impl DiscordStatus {
    fn other(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

/// The sound while another window has the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundSound {
    #[default]
    Muted,
    Heard,
}

impl BackgroundSound {
    fn other(self) -> Self {
        match self {
            Self::Muted => Self::Heard,
            Self::Heard => Self::Muted,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    fn other(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

impl From<WindowTheme> for Theme {
    fn from(theme: WindowTheme) -> Self {
        match theme {
            WindowTheme::Light => Self::Light,
            WindowTheme::Dark => Self::Dark,
        }
    }
}

/// What the system asks for, and what it can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct System {
    language: Language,
    theme: Theme,
    rays: Rays,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Resource, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// What was raced last. One that this version does not know counts as none.
    #[serde(deserialize_with = "known", skip_serializing_if = "Option::is_none")]
    pub(crate) last: Option<Choice>,
    /// The vehicle and the driver of the first player who holds a device here.
    #[serde(deserialize_with = "known")]
    pub(crate) mine: Wish,
    /// None follows the system, like the theme.
    language: Option<Language>,
    theme: Option<Theme>,
    #[serde(skip)]
    system: System,
    pub detail: Detail,
    pub headlights: Headlights,
    pub inputs: InputDisplay,
    pub seen_sounds: SeenSounds,
    pub sound_shapes: SoundShapes,
    pub previews: Previews,
    pub discord: DiscordStatus,
    /// In the rooms of which this computer is the host.
    pub governance: Governance,
    /// The same.
    pub items: Items,
    pub frames: Frames,
    pub background_sound: BackgroundSound,
    /// None for the one the system chooses.
    pub card: Option<Card>,
    pub volume: Volume,
    pub levels: Levels,
}

fn known<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Kept<T> {
        Known(T),
        Unknown(IgnoredAny),
    }
    Ok(match Kept::deserialize(from)? {
        Kept::Known(kept) => kept,
        Kept::Unknown(_) => T::default(),
    })
}

/// The choice some places after this one, in a circle.
fn turned<T: Copy + PartialEq>(all: &[T], now: T, by: i8) -> T {
    let at = all.iter().position(|other| *other == now).unwrap_or(0);
    let next = at as isize + isize::from(by);
    all[next.rem_euclid(all.len() as isize) as usize]
}

/// A line of the screen of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Language,
    Theme,
    Detail,
    Headlights,
    Inputs,
    SeenSounds,
    SoundShapes,
    Previews,
    Discord,
    Governance,
    Items,
    Frames(Moment),
    BackgroundSound,
    Card,
    Preset,
    Volume,
    Layer(Layer),
}

impl Row {
    /// The others are choices.
    pub(crate) fn has_slider(self) -> bool {
        matches!(self, Self::Volume | Self::Layer(_))
    }
}

impl Settings {
    /// One step up or down. The cards are those plugged in now.
    pub fn turn(&mut self, row: Row, by: i8, cards: &[Card]) {
        match row {
            Row::Language => self.language = Some(self.language().next()),
            Row::Theme => self.theme = Some(self.theme().other()),
            Row::Detail => self.detail = turned(Detail::offered(self.system.rays), self.detail, by),
            Row::Headlights => self.headlights = turned(&Headlights::ALL, self.headlights, by),
            Row::Inputs => self.inputs = self.inputs.other(),
            Row::SeenSounds => self.seen_sounds = turned(&SeenSounds::ALL, self.seen_sounds, by),
            Row::SoundShapes => self.sound_shapes = self.sound_shapes.other(),
            Row::Previews => self.previews = self.previews.other(),
            Row::Discord => self.discord = self.discord.other(),
            Row::Governance => {
                self.governance = match self.governance {
                    Governance::Together => Governance::Host,
                    Governance::Host => Governance::Together,
                }
            }
            Row::Items => {
                self.items = match self.items {
                    Items::Out => Items::PutAway,
                    Items::PutAway => Items::Out,
                }
            }
            Row::Frames(moment) => self.frames.turn(moment, by),
            Row::BackgroundSound => self.background_sound = self.background_sound.other(),
            Row::Card => self.card = card::turn(self.card.as_ref(), cards, by),
            Row::Preset => self.levels = Preset::turn(&self.levels, by).levels(),
            Row::Volume => self.volume = self.volume.turn(by),
            Row::Layer(layer) => self.levels.turn(layer, by),
        }
    }

    /// Somewhere from 0 to 1 on its slider. Nothing for a line without one.
    pub fn put(&mut self, row: Row, share: f32) {
        match row {
            Row::Volume => self.volume = Volume::at(share),
            Row::Layer(layer) => self.levels.put(layer, share),
            _ => {}
        }
    }

    /// Where its slider is, from 0 to 1. None for a line without one.
    pub fn share(&self, row: Row) -> Option<f32> {
        match row {
            Row::Volume => Some(self.volume.share()),
            Row::Layer(layer) => Some(self.levels.share(layer)),
            _ => None,
        }
    }

    /// What samples are multiplied by.
    pub fn gain(&self, focus: Focus) -> f32 {
        match (focus, self.background_sound) {
            (Focus::Elsewhere, BackgroundSound::Muted) => 0.0,
            _ => self.volume.gain(),
        }
    }

    pub fn in_language(language: Language) -> Self {
        Self {
            language: Some(language),
            ..Self::default()
        }
    }

    pub fn in_theme(self, theme: Theme) -> Self {
        Self {
            theme: Some(theme),
            ..self
        }
    }

    pub fn language(&self) -> Language {
        self.language.unwrap_or(self.system.language)
    }

    pub fn theme(&self) -> Theme {
        self.theme.unwrap_or(self.system.theme)
    }

    pub fn look(&self) -> Look {
        Look::of(self.theme(), self.detail)
    }

    pub(crate) fn rays(&self) -> Rays {
        self.system.rays
    }

    pub(crate) fn find_rays(&mut self, rays: Rays) {
        self.system.rays = rays;
    }

    pub fn texts(&self) -> &'static Texts {
        self.language().texts()
    }

    fn read(path: &Path) -> Self {
        let text = files::read(path).unwrap_or_else(|e| {
            error!("the settings cannot be read: {e}");
            None
        });
        toml::from_str(&text.unwrap_or_default()).unwrap_or_else(|e| {
            error!("the settings cannot be understood: {e}");
            match files::set_aside(path) {
                Ok(kept) => info!("they are kept as {}", kept.display()),
                Err(e) => error!("they cannot be kept: {e}"),
            }
            Self::default()
        })
    }

    fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        files::write(path, text.as_bytes())
    }
}

/// Where the settings are kept. Without it, they last as long as the game.
#[derive(Clone, Debug, Resource)]
pub struct SettingsFile(pub PathBuf);

impl SettingsFile {
    /// None when the system does not say where the player's files go.
    pub fn of_the_player() -> Option<Self> {
        let folders = ProjectDirs::from("", "", "grand-petit-prix")?;
        Some(Self(folders.config_dir().join("settings.toml")))
    }
}

pub fn plugin(app: &mut App) {
    if let Some(file) = app.world().get_resource::<SettingsFile>() {
        let mut settings = Settings::read(&file.0);
        settings.system.language = Language::preferred(sys_locale::get_locales());
        app.insert_resource(settings);
    }
    app.init_resource::<Settings>()
        .add_message::<WindowThemeChanged>()
        .add_systems(
            Update,
            (
                follow_system,
                change,
                save.run_if(resource_exists::<SettingsFile>.and_then(resource_changed::<Settings>)),
            )
                .chain(),
        );
}

fn follow_system(
    opened: Query<&Window, (Added<Window>, With<PrimaryWindow>)>,
    mut changed: MessageReader<WindowThemeChanged>,
    mut settings: ResMut<Settings>,
) {
    let first = opened.iter().filter_map(|window| window.window_theme);
    let now = first
        .chain(changed.read().map(|change| change.theme))
        .last();
    if let Some(theme) = now {
        // Nobody chose it, so there is nothing to save.
        settings.bypass_change_detection().system.theme = theme.into();
    }
}

fn change(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    if keys.just_pressed(KeyCode::F9) {
        settings.turn(Row::Language, 1, &[]);
    }
    if keys.just_pressed(KeyCode::F8) {
        settings.turn(Row::Theme, 1, &[]);
    }
    if keys.just_pressed(KeyCode::F10) {
        settings.turn(Row::Inputs, 1, &[]);
    }
    if keys.just_pressed(KeyCode::PageUp) {
        settings.volume = settings.volume.turn(1);
    }
    if keys.just_pressed(KeyCode::PageDown) {
        settings.volume = settings.volume.turn(-1);
    }
}

fn save(settings: Res<Settings>, file: Res<SettingsFile>) {
    if settings.is_added() {
        return;
    }
    if let Err(e) = settings.write(&file.0) {
        error!("the settings cannot be saved: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;

    #[test]
    fn the_last_race_is_kept_and_one_from_elsewhere_changes_nothing_else() {
        let file = Temporary::new("last-race");
        let mut offer = offer_of(3, Steps::OnlyChoices);
        offer.choose(2);
        let settings = Settings {
            last: Some(offer.choice()),
            ..Settings::in_language(Language::French)
        };
        settings.write(&file.0).unwrap();
        assert_eq!(Settings::read(&file.0), settings);
        let text = std::fs::read_to_string(&file.0).unwrap();
        assert!(
            text.contains("mode = \"grand-prix\"\ncup = \"c2\""),
            "{text}"
        );

        let later = text.replace("grand-prix", "campaign");
        std::fs::write(&file.0, later).unwrap();
        let unknown = Settings {
            last: None,
            ..settings
        };
        assert_eq!(Settings::read(&file.0), unknown);
    }

    #[test]
    fn the_kart_of_the_first_player_is_kept_unless_this_version_does_not_know_it() {
        let file = Temporary::new("mine");
        let settings = Settings {
            mine: Wish {
                vehicle: Some(sim::Vehicle::Tractor),
                driver: Some(sim::Driver::Wizard),
            },
            ..Settings::in_language(Language::French)
        };
        settings.write(&file.0).unwrap();
        assert_eq!(Settings::read(&file.0), settings);
        let text = std::fs::read_to_string(&file.0).unwrap();
        std::fs::write(&file.0, text.replace("Tractor", "Hovercraft")).unwrap();
        let unknown = Settings {
            mine: Wish::default(),
            ..settings
        };
        assert_eq!(Settings::read(&file.0), unknown);
    }

    struct Temporary(PathBuf);

    impl Temporary {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("karting-{name}-{}", std::process::id())))
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn game(path: &Path) -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(SettingsFile(path.into()))
            .add_plugins(plugin);
        app.update();
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    #[test]
    fn choices_are_found_again_by_the_next_run() {
        let temporary = Temporary::new("settings");
        let path = temporary.0.join("settings.toml");
        let mut first = game(&path);
        assert!(!path.exists(), "nothing was chosen");
        let before = first.world().resource::<Settings>().language();
        press(&mut first, KeyCode::F9);
        press(&mut first, KeyCode::F10);
        let second = game(&path);
        let found = second.world().resource::<Settings>();
        assert_eq!(found, first.world().resource::<Settings>());
        assert_eq!(found.language(), before.next());
        assert_eq!(found.inputs, InputDisplay::Shown);
        press(&mut first, KeyCode::F10);
        assert_eq!(Settings::read(&path).inputs, InputDisplay::Hidden);
    }

    #[test]
    fn the_theme_follows_the_system_until_one_is_chosen() {
        let temporary = Temporary::new("theme");
        let path = temporary.0.join("settings.toml");
        let mut app = game(&path);
        let theme = |app: &App| app.world().resource::<Settings>().theme();
        let window = Window {
            window_theme: Some(WindowTheme::Dark),
            ..default()
        };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.update();
        assert_eq!(theme(&app), Theme::Dark);
        let system = |app: &mut App, theme| {
            app.world_mut()
                .write_message(WindowThemeChanged { window, theme });
            app.update();
        };
        system(&mut app, WindowTheme::Light);
        assert_eq!(theme(&app), Theme::Light);
        assert!(!path.exists(), "nothing was chosen");
        press(&mut app, KeyCode::F8);
        assert_eq!(theme(&app), Theme::Dark);
        system(&mut app, WindowTheme::Light);
        assert_eq!(theme(&app), Theme::Dark);
        assert_eq!(Settings::read(&path).theme(), Theme::Dark);
    }

    #[test]
    fn the_volume_stays_between_silence_and_the_loudest() {
        let temporary = Temporary::new("volume");
        let path = temporary.0.join("settings.toml");
        let mut app = game(&path);
        let volume = |app: &App| app.world().resource::<Settings>().volume;
        assert_eq!(volume(&app).percent(), 80);
        press(&mut app, KeyCode::PageDown);
        assert_eq!(volume(&app).percent(), 70);
        assert_eq!(Settings::read(&path).volume.percent(), 70);
        (0..12).for_each(|_| press(&mut app, KeyCode::PageUp));
        assert_eq!((volume(&app).percent(), volume(&app).gain()), (100, 1.0));
        (0..12).for_each(|_| press(&mut app, KeyCode::PageDown));
        assert_eq!((volume(&app).percent(), volume(&app).gain()), (0, 0.0));
        assert_eq!(
            [Volume::from(255), Volume::from(57)].map(Volume::percent),
            [100, 50]
        );
    }

    #[test]
    fn choices_turn_in_a_circle() {
        use Headlights::{Auto, Everywhere, Off, Road};
        let turn = |now, by| turned(&Headlights::ALL, now, by);
        assert_eq!(
            [turn(Everywhere, -1), turn(Auto, 1), turn(Road, 1)],
            [Auto, Everywhere, Off]
        );
        let mut settings = Settings::default();
        let seen = [1, 1, 1, -1].map(|by| {
            settings.turn(Row::SeenSounds, by, &[]);
            settings.seen_sounds
        });
        use SeenSounds::{All, OutOfSight};
        assert_eq!(seen, [All, OutOfSight, SeenSounds::Off, OutOfSight]);
    }

    #[test]
    fn rays_are_only_offered_by_a_card_that_traces_them() {
        let turns = |rays| {
            let mut settings = Settings::default();
            settings.find_rays(rays);
            [1, 1, 1].map(|by| {
                settings.turn(Row::Detail, by, &[]);
                settings.detail
            })
        };
        use Detail::{Full, Plain, Traced};
        assert_eq!(turns(Rays::Unable), [Plain, Full, Plain]);
        assert_eq!(turns(Rays::FromNextStart), [Traced, Plain, Full]);
        assert_eq!(turns(Rays::Ready), [Traced, Plain, Full]);
    }

    #[test]
    fn sliders_put_a_line_where_they_are() {
        let mut settings = Settings::default();
        settings.put(Row::Volume, 0.32);
        settings.put(Row::Layer(Layer::Drift), 0.2);
        settings.put(Row::Preset, 0.9);
        assert_eq!(settings.volume.percent(), 30);
        assert_eq!(settings.volume.share(), 0.3);
        assert_eq!(settings.levels.percent(Layer::Drift), 30);
        assert_eq!(settings.levels.share(Layer::Drift), 0.2);
        assert_eq!(settings.levels.percent(Layer::Boosts), 100);
        settings.turn(Row::Preset, 1, &[]);
        assert_eq!(Preset::of(&settings.levels), Some(Preset::Tuned));
        assert_eq!(settings.share(Row::Volume), Some(0.3));
        assert_eq!(settings.share(Row::Layer(Layer::Drift)), Some(1.0 / 1.5));
        assert_eq!(settings.share(Row::Preset), None);
    }

    #[test]
    fn the_background_is_silent_unless_asked() {
        let mut settings = Settings::default();
        let heard = settings.volume.gain();
        assert_eq!(settings.gain(Focus::Here), heard);
        assert_eq!(settings.gain(Focus::Elsewhere), 0.0);
        settings.turn(Row::BackgroundSound, 1, &[]);
        assert_eq!(settings.gain(Focus::Elsewhere), heard);
        settings.turn(Row::BackgroundSound, 1, &[]);
        assert_eq!(settings.gain(Focus::Elsewhere), 0.0);
    }

    #[test]
    fn every_choice_is_found_again_in_the_file() {
        let temporary = Temporary::new("every-choice");
        let path = temporary.0.join("settings.toml");
        let cards = [Card {
            id: "alsa:headset".into(),
            name: "Headset".into(),
        }];
        let mut settings = Settings::default();
        let rows = [
            Row::Language,
            Row::Theme,
            Row::Detail,
            Row::Headlights,
            Row::Inputs,
            Row::SeenSounds,
            Row::SoundShapes,
            Row::Previews,
            Row::Discord,
            Row::Governance,
            Row::Items,
            Row::Frames(Moment::Menus),
            Row::Frames(Moment::Race),
            Row::Frames(Moment::Background),
            Row::BackgroundSound,
            Row::Card,
        ];
        for row in rows {
            let before = settings.clone();
            settings.turn(row, 1, &cards);
            assert_ne!(settings, before, "{row:?}");
        }
        assert_eq!(settings.card.as_ref(), cards.first());
        assert!(settings.write(&path).is_ok());
        assert_eq!(Settings::read(&path), settings);
    }

    #[test]
    fn a_file_that_makes_no_sense_is_kept_aside() -> std::io::Result<()> {
        let temporary = Temporary::new("strange-settings");
        let path = temporary.0.join("settings.toml");
        files::write(&path, b"language = 3")?;
        assert_eq!(Settings::read(&path), Settings::default());
        let kept = std::fs::read_to_string(path.with_extension("toml.illisible"))?;
        assert_eq!(kept, "language = 3");
        files::write(&path, b"music = 3")?;
        assert_eq!(Settings::read(&path), Settings::default());
        assert!(path.exists(), "a setting of a newer game is no error");
        Ok(())
    }

    #[test]
    fn the_player_has_a_file_of_their_own() {
        let file = SettingsFile::of_the_player();
        assert!(file.is_some_and(|f| f.0.ends_with("settings.toml")));
    }
}
