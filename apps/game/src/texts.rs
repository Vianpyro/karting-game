//! What the game says, in each of its languages.

use bevy::prelude::Resource;
use protocol::invitation::EntryRefusal;
use serde::{Deserialize, Serialize};
use sim::{Driver, Governance, Items, LAPS, Quality, Readiness, Vehicle};
use sound::Layer;
use track::Name;

use crate::devices::{Device, DrivingMode, Half};
use crate::lobby::Deed;
use crate::menu::Page;
use crate::presence::{Course, Doing};
use crate::settings::{
    BackgroundSound, Detail, DiscordStatus, Headlights, InputDisplay, Moment, Preset, Previews,
    Rate, Rays, Row, SeenSounds, SoundShapes, Theme,
};
use crate::versions::Late;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Language {
    /// What something is called in this language.
    pub(crate) fn of(self, name: &Name) -> &str {
        match self {
            Self::English => &name.en,
            Self::French => &name.fr,
        }
    }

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

/// As the system of the player pastes.
const PASTE: &str = if cfg!(target_os = "macos") {
    "Cmd+V"
} else {
    "Ctrl+V"
};

/// Everything players read, except in the debug mode.
pub struct Texts {
    pub grid: fn(usize, usize) -> String,
    pub lap: fn(i32, i32, &str) -> String,
    pub ordinal: fn(usize) -> String,
    pub go: &'static str,
    pub drift: &'static str,
    pub brake: &'static str,
    pub accelerate: &'static str,
    pub lost: &'static str,
    /// The keys of a race that is seen again.
    pub film: &'static str,
    /// After a race: whether this player is ready for the next one, how many are, out of how many.
    pub next: fn(Readiness, usize, usize) -> String,
    pub volume: fn(u8) -> String,
    pub presence: fn(Doing) -> String,
    pub course: fn(Course) -> String,
    pub lobby: LobbyTexts,
    pub menu: MenuTexts,
}

/// The menu, except its settings.
pub struct LobbyTexts {
    pub play: &'static str,
    /// On the same tile, in a room.
    pub start: &'static str,
    /// On this tile for a guest, and beside each player who said it.
    pub vote: &'static str,
    pub ready: &'static str,
    pub countdown: fn(u8) -> String,
    pub warming_up: &'static str,
    pub online: &'static str,
    pub create: &'static str,
    pub join: &'static str,
    pub no_server: &'static str,
    pub settings: &'static str,
    /// The tile where players choose what they drive and who they are.
    pub garage: &'static str,
    pub room: &'static str,
    pub entering: &'static str,
    pub wait: fn(Wait) -> &'static str,
    pub refused: fn(EntryRefusal) -> &'static str,
    /// None when the server does not tell its version.
    pub late: fn(Option<Late>) -> &'static str,
    pub game_version: fn(&str) -> String,
    pub server_version: fn(&str) -> String,
    pub update: fn(&str) -> String,
    pub screens: fn(usize) -> String,
    pub leave_room: &'static str,
    /// Once the code is in the clipboard.
    pub copied: &'static str,
    pub code: &'static str,
    pub type_code: &'static str,
    pub change: &'static str,
    /// Over the step where the mode is chosen.
    pub mode: &'static str,
    pub grand_prix: &'static str,
    pub about_grand_prix: &'static str,
    pub tracks: fn(usize) -> String,
    /// On what players do not have yet.
    pub draft: &'static str,
    /// The shelves of the garage.
    pub karts: &'static str,
    pub drivers: &'static str,
    /// The button of the races that are over, and their screen.
    pub races: &'static str,
    pub no_races: &'static str,
    /// The button of the tracks of the players, and their screen.
    pub my_tracks: &'static str,
    /// The name of one, until it is changed.
    pub my_track: &'static str,
    /// On the card that makes one.
    pub new_track: &'static str,
    pub start_from: &'static str,
    pub small_loop: &'static str,
    pub deed: fn(Deed) -> &'static str,
    /// Over a track that cannot be raced.
    pub unready: &'static str,
    pub track_name: &'static str,
    pub type_name: &'static str,
    pub delete_track: &'static str,
    /// On the button that keeps a race for good, before and after.
    pub keep: &'static str,
    pub kept: &'static str,
    /// How many seconds ago.
    pub ago: fn(u64) -> String,
    pub vehicle: fn(Vehicle) -> &'static str,
    pub driver: fn(Driver) -> &'static str,
    pub quality: fn(Quality) -> &'static str,
    pub leave_game: &'static str,
    pub stay: &'static str,
    pub leave: &'static str,
    /// Before the keys that join.
    pub scan: &'static str,
    /// Under them.
    pub again: &'static str,
    /// When there are too many players for the whole line.
    pub scan_only: &'static str,
    pub no_phones: &'static str,
    pub device: fn(Device) -> &'static str,
    pub phone: &'static str,
    pub relayed_phone: &'static str,
    pub elsewhere: &'static str,
    pub driving: fn(DrivingMode) -> &'static str,
    pub without_place: &'static str,
    pub cap: fn(Cap) -> &'static str,
    pub hint: fn(Hint) -> &'static str,
}

/// What is printed on a key or a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Enter,
    Escape,
    Tab,
    Arrows,
    Cross,
    Space,
    RightShift,
    A,
    B,
    X,
    /// Of the page of a phone, as the next two.
    Ok,
    Close,
    More,
    Rb,
    Rt,
    /// Change how a player accelerates, on each half of the keyboard and on a gamepad.
    E,
    RightCtrl,
    /// Uses an item, as E and X do.
    RightAlt,
    Y,
    /// Of the mouse, on what the hint is about.
    Click,
    Paste,
}

/// What a key does, in the line at the bottom of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Play,
    PlayTogether,
    Vote,
    Ready,
    Download,
    ChangeRace,
    Garage,
    Karts,
    Drivers,
    Races,
    Tracks,
    OnlyHere,
    Watch,
    KeepRace,
    Create,
    Join,
    NoServer,
    Settings,
    LeaveRoom,
    CopyCode,
    PasteCode,
    Quit,
    Choose,
    Stay,
    HoldToLeave,
    Change,
    OtherPage,
    Close,
    Add,
    Erase,
    Back,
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
    pub(crate) detail: fn(Detail, Rays) -> &'static str,
    pub(crate) headlights: fn(Headlights) -> &'static str,
    pub inputs: fn(InputDisplay) -> &'static str,
    pub seen_sounds: fn(SeenSounds) -> &'static str,
    pub sound_shapes: fn(SoundShapes) -> &'static str,
    pub previews: fn(Previews) -> &'static str,
    pub discord: fn(DiscordStatus) -> &'static str,
    pub governance: fn(Governance) -> &'static str,
    pub items: fn(Items) -> &'static str,
    pub rate: fn(Rate) -> String,
    pub background_sound: fn(BackgroundSound) -> &'static str,
    pub system_card: &'static str,
    pub percent: fn(u8) -> String,
}

/// Why the race of a room has not started.
#[derive(Clone, Copy)]
pub enum Wait {
    ForEveryone,
    ForTheHost,
    ForTheNextRace,
}

static ENGLISH: Texts = Texts {
    grid: |karts, bots| match (karts, bots) {
        (1, _) => "1 kart".into(),
        (_, 0) => format!("{karts} karts"),
        (_, 1) => format!("{karts} karts, with 1 bot"),
        _ => format!("{karts} karts, with {bots} bots"),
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
    film: "Left and right: 5 s     Drift: camera     Esc or Select: back",
    next: |own, ready, players| match own {
        Readiness::Preparing => format!("Drift: ready for the next race ({ready}/{players})"),
        Readiness::Ready => format!("Ready! ({ready}/{players})"),
    },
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
    lobby: LobbyTexts {
        play: "Play here",
        start: "Start the race",
        vote: "Vote for it",
        ready: "Ready",
        countdown: |seconds| format!("Starts in {seconds}"),
        warming_up: "Warming up the engines",
        online: "Online",
        create: "Create",
        join: "Join",
        no_server: "No server",
        settings: "Settings",
        garage: "Garage",
        room: "Room",
        entering: "Entering the room…",
        wait: |wait| match wait {
            Wait::ForEveryone => "The race starts once everyone is ready",
            Wait::ForTheHost => "The host chooses the races and starts them",
            Wait::ForTheNextRace => "A race is being run. You play in the next one",
        },
        refused: |reason| match reason {
            EntryRefusal::UnknownRoom => "No room has this code",
            EntryRefusal::RoomFull => "This room is full",
            EntryRefusal::Busy => "The server is busy. Try again in a minute",
            EntryRefusal::Version => (ENGLISH.lobby.late)(None),
        },
        late: |late| match late {
            Some(Late::Game) => "Update your game to play online",
            Some(Late::Server) => "The server is out of date. Tell whoever hosts it",
            None => "The game and the server do not have the same version",
        },
        game_version: |version| format!("Game v{version}"),
        server_version: |version| format!("Server v{version}"),
        update: |version| format!("v{version} is out"),
        screens: |screens| match screens {
            1 => "1 screen".into(),
            _ => format!("{screens} screens"),
        },
        leave_room: "Leave",
        copied: "Code copied",
        code: "Code of the room",
        type_code: "Type the eight characters. The game enters with the last one.",
        karts: "Karts",
        drivers: "Drivers",
        races: "My races",
        no_races: "The last 20 races finished here will wait for you on this page.",
        my_tracks: "My tracks",
        my_track: "My track",
        new_track: "New track",
        start_from: "Start from",
        small_loop: "A small loop",
        deed: |deed| match deed {
            Deed::Race => "Race",
            Deed::Rename => "Rename",
            Deed::Copy => "Copy",
            Deed::Delete => "Delete",
        },
        unready: "This track cannot be raced yet",
        track_name: "Name of the track",
        type_name: "Type it on the keyboard, then press Enter",
        delete_track: "Delete this track?",
        keep: "Keep",
        kept: "Kept",
        ago: |seconds| match seconds {
            0..60 => "just now".into(),
            60..3_600 => format!("{} min ago", seconds / 60),
            3_600..86_400 => format!("{} h ago", seconds / 3_600),
            86_400..172_800 => "1 day ago".into(),
            _ => format!("{} days ago", seconds / 86_400),
        },
        vehicle: |vehicle| match vehicle {
            Vehicle::Clockwork => "Wind-up",
            Vehicle::Soapbox => "Soapbox",
            Vehicle::Racer => "Racer",
            Vehicle::Tractor => "Tractor",
        },
        driver: |driver| match driver {
            Driver::Helmet => "Helmet",
            Driver::Aviator => "Goggles",
            Driver::Chef => "Chef",
            Driver::Crown => "Crown",
            Driver::Beanie => "Beanie",
            Driver::Straw => "Straw",
            Driver::Buns => "Buns",
            Driver::Curls => "Curls",
            Driver::Wizard => "Wizard",
            Driver::Propeller => "Propeller",
        },
        quality: |quality| match quality {
            Quality::Speed => "Speed",
            Quality::Acceleration => "Acceleration",
            Quality::Handling => "Handling",
            Quality::OffRoad => "Off the road",
            Quality::Weight => "Weight",
        },
        leave_game: "Leave the game?",
        change: "Change",
        mode: "Mode",
        grand_prix: "Grand Prix",
        about_grand_prix: "Among friends",
        tracks: |tracks| match tracks {
            1 => "1 track".into(),
            _ => format!("{tracks} tracks"),
        },
        draft: "Draft",
        stay: "Stay",
        leave: "Leave",
        scan: "Scan with a phone, or press",
        again: "Press again: ready. Hold: leave",
        scan_only: "Scan to play",
        no_phones: "Phones: the server cannot be reached",
        device: |device| match device {
            Device::Keyboard(Half::Left) => "Left keyboard",
            Device::Keyboard(Half::Right) => "Right keyboard",
            Device::Gamepad(_) => "Gamepad",
        },
        phone: "Phone",
        relayed_phone: "Phone, by the server",
        elsewhere: "Other screen",
        driving: |driving| match driving {
            DrivingMode::Automatic => "auto driving",
            DrivingMode::Manual => "manual driving",
        },
        without_place: "no place yet",
        cap: |cap| match cap {
            Cap::Enter => "Enter",
            Cap::Escape => "Esc",
            Cap::Tab => "Tab",
            Cap::Arrows => "Arrows",
            Cap::Cross => "D-pad",
            Cap::Space => "Space",
            Cap::RightShift => "Right Shift",
            Cap::A => "A",
            Cap::B => "B",
            Cap::X => "X",
            Cap::Ok => "OK",
            Cap::Close => "×",
            Cap::More => "•••",
            Cap::Rb => "RB",
            Cap::Rt => "RT",
            Cap::E => "E",
            Cap::RightCtrl => "Right Ctrl",
            Cap::RightAlt => "Right Alt",
            Cap::Y => "Y",
            Cap::Click => "Click",
            Cap::Paste => PASTE,
        },
        hint: |hint| match hint {
            Hint::Play => "Starts a race on this screen",
            Hint::PlayTogether => "Starts the race for the whole room",
            Hint::Vote => "Votes for this track",
            Hint::Download => "Opens the page of the new version",
            Hint::Ready => "Tells that you are ready, or takes it back",
            Hint::ChangeRace => "Change",
            Hint::Garage => "Changes your kart and your driver",
            Hint::Karts => "Karts",
            Hint::Drivers => "Drivers",
            Hint::Races => "My races",
            Hint::Tracks => "Makes tracks, and races on them",
            Hint::OnlyHere => "Leave the room to race on it",
            Hint::Watch => "Watch",
            Hint::KeepRace => "Keep or not",
            Hint::Create => "Opens a room for your friends, each at home",
            Hint::Join => "Enters the room of a friend with its code",
            Hint::NoServer => "The server cannot be reached",
            Hint::Settings => "Language, picture, sounds and speed",
            Hint::LeaveRoom => "Leaves the room",
            Hint::CopyCode => "Copies the code",
            Hint::PasteCode => "Pastes the code",
            Hint::Quit => "Leave the game",
            Hint::Choose => "Choose",
            Hint::Stay => "Stay",
            Hint::HoldToLeave => "held: leave",
            Hint::Change => "Change",
            Hint::OtherPage => "Other page",
            Hint::Close => "Close",
            Hint::Add => "Add",
            Hint::Erase => "Erase",
            Hint::Back => "Back",
        },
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
            Row::SeenSounds => "Sounds shown as dots",
            Row::SoundShapes => "Shapes of these dots",
            Row::Previews => "Animated previews",
            Row::Discord => "Discord status",
            Row::Governance => "Who chooses the races",
            Row::Items => "Item boxes",
            Row::Frames(Moment::Menus) => "Frames in the menus",
            Row::Frames(Moment::Race) => "Frames in a race",
            Row::Frames(Moment::Background) => "Frames in the background",
            Row::BackgroundSound => "Sound in the background",
            Row::Card => "Sound card",
            Row::Preset => "Preset",
            Row::Volume => "Volume",
            Row::Layer(layer) => match layer {
                Layer::Menu => "Menu sounds",
                Layer::Previews => "Menu previews",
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
        detail: |detail, rays| match (detail, rays) {
            // Kept from another graphics card.
            (Detail::Full, _) | (Detail::Traced, Rays::Unable) => "Real materials",
            (Detail::Traced, Rays::FromNextStart) => "Ray tracing, once the game restarts",
            (Detail::Traced, Rays::Ready) => "Ray tracing, experimental",
            (Detail::Plain, _) => "Plain colours, faster",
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
        seen_sounds: |shown| match shown {
            SeenSounds::Off => "Off",
            SeenSounds::All => "Of every kart",
            SeenSounds::OutOfSight => "Of karts out of sight",
        },
        sound_shapes: |shapes| match shapes {
            SoundShapes::Round => "All round",
            SoundShapes::OnePerSound => "One per sound",
        },
        previews: |previews| match previews {
            Previews::Moving => "On",
            Previews::Still => "Off",
        },
        discord: |status| match status {
            DiscordStatus::Shown => "Shown",
            DiscordStatus::Hidden => "Hidden",
        },
        governance: |governance| match governance {
            Governance::Together => "Everyone, by voting",
            Governance::Host => "The host",
        },
        items: |items| match items {
            Items::Out => "On the tracks",
            Items::PutAway => "Put away",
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
    grid: |karts, bots| match (karts, bots) {
        (1, _) => "1 kart".into(),
        (_, 0) => format!("{karts} karts"),
        (_, 1) => format!("{karts} karts, dont 1 bot"),
        _ => format!("{karts} karts, dont {bots} bots"),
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
    film: "Gauche et droite : 5 s     Dérapage : caméra     Échap ou Select : retour",
    next: |own, ready, players| match own {
        Readiness::Preparing => format!("Dérapage : prêt pour la suivante ({ready}/{players})"),
        Readiness::Ready => format!("Prêt ! ({ready}/{players})"),
    },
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
    lobby: LobbyTexts {
        play: "Jouer ici",
        start: "Lancer la course",
        vote: "Voter",
        ready: "Prêt",
        countdown: |seconds| format!("Départ dans {seconds}"),
        warming_up: "Les moteurs chauffent",
        online: "En ligne",
        create: "Créer",
        join: "Rejoindre",
        no_server: "Pas de serveur",
        settings: "Réglages",
        garage: "Garage",
        room: "Salon",
        entering: "Connexion au salon…",
        wait: |wait| match wait {
            Wait::ForEveryone => "La course part quand tout le monde est prêt",
            Wait::ForTheHost => "L'hôte choisit les courses et les lance",
            Wait::ForTheNextRace => "Une course est en cours. Vous jouerez la prochaine",
        },
        refused: |reason| match reason {
            EntryRefusal::UnknownRoom => "Aucun salon n'a ce code",
            EntryRefusal::RoomFull => "Ce salon est complet",
            EntryRefusal::Busy => "Le serveur est occupé. Réessayez dans une minute",
            EntryRefusal::Version => (FRENCH.lobby.late)(None),
        },
        late: |late| match late {
            Some(Late::Game) => "Mettez le jeu à jour pour jouer en ligne",
            Some(Late::Server) => "Le serveur est en retard. Prévenez qui l'héberge",
            None => "Le jeu et le serveur n'ont pas la même version",
        },
        game_version: |version| format!("Jeu v{version}"),
        server_version: |version| format!("Serveur v{version}"),
        update: |version| format!("v{version} disponible"),
        screens: |screens| match screens {
            1 => "1 écran".into(),
            _ => format!("{screens} écrans"),
        },
        leave_room: "Quitter",
        copied: "Code copié",
        code: "Code du salon",
        type_code: "Tapez les huit caractères. Le jeu entre dès le dernier.",
        karts: "Karts",
        drivers: "Pilotes",
        races: "Mes courses",
        no_races: "Les 20 dernières courses finies ici t’attendront sur cette page.",
        my_tracks: "Mes pistes",
        my_track: "Ma piste",
        new_track: "Nouvelle piste",
        start_from: "Partir de",
        small_loop: "Une petite boucle",
        deed: |deed| match deed {
            Deed::Race => "Rouler",
            Deed::Rename => "Renommer",
            Deed::Copy => "Copier",
            Deed::Delete => "Supprimer",
        },
        unready: "Cette piste n’est pas encore prête",
        track_name: "Nom de la piste",
        type_name: "Écris-le au clavier, puis appuie sur Entrée",
        delete_track: "Supprimer cette piste ?",
        keep: "Garder",
        kept: "Gardée",
        ago: |seconds| match seconds {
            0..60 => "à l’instant".into(),
            60..3_600 => format!("il y a {} min", seconds / 60),
            3_600..86_400 => format!("il y a {} h", seconds / 3_600),
            86_400..172_800 => "il y a 1 jour".into(),
            _ => format!("il y a {} jours", seconds / 86_400),
        },
        vehicle: |vehicle| match vehicle {
            Vehicle::Clockwork => "Mécanique",
            Vehicle::Soapbox => "Caisse à savon",
            Vehicle::Racer => "Bolide",
            Vehicle::Tractor => "Tracteur",
        },
        driver: |driver| match driver {
            Driver::Helmet => "Casque",
            Driver::Aviator => "Lunettes",
            Driver::Chef => "Toque",
            Driver::Crown => "Couronne",
            Driver::Beanie => "Bonnet",
            Driver::Straw => "Paille",
            Driver::Buns => "Macarons",
            Driver::Curls => "Boucles",
            Driver::Wizard => "Magie",
            Driver::Propeller => "Hélice",
        },
        quality: |quality| match quality {
            Quality::Speed => "Vitesse",
            Quality::Acceleration => "Accélération",
            Quality::Handling => "Maniabilité",
            Quality::OffRoad => "Hors piste",
            Quality::Weight => "Poids",
        },
        leave_game: "Quitter le jeu ?",
        change: "Changer",
        mode: "Mode",
        grand_prix: "Grand Prix",
        about_grand_prix: "Entre amis",
        tracks: |tracks| match tracks {
            1 => "1 piste".into(),
            _ => format!("{tracks} pistes"),
        },
        draft: "En chantier",
        stay: "Rester",
        leave: "Quitter",
        scan: "Scannez avec un téléphone, ou appuyez sur",
        again: "Rappuyez : prêt. Maintenez : partir",
        scan_only: "Scannez pour jouer",
        no_phones: "Téléphones : serveur injoignable",
        device: |device| match device {
            Device::Keyboard(Half::Left) => "Clavier gauche",
            Device::Keyboard(Half::Right) => "Clavier droit",
            Device::Gamepad(_) => "Manette",
        },
        phone: "Téléphone",
        relayed_phone: "Téléphone, serveur",
        elsewhere: "Autre écran",
        driving: |driving| match driving {
            DrivingMode::Automatic => "conduite auto",
            DrivingMode::Manual => "conduite manuelle",
        },
        without_place: "sans place",
        cap: |cap| match cap {
            Cap::Enter => "Entrée",
            Cap::Escape => "Échap",
            Cap::Tab => "Tab",
            Cap::Arrows => "Flèches",
            Cap::Cross => "Croix",
            Cap::Space => "Espace",
            Cap::RightShift => "Maj droite",
            Cap::A => "A",
            Cap::B => "B",
            Cap::X => "X",
            Cap::Ok => "OK",
            Cap::Close => "×",
            Cap::More => "•••",
            Cap::Rb => "RB",
            Cap::Rt => "RT",
            Cap::E => "E",
            Cap::RightCtrl => "Ctrl droite",
            Cap::RightAlt => "Alt droite",
            Cap::Y => "Y",
            Cap::Click => "Clic",
            Cap::Paste => PASTE,
        },
        hint: |hint| match hint {
            Hint::Play => "Lance une course sur cet écran",
            Hint::PlayTogether => "Lance la course pour tout le salon",
            Hint::Vote => "Vote pour cette piste",
            Hint::Download => "Ouvre la page de la nouvelle version",
            Hint::Ready => "Vous êtes prêt, ou plus tout à fait",
            Hint::ChangeRace => "Changer",
            Hint::Garage => "Change de kart et de pilote",
            Hint::Karts => "Karts",
            Hint::Drivers => "Pilotes",
            Hint::Races => "Mes courses",
            Hint::Tracks => "Crée des pistes et roule dessus",
            Hint::OnlyHere => "Quitte le salon pour y rouler",
            Hint::Watch => "Regarder",
            Hint::KeepRace => "Garder ou non",
            Hint::Create => "Ouvre un salon pour vos amis, chacun chez soi",
            Hint::Join => "Entre dans le salon d'un ami avec son code",
            Hint::NoServer => "Le serveur est injoignable",
            Hint::Settings => "Langue, image, sons et vitesse",
            Hint::LeaveRoom => "Quitte le salon",
            Hint::CopyCode => "Copie le code",
            Hint::PasteCode => "Colle le code",
            Hint::Quit => "Quitter le jeu",
            Hint::Choose => "Choisir",
            Hint::Stay => "Rester",
            Hint::HoldToLeave => "maintenu : quitter",
            Hint::Change => "Régler",
            Hint::OtherPage => "Autre page",
            Hint::Close => "Fermer",
            Hint::Add => "Ajouter",
            Hint::Erase => "Effacer",
            Hint::Back => "Retour",
        },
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
            Row::SeenSounds => "Sons montrés par des points",
            Row::SoundShapes => "Formes de ces points",
            Row::Previews => "Aperçus animés",
            Row::Discord => "Statut Discord",
            Row::Governance => "Qui choisit les courses",
            Row::Items => "Boîtes à objets",
            Row::Frames(Moment::Menus) => "Images dans les menus",
            Row::Frames(Moment::Race) => "Images en course",
            Row::Frames(Moment::Background) => "Images en arrière-plan",
            Row::BackgroundSound => "Son en arrière-plan",
            Row::Card => "Carte son",
            Row::Preset => "Préréglage",
            Row::Volume => "Volume général",
            Row::Layer(layer) => match layer {
                Layer::Menu => "Sons du menu",
                Layer::Previews => "Aperçus du menu",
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
        detail: |detail, rays| match (detail, rays) {
            // Kept from another graphics card.
            (Detail::Full, _) | (Detail::Traced, Rays::Unable) => "Vraies matières",
            (Detail::Traced, Rays::FromNextStart) => "Ray tracing, au prochain lancement",
            (Detail::Traced, Rays::Ready) => "Ray tracing, expérimental",
            (Detail::Plain, _) => "Couleurs unies, plus rapide",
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
        seen_sounds: |shown| match shown {
            SeenSounds::Off => "Non",
            SeenSounds::All => "De tous les karts",
            SeenSounds::OutOfSight => "Des karts hors de vue",
        },
        sound_shapes: |shapes| match shapes {
            SoundShapes::Round => "Toujours rondes",
            SoundShapes::OnePerSound => "Une par son",
        },
        previews: |previews| match previews {
            Previews::Moving => "Oui",
            Previews::Still => "Non",
        },
        discord: |status| match status {
            DiscordStatus::Shown => "Affiché",
            DiscordStatus::Hidden => "Masqué",
        },
        governance: |governance| match governance {
            Governance::Together => "Tous, en votant",
            Governance::Host => "L'hôte",
        },
        items: |items| match items {
            Items::Out => "Sur les circuits",
            Items::PutAway => "Rangées",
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
    fn one_screen_is_written_without_an_s() {
        let screens = |texts: &Texts| [1, 2].map(texts.lobby.screens);
        assert_eq!(screens(&ENGLISH), ["1 screen", "2 screens"]);
        assert_eq!(screens(&FRENCH), ["1 écran", "2 écrans"]);
        let tracks = |texts: &Texts| [1, 2].map(texts.lobby.tracks);
        assert_eq!(tracks(&ENGLISH), ["1 track", "2 tracks"]);
        assert_eq!(tracks(&FRENCH), ["1 piste", "2 pistes"]);
    }

    #[test]
    fn a_track_has_a_name_in_each_language() {
        let name = Name {
            en: "The house".into(),
            fr: "La maison".into(),
        };
        let names = [Language::English, Language::French].map(|language| language.of(&name));
        assert_eq!(names, ["The house", "La maison"]);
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
            let [left, right] = halves.map(texts.lobby.device);
            let gamepad = (texts.lobby.device)(gamepad);
            assert!(left != right && right != gamepad && gamepad != left);
            assert!(![left, right, gamepad].contains(&texts.lobby.phone));
        }
    }
}
