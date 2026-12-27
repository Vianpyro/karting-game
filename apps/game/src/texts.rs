//! What the game says, in each of its languages.

use bevy::prelude::Resource;
use protocol::invitation::EntryRefusal;
use serde::{Deserialize, Serialize};
use sim::LAPS;
use sound::Layer;

use crate::devices::{Acceleration, Device, Half};
use crate::menu::Page;
use crate::presence::{Course, Doing};
use crate::settings::{
    BackgroundSound, Detail, DiscordStatus, Headlights, InputDisplay, Moment, Preset, Rate, Row,
    Theme,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Language {
    /// The first language the system asks for that the game speaks.
    pub fn preferred(tags: impl IntoIterator<Item = String>) -> Self {
        let known = |tag: String| match tag.split(['-', '_', '.']).next() {
            Some("en") => Some(Self::English),
            Some("fr") => Some(Self::French),
            _ => None,
        };
        tags.into_iter().find_map(known).unwrap_or_default()
    }

    pub fn next(self) -> Self {
        match self {
            Self::English => Self::French,
            Self::French => Self::English,
        }
    }

    pub const fn texts(self) -> &'static Texts {
        match self {
            Self::English => &ENGLISH,
            Self::French => &FRENCH,
        }
    }
}

/// Everything players read, except in the debug mode.
pub struct Texts {
    pub help: &'static str,
    pub join: &'static str,
    pub scan: &'static str,
    pub no_phones: &'static str,
    pub rooms: &'static str,
    pub code: fn(&str) -> String,
    pub wrong_code: &'static str,
    pub entering: &'static str,
    pub warming_up: &'static str,
    pub room: fn(&str, Wait) -> String,
    pub refused: fn(EntryRefusal) -> String,
    pub grid: fn(usize, usize) -> String,
    pub resize: &'static str,
    pub elsewhere: &'static str,
    pub without_place: fn(&str) -> String,
    pub phone: &'static str,
    pub relayed_phone: &'static str,
    pub device: fn(Device) -> &'static str,
    pub accelerating: fn(&str, Acceleration) -> String,
    pub lap: fn(i32, i32, &str) -> String,
    pub ordinal: fn(usize) -> String,
    pub go: &'static str,
    pub drift: &'static str,
    pub brake: &'static str,
    pub accelerate: &'static str,
    pub lost: &'static str,
    pub volume: fn(u8) -> String,
    pub presence: fn(Doing) -> String,
    pub course: fn(Course) -> String,
    pub menu: MenuTexts,
}

/// The screen of the settings.
pub struct MenuTexts {
    pub(crate) page: fn(Page) -> &'static str,
    pub keys: &'static str,
    pub row: fn(Row) -> &'static str,
    /// None for levels that the player chose one by one.
    pub preset: fn(Option<Preset>) -> &'static str,
    /// The name of this language.
    pub language: &'static str,
    pub theme: fn(Theme) -> &'static str,
    pub(crate) detail: fn(Detail) -> &'static str,
    pub(crate) headlights: fn(Headlights) -> &'static str,
    pub inputs: fn(InputDisplay) -> &'static str,
    pub discord: fn(DiscordStatus) -> &'static str,
    pub rate: fn(Rate) -> String,
    pub background_sound: fn(BackgroundSound) -> &'static str,
    pub system_card: &'static str,
    pub percent: fn(u8) -> String,
}

/// Why the race of a room has not started.
#[derive(Clone, Copy)]
pub enum Wait {
    ForThisScreen,
    ForTheFirstScreen,
    ForTheNextRace,
}

static ENGLISH: Texts = Texts {
    help: "Keyboard, left half: WASD or ZQSD, drift with Space, acceleration or standings with E
Keyboard, right half: arrows, drift with right Shift, acceleration or standings with right Ctrl
Gamepad: stick, A and B, drift with R1, acceleration or standings with Y

Enter or Start to go, Escape to come back here, F11 for the full screen
F8 for the light or dark theme, F9 : Français, F10 to show what each driver presses
Page Up and Page Down for the volume, F1 for all the settings",
    join: "Press your drift button to play",
    scan: "Or scan with a phone",
    no_phones: "Phones: the server cannot be reached",
    rooms: "F2 to play online with friends, F4 to join them with their code",
    code: |typed| format!("Code of the room: {typed}_"),
    wrong_code: "This is not the code of a room. F4 to try again",
    entering: "Entering the room…",
    warming_up: "Warming up the engines…",
    room: |code, wait| {
        let wait = match wait {
            Wait::ForThisScreen => "you start the race",
            Wait::ForTheFirstScreen => "the first screen of the room starts the race",
            Wait::ForTheNextRace => "a race is being run, you will play in the next one",
        };
        format!("Room {code}: {wait}")
    },
    refused: |reason| {
        let reason = match reason {
            EntryRefusal::UnknownRoom => "No room has this code",
            EntryRefusal::RoomFull => "This room is full",
            EntryRefusal::Busy => "The server is busy, try again in a minute",
            EntryRefusal::Version => "The game and the server do not have the same version",
        };
        format!("{reason}. Escape to come back")
    },
    grid: |karts, bots| match (karts, bots) {
        (1, _) => "1 kart".into(),
        (_, 0) => format!("{karts} karts"),
        (_, 1) => format!("{karts} karts, with 1 bot"),
        _ => format!("{karts} karts, with {bots} bots"),
    },
    resize: "Up and Down to change",
    elsewhere: "on another screen",
    without_place: |controls| format!("{controls}, waiting for a place"),
    phone: "phone",
    relayed_phone: "phone, through the server",
    device: |device| match device {
        Device::Keyboard(Half::Left) => "keyboard, left half",
        Device::Keyboard(Half::Right) => "keyboard, right half",
        Device::Gamepad(_) => "gamepad",
    },
    accelerating: |device, acceleration| match acceleration {
        Acceleration::Automatic => format!("{device}, automatic acceleration"),
        Acceleration::Manual => format!("{device}, manual acceleration"),
    },
    lap: |lap, laps, clock| format!("Lap {lap}/{laps}   {clock}"),
    ordinal: |rank| {
        let ending = match (rank % 10, rank % 100) {
            (_, 11..=13) => "th",
            (1, _) => "st",
            (2, _) => "nd",
            (3, _) => "rd",
            _ => "th",
        };
        format!("{rank}{ending}")
    },
    go: "Go!",
    drift: "Drift",
    brake: "Brake",
    accelerate: "Gas",
    lost: "Connection lost…",
    volume: |percent| format!("Volume {percent}%"),
    presence: |doing| match doing {
        Doing::Lobby => "In the lobby".into(),
        Doing::Race { players: 1, .. } => "Racing · 1 player on this screen".into(),
        Doing::Race { players, .. } => format!("Racing · {players} players on this screen"),
        Doing::OnlineRace { players: 1, .. } => "Racing online · 1 player".into(),
        Doing::OnlineRace { players, .. } => format!("Racing online · {players} players"),
    },
    course: |course| match course {
        Course::Countdown => "About to start".into(),
        Course::Lap { lap, rank, karts } => {
            let rank = (ENGLISH.ordinal)(rank);
            format!("Lap {lap}/{LAPS} · {rank} of {karts}")
        }
        Course::Finished { rank, karts } => {
            format!("Finished {} of {karts}", (ENGLISH.ordinal)(rank))
        }
    },
    menu: MenuTexts {
        page: |page| match page {
            Page::Game => "Game",
            Page::Sound => "Sound",
        },
        keys: "Arrows or mouse to change, Tab for the other page, F1 or Escape to close",
        row: |row| match row {
            Row::Language => "Language",
            Row::Theme => "Theme",
            Row::Detail => "Picture",
            Row::Headlights => "Headlights at night",
            Row::Inputs => "What each driver presses",
            Row::Discord => "Discord status",
            Row::Frames(Moment::Menus) => "Frames in the menus",
            Row::Frames(Moment::Race) => "Frames in a race",
            Row::Frames(Moment::Background) => "Frames in the background",
            Row::BackgroundSound => "Sound in the background",
            Row::Card => "Sound card",
            Row::Preset => "Preset",
            Row::Volume => "Volume",
            Row::Layer(layer) => match layer {
                Layer::OwnEngine => "My engine",
                Layer::OtherEngines => "Other engines",
                Layer::Rolling => "Wheels on the road",
                Layer::Grains => "Grains of the ground",
                Layer::Drift => "Drifts",
                Layer::Boosts => "Boosts",
                Layer::Impacts => "Contacts and falls",
                Layer::Countdown => "Countdown",
                Layer::Laps => "Laps and finish",
                Layer::Echoes => "Echoes and walls",
                Layer::Tone => "Muffled or clear karts",
                Layer::Life => "Steady or lively karts",
            },
        },
        preset: |preset| match preset {
            Some(Preset::Tuned) => "Default",
            Some(Preset::Calm) => "Calm",
            Some(Preset::Engines) => "Engines",
            None => "My own",
        },
        language: "English",
        theme: |theme| match theme {
            Theme::Light => "Light",
            Theme::Dark => "Dark",
        },
        detail: |detail| match detail {
            Detail::Full => "Real materials",
            Detail::Plain => "Plain colours, faster",
        },
        headlights: |headlights| match headlights {
            Headlights::Everywhere => "On everything",
            Headlights::Road => "On the road only",
            Headlights::Off => "Off",
            Headlights::Auto => "Auto, to keep the frame rate",
        },
        inputs: |inputs| match inputs {
            InputDisplay::Hidden => "Hidden",
            InputDisplay::Shown => "Shown",
        },
        discord: |status| match status {
            DiscordStatus::Shown => "Shown",
            DiscordStatus::Hidden => "Hidden",
        },
        rate: |rate| match rate {
            Rate::Limited(hertz) => format!("{} per second", hertz.get()),
            Rate::Screen => "As the screen".into(),
            Rate::Unlimited => "No limit".into(),
        },
        background_sound: |sound| match sound {
            BackgroundSound::Muted => "Muted",
            BackgroundSound::Heard => "Heard",
        },
        system_card: "As the system",
        percent: |percent| format!("{percent}%"),
    },
};

static FRENCH: Texts = Texts {
    help: "Clavier, moitié gauche : ZQSD ou WASD, dérapage Espace, accélération ou classement E
Clavier, moitié droite : flèches, dérapage Maj droite, accélération ou classement Ctrl droit
Manette : stick, A et B, dérapage R1, accélération ou classement Y

Entrée ou Start pour partir, Échap pour revenir ici, F11 pour le plein écran
F8 pour le thème clair ou sombre, F9: English, F10 pour montrer ce que chaque pilote presse
Page précédente et Page suivante pour le volume, F1 pour tous les réglages",
    join: "Appuyez sur votre touche de dérapage pour jouer",
    scan: "Ou scannez avec un téléphone",
    no_phones: "Téléphones : serveur injoignable",
    rooms: "F2 pour jouer en ligne avec des amis, F4 pour les rejoindre avec leur code",
    code: |typed| format!("Code du salon : {typed}_"),
    wrong_code: "Ce n'est pas un code de salon. F4 pour recommencer",
    entering: "Connexion au salon…",
    warming_up: "Les moteurs chauffent…",
    room: |code, wait| {
        let wait = match wait {
            Wait::ForThisScreen => "vous lancez la course",
            Wait::ForTheFirstScreen => "le premier écran du salon lance la course",
            Wait::ForTheNextRace => "une course est en cours, vous jouerez la prochaine",
        };
        format!("Salon {code} : {wait}")
    },
    refused: |reason| {
        let reason = match reason {
            EntryRefusal::UnknownRoom => "Aucun salon n'a ce code",
            EntryRefusal::RoomFull => "Ce salon est complet",
            EntryRefusal::Busy => "Le serveur est occupé, réessayez dans une minute",
            EntryRefusal::Version => "Le jeu et le serveur n'ont pas la même version",
        };
        format!("{reason}. Échap pour revenir")
    },
    grid: |karts, bots| match (karts, bots) {
        (1, _) => "1 kart".into(),
        (_, 0) => format!("{karts} karts"),
        (_, 1) => format!("{karts} karts, dont 1 bot"),
        _ => format!("{karts} karts, dont {bots} bots"),
    },
    resize: "Haut et bas pour changer",
    elsewhere: "sur un autre écran",
    without_place: |controls| format!("{controls}, en attente d'une place"),
    phone: "téléphone",
    relayed_phone: "téléphone, par le serveur",
    device: |device| match device {
        Device::Keyboard(Half::Left) => "clavier, moitié gauche",
        Device::Keyboard(Half::Right) => "clavier, moitié droite",
        Device::Gamepad(_) => "manette",
    },
    accelerating: |device, acceleration| match acceleration {
        Acceleration::Automatic => format!("{device}, accélération automatique"),
        Acceleration::Manual => format!("{device}, accélération manuelle"),
    },
    lap: |lap, laps, clock| format!("Tour {lap}/{laps}   {clock}"),
    ordinal: |rank| match rank {
        1 => "1er".into(),
        _ => format!("{rank}e"),
    },
    go: "Partez !",
    drift: "Dérapage",
    brake: "Frein",
    accelerate: "Gaz",
    lost: "Connexion perdue…",
    volume: |percent| format!("Volume {percent} %"),
    presence: |doing| match doing {
        Doing::Lobby => "Dans le salon".into(),
        Doing::Race { players: 1, .. } => "En course · 1 joueur sur cet écran".into(),
        Doing::Race { players, .. } => format!("En course · {players} joueurs sur cet écran"),
        Doing::OnlineRace { players: 1, .. } => "En course en ligne · 1 joueur".into(),
        Doing::OnlineRace { players, .. } => format!("En course en ligne · {players} joueurs"),
    },
    course: |course| match course {
        Course::Countdown => "Départ imminent".into(),
        Course::Lap { lap, rank, karts } => {
            let rank = (FRENCH.ordinal)(rank);
            format!("Tour {lap}/{LAPS} · {rank} sur {karts}")
        }
        Course::Finished { rank, karts } => {
            format!("Arrivée : {} sur {karts}", (FRENCH.ordinal)(rank))
        }
    },
    menu: MenuTexts {
        page: |page| match page {
            Page::Game => "Jeu",
            Page::Sound => "Son",
        },
        keys: "Flèches ou souris pour régler, Tab pour l'autre page, F1 ou Échap pour fermer",
        row: |row| match row {
            Row::Language => "Langue",
            Row::Theme => "Thème",
            Row::Detail => "Image",
            Row::Headlights => "Phares de nuit",
            Row::Inputs => "Touches des pilotes",
            Row::Discord => "Statut Discord",
            Row::Frames(Moment::Menus) => "Images dans les menus",
            Row::Frames(Moment::Race) => "Images en course",
            Row::Frames(Moment::Background) => "Images en arrière-plan",
            Row::BackgroundSound => "Son en arrière-plan",
            Row::Card => "Carte son",
            Row::Preset => "Préréglage",
            Row::Volume => "Volume général",
            Row::Layer(layer) => match layer {
                Layer::OwnEngine => "Mon moteur",
                Layer::OtherEngines => "Moteurs des autres",
                Layer::Rolling => "Roulement",
                Layer::Grains => "Grains du sol",
                Layer::Drift => "Dérapages",
                Layer::Boosts => "Turbos",
                Layer::Impacts => "Chocs et chutes",
                Layer::Countdown => "Décompte",
                Layer::Laps => "Tours et arrivée",
                Layer::Echoes => "Échos et murs",
                Layer::Tone => "Karts feutrés ou clairs",
                Layer::Life => "Karts réguliers ou vivants",
            },
        },
        preset: |preset| match preset {
            Some(Preset::Tuned) => "Par défaut",
            Some(Preset::Calm) => "Calme",
            Some(Preset::Engines) => "Moteurs",
            None => "Personnel",
        },
        language: "Français",
        theme: |theme| match theme {
            Theme::Light => "Clair",
            Theme::Dark => "Sombre",
        },
        detail: |detail| match detail {
            Detail::Full => "Vraies matières",
            Detail::Plain => "Couleurs unies, plus rapide",
        },
        headlights: |headlights| match headlights {
            Headlights::Everywhere => "Sur tout",
            Headlights::Road => "Sur la route seulement",
            Headlights::Off => "Éteints",
            Headlights::Auto => "Auto, selon la fluidité",
        },
        inputs: |inputs| match inputs {
            InputDisplay::Hidden => "Cachées",
            InputDisplay::Shown => "Montrées",
        },
        discord: |status| match status {
            DiscordStatus::Shown => "Affiché",
            DiscordStatus::Hidden => "Masqué",
        },
        rate: |rate| match rate {
            Rate::Limited(hertz) => format!("{} par seconde", hertz.get()),
            Rate::Screen => "Comme l'écran".into(),
            Rate::Unlimited => "Sans limite".into(),
        },
        background_sound: |sound| match sound {
            BackgroundSound::Muted => "Coupé",
            BackgroundSound::Heard => "Gardé",
        },
        system_card: "Comme le système",
        percent: |percent| format!("{percent} %"),
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_known_language_of_the_system_is_used() {
        let of = |tags: &[&str]| Language::preferred(tags.iter().map(|tag| tag.to_string()));
        assert_eq!(of(&["fr-CA", "en-CA"]), Language::French);
        assert_eq!(of(&["de-DE", "fr_FR.UTF-8"]), Language::French);
        assert_eq!(of(&["en-GB", "fr"]), Language::English);
        assert_eq!(of(&["frr"]), Language::English);
        assert_eq!(of(&[]), Language::English);
        for language in [Language::English, Language::French] {
            assert_ne!(language.next(), language);
            assert_eq!(language.next().next(), language);
        }
    }

    #[test]
    fn ranks_are_written_as_each_language_does() {
        let ranks = [1, 2, 3, 4, 10, 11, 12, 13, 21];
        assert_eq!(
            ranks.map(ENGLISH.ordinal),
            [
                "1st", "2nd", "3rd", "4th", "10th", "11th", "12th", "13th", "21st"
            ]
        );
        assert_eq!([1, 2, 10].map(FRENCH.ordinal), ["1er", "2e", "10e"]);
    }

    #[test]
    fn friends_read_how_many_play() {
        let course = Course::Countdown;
        let races = [
            Doing::Race { players: 1, course },
            Doing::Race { players: 3, course },
            Doing::OnlineRace { players: 1, course },
            Doing::OnlineRace { players: 5, course },
        ];
        assert_eq!(
            races.map(ENGLISH.presence),
            [
                "Racing · 1 player on this screen",
                "Racing · 3 players on this screen",
                "Racing online · 1 player",
                "Racing online · 5 players"
            ]
        );
        assert_eq!(
            races.map(FRENCH.presence),
            [
                "En course · 1 joueur sur cet écran",
                "En course · 3 joueurs sur cet écran",
                "En course en ligne · 1 joueur",
                "En course en ligne · 5 joueurs"
            ]
        );
    }

    #[test]
    fn friends_read_how_far_the_race_is() {
        let (rank, karts) = (3, 10);
        let courses = [
            Course::Countdown,
            Course::Lap {
                lap: 2,
                rank,
                karts,
            },
            Course::Finished { rank, karts },
        ];
        assert_eq!(
            courses.map(ENGLISH.course),
            [
                "About to start",
                "Lap 2/3 · 3rd of 10",
                "Finished 3rd of 10"
            ]
        );
        assert_eq!(
            courses.map(FRENCH.course),
            [
                "Départ imminent",
                "Tour 2/3 · 3e sur 10",
                "Arrivée : 3e sur 10"
            ]
        );
    }

    #[test]
    fn karts_and_bots_are_counted() {
        let grids = [(1, 0), (1, 1), (2, 0), (2, 1), (10, 8)];
        assert_eq!(
            grids.map(|(karts, bots)| (ENGLISH.grid)(karts, bots)),
            [
                "1 kart",
                "1 kart",
                "2 karts",
                "2 karts, with 1 bot",
                "10 karts, with 8 bots"
            ]
        );
        assert_eq!(
            grids.map(|(karts, bots)| (FRENCH.grid)(karts, bots)),
            [
                "1 kart",
                "1 kart",
                "2 karts",
                "2 karts, dont 1 bot",
                "10 karts, dont 8 bots"
            ]
        );
    }

    #[test]
    fn devices_have_names_that_differ() {
        for texts in [&ENGLISH, &FRENCH] {
            let gamepad = Device::Gamepad(bevy::prelude::Entity::PLACEHOLDER);
            let halves = [Half::Left, Half::Right].map(Device::Keyboard);
            let [left, right] = halves.map(texts.device);
            let gamepad = (texts.device)(gamepad);
            assert!(left != right && right != gamepad && gamepad != left);
            assert!(![left, right, gamepad].contains(&texts.phone));
        }
    }
}
