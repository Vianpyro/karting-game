//! What was chosen on this computer, kept between two runs.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowTheme, WindowThemeChanged};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::files;
use crate::texts::{Language, Texts};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputDisplay {
    #[default]
    Hidden,
    Shown,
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

/// In tenths of the loudest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct Volume(u8);

impl Default for Volume {
    fn default() -> Self {
        Self(8)
    }
}

impl Volume {
    const LOUDEST: u8 = 10;

    fn louder(self) -> Self {
        Self((self.0 + 1).min(Self::LOUDEST))
    }

    fn quieter(self) -> Self {
        Self(self.0.saturating_sub(1))
    }

    pub fn percent(self) -> u8 {
        self.0 * 10
    }

    /// What samples are multiplied by. Ears hear steps of a square as even.
    pub fn gain(self) -> f32 {
        (f32::from(self.0) / f32::from(Self::LOUDEST)).powi(2)
    }
}

/// From a file that anyone can edit.
impl From<u8> for Volume {
    fn from(percent: u8) -> Self {
        Self((percent / 10).min(Self::LOUDEST))
    }
}

impl From<Volume> for u8 {
    fn from(volume: Volume) -> Self {
        volume.percent()
    }
}

/// What the system asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct System {
    language: Language,
    theme: Theme,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Resource, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// None follows the system, like the theme.
    language: Option<Language>,
    theme: Option<Theme>,
    #[serde(skip)]
    system: System,
    pub inputs: InputDisplay,
    pub volume: Volume,
}

impl Settings {
    pub fn in_language(language: Language) -> Self {
        Self {
            language: Some(language),
            ..Self::default()
        }
    }

    pub fn language(&self) -> Language {
        self.language.unwrap_or(self.system.language)
    }

    pub fn theme(&self) -> Theme {
        self.theme.unwrap_or(self.system.theme)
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
        files::write(path, &text)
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
        settings.language = Some(settings.language().next());
    }
    if keys.just_pressed(KeyCode::F8) {
        settings.theme = Some(settings.theme().other());
    }
    if keys.just_pressed(KeyCode::F10) {
        settings.inputs = match settings.inputs {
            InputDisplay::Hidden => InputDisplay::Shown,
            InputDisplay::Shown => InputDisplay::Hidden,
        };
    }
    if keys.just_pressed(KeyCode::PageUp) {
        settings.volume = settings.volume.louder();
    }
    if keys.just_pressed(KeyCode::PageDown) {
        settings.volume = settings.volume.quieter();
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
    fn a_file_that_makes_no_sense_is_kept_aside() -> std::io::Result<()> {
        let temporary = Temporary::new("strange-settings");
        let path = temporary.0.join("settings.toml");
        files::write(&path, "language = 3")?;
        assert_eq!(Settings::read(&path), Settings::default());
        let kept = std::fs::read_to_string(path.with_extension("toml.illisible"))?;
        assert_eq!(kept, "language = 3");
        files::write(&path, "music = 3")?;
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
