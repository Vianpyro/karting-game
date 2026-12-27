//! What can be asked in the console, or by the windows.

use bevy::prelude::Message;

use super::preferences::Shown;
use super::tool::{Profile, Tool, plain};
use super::value::Value;

/// Observes only. What changes the race is in [`Action`], which released builds do not have.
#[derive(Clone, Debug, Message, PartialEq)]
pub enum Command {
    /// About the commands whose name or help holds this text.
    Help(String),
    Show(Tool, Shown),
    /// Pins a value, or takes it off.
    Pin(Value),
    Apply(Profile),
    /// By its place on the grid, from 0.
    Inspect(usize),
    Report,
    ClearMetrics,
    #[cfg(feature = "workshop")]
    Act(Action),
}

#[cfg(feature = "workshop")]
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Pause,
    Resume,
    /// Runs this many ticks, then pauses.
    Step(u32),
    Speed(f32),
    /// To this tick of the recording.
    Seek(usize),
    /// Plays the recording from here.
    Watch,
    /// Gives the wheel back to the players from here.
    TakeOver,
    Place {
        kart: usize,
        distance: f32,
    },
    /// Holds a kart still, or lets it go.
    Hold(usize),
    Tune(sim::Tuning),
    TuneOne(&'static sim::Knob, f32),
    Untune,
    ResetTuning,
    ExportTuning,
    Grid(sim::GridSize),
    Open(std::path::PathBuf),
    /// Reads the track file again, and starts the race again.
    ReloadTrack,
}

struct Entry {
    name: &'static str,
    usage: &'static str,
    help: &'static str,
    /// What the first word after the name may be.
    words: fn() -> Vec<&'static str>,
    read: fn(&[&str]) -> Option<Command>,
}

/// Players count from 1.
fn kart(word: &str) -> Option<usize> {
    word.parse::<usize>().ok()?.checked_sub(1)
}

#[cfg(feature = "workshop")]
fn number(word: &str) -> Option<f32> {
    let value: f32 = word.replace(',', ".").parse().ok()?;
    value.is_finite().then_some(value)
}

const ENTRIES: &[Entry] = &[
    Entry {
        name: "aide",
        usage: "aide [mot]",
        help: "Liste les commandes, ou celles qui parlent d'un mot.",
        words: Vec::new,
        read: |words| Some(Command::Help(words.join(" "))),
    },
    Entry {
        name: "outil",
        usage: "outil <nom> [toujours|debug|jamais]",
        help: "Montre ou cache un outil.",
        words: || Tool::ALL.iter().map(|t| t.describe().id).collect(),
        read: |words| match words {
            [id] => Some(Command::Show(Tool::find(id)?, Shown::WithDebug)),
            [id, shown] => {
                let mut all = Shown::ALL.into_iter();
                Some(Command::Show(
                    Tool::find(id)?,
                    all.find(|s| s.name() == *shown)?,
                ))
            }
            _ => None,
        },
    },
    Entry {
        name: "epingler",
        usage: "epingler <valeur>",
        help: "Garde une valeur à l'écran en tout temps, ou l'en retire.",
        words: || Value::ALL.iter().map(|value| value.id()).collect(),
        read: |words| match words {
            [id] => Some(Command::Pin(Value::find(&plain(id))?)),
            _ => None,
        },
    },
    Entry {
        name: "profil",
        usage: "profil <nom>",
        help: "Montre les outils d'un profil, et cache les autres.",
        words: || Profile::ALL.iter().map(|p| p.name()).collect(),
        read: |words| {
            let [name] = words else { return None };
            let mut all = Profile::ALL.iter();
            let found = all.find(|p| plain(p.name()) == plain(name))?;
            Some(Command::Apply(*found))
        },
    },
    Entry {
        name: "inspecter",
        usage: "inspecter <kart>",
        help: "Choisit le kart inspecté, par son numéro.",
        words: Vec::new,
        read: |words| match words {
            [id] => Some(Command::Inspect(kart(id)?)),
            _ => None,
        },
    },
    Entry {
        name: "rapport",
        usage: "rapport",
        help: "Enregistre un rapport, la course et la télémétrie.",
        words: Vec::new,
        read: |words| words.is_empty().then_some(Command::Report),
    },
    Entry {
        name: "mesurer",
        usage: "mesurer",
        help: "Remet les mesures de performances à zéro.",
        words: Vec::new,
        read: |words| words.is_empty().then_some(Command::ClearMetrics),
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "pause",
        usage: "pause",
        help: "Arrête la course.",
        words: Vec::new,
        read: |words| act(words.is_empty().then_some(Action::Pause)),
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "reprendre",
        usage: "reprendre",
        help: "Reprend la course.",
        words: Vec::new,
        read: |words| act(words.is_empty().then_some(Action::Resume)),
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "tick",
        usage: "tick [nombre]",
        help: "Avance d'un ou plusieurs ticks, puis reste en pause.",
        words: Vec::new,
        read: |words| match words {
            [] => act(Some(Action::Step(1))),
            [count] => act(count.parse().ok().filter(|n| *n > 0).map(Action::Step)),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "vitesse",
        usage: "vitesse <facteur>",
        help: "Ralentit ou accélère la course, de 0,05 à 4.",
        words: Vec::new,
        read: |words| match words {
            [speed] => act(number(speed).map(Action::Speed)),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "aller",
        usage: "aller <tick>",
        help: "Va à un tick déjà couru.",
        words: Vec::new,
        read: |words| match words {
            [tick] => act(tick.parse().ok().map(Action::Seek)),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "revoir",
        usage: "revoir",
        help: "Rejoue l'enregistrement à partir d'ici.",
        words: Vec::new,
        read: |words| act(words.is_empty().then_some(Action::Watch)),
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "conduire",
        usage: "conduire",
        help: "Rend la conduite aux joueurs à partir d'ici, et oublie la suite.",
        words: Vec::new,
        read: |words| act(words.is_empty().then_some(Action::TakeOver)),
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "placer",
        usage: "placer <kart> <distance>",
        help: "Pose un kart à l'arrêt au milieu de la route, à cette distance de la ligne.",
        words: Vec::new,
        read: |words| match words {
            [id, distance] => act(Some(Action::Place {
                kart: kart(id)?,
                distance: number(distance)?,
            })),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "figer",
        usage: "figer <kart>",
        help: "Immobilise un kart, ou le libère.",
        words: Vec::new,
        read: |words| match words {
            [id] => act(kart(id).map(Action::Hold)),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "regler",
        usage: "regler <nom> <valeur>",
        help: "Change un réglage de conduite.",
        words: || sim::KNOBS.iter().map(|k| k.name).collect(),
        read: |words| match words {
            [name, value] => {
                let knob = sim::KNOBS.iter().find(|k| k.name == *name)?;
                act(Some(Action::TuneOne(knob, number(value)?)))
            }
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "grille",
        usage: "grille <karts>",
        help: "Recommence la course avec ce nombre de karts.",
        words: Vec::new,
        read: |words| match words {
            [karts] => act(karts
                .parse()
                .ok()
                .and_then(sim::GridSize::new)
                .map(Action::Grid)),
            _ => None,
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "ouvrir",
        usage: "ouvrir <fichier.kart>",
        help: "Ouvre un enregistrement et vérifie qu'il se rejoue à l'identique.",
        words: Vec::new,
        read: |words| {
            (!words.is_empty()).then(|| Command::Act(Action::Open(words.join(" ").into())))
        },
    },
    #[cfg(feature = "workshop")]
    Entry {
        name: "piste",
        usage: "piste",
        help: "Relit le fichier de la piste et recommence la course.",
        words: Vec::new,
        read: |words| act(words.is_empty().then_some(Action::ReloadTrack)),
    },
];

#[cfg(feature = "workshop")]
fn act(action: Option<Action>) -> Option<Command> {
    action.map(Command::Act)
}

pub fn parse(line: &str) -> Result<Command, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((name, rest)) = words.split_first() else {
        return Err("Écrivez une commande, ou « aide ».".into());
    };
    let Some(entry) = ENTRIES.iter().find(|e| e.name == plain(name)) else {
        return Err(format!("« {name} » n'existe pas. « aide » donne la liste."));
    };
    (entry.read)(rest).ok_or_else(|| format!("Usage : {}", entry.usage))
}

/// The lines that could follow what is written.
pub fn complete(line: &str) -> Vec<String> {
    let start = |word: &str, text: &str| plain(word).starts_with(&plain(text));
    match line.split_once(' ') {
        None => {
            let names = ENTRIES.iter().map(|e| e.name);
            names.filter(|n| start(n, line)).map(Into::into).collect()
        }
        Some((name, rest)) => {
            let entry = ENTRIES.iter().find(|e| e.name == plain(name));
            let words = entry.map(|e| (e.words)()).unwrap_or_default();
            let words = words.into_iter().filter(|w| start(w, rest) && *w != rest);
            words.map(|w| format!("{name} {w}")).collect()
        }
    }
}

pub fn help(about: &str) -> Vec<String> {
    let wanted = plain(about);
    let line = |e: &Entry| format!("{} : {}", e.usage, e.help);
    let lines = ENTRIES.iter().map(line);
    lines.filter(|l| plain(l).contains(&wanted)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_is_read() {
        for (line, command) in [
            ("aide", Command::Help(String::new())),
            ("  aide  kart ", Command::Help("kart".into())),
            ("outil kart", Command::Show(Tool::Kart, Shown::WithDebug)),
            (
                "OUTIL kart toujours",
                Command::Show(Tool::Kart, Shown::Always),
            ),
            ("epingler ping", Command::Pin(Value::Ping)),
            ("épingler FPS", Command::Pin(Value::FrameRate)),
            ("profil general", Command::Apply(Profile::General)),
            ("profil Général", Command::Apply(Profile::General)),
            ("inspecter 3", Command::Inspect(2)),
            ("rapport", Command::Report),
            ("mesurer", Command::ClearMetrics),
        ] {
            assert_eq!(parse(line), Ok(command), "{line}");
        }
    }

    #[test]
    fn a_wrong_command_tells_its_usage() {
        assert!(parse(" ").is_err_and(|e| e.contains("aide")));
        assert!(parse("voler").is_err_and(|e| e.contains("voler")));
        for line in [
            "outil",
            "outil rien",
            "outil kart parfois",
            "outil kart debug encore",
            "profil",
            "profil rien",
            "inspecter 0",
            "inspecter deux",
            "inspecter",
            "rapport maintenant",
            "mesurer tout",
        ] {
            assert!(
                parse(line).is_err_and(|e| e.starts_with("Usage : ")),
                "{line}"
            );
        }
    }

    #[test]
    fn a_line_is_completed() {
        assert_eq!(complete("rap"), ["rapport"]);
        assert_eq!(complete("outil tel"), ["outil telemetrie"]);
        assert_eq!(complete("profil gen"), ["profil Général"]);
        assert!(complete("outil kart").is_empty());
        assert!(complete("rien ").is_empty());
        assert_eq!(complete("").len(), ENTRIES.len());
    }

    #[test]
    fn help_can_be_searched() {
        assert_eq!(help("").len(), ENTRIES.len());
        let found = help("telemetrie");
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("rapport : "));
    }

    #[test]
    fn released_builds_only_observe() {
        assert_eq!(parse("pause").is_ok(), cfg!(feature = "workshop"));
        assert_eq!(parse("ouvrir x").is_ok(), cfg!(feature = "workshop"));
    }

    #[cfg(feature = "workshop")]
    #[test]
    fn each_action_is_read() {
        let grip = sim::KNOBS.iter().position(|k| k.name == "grip");
        let act = |line: &str| match parse(line) {
            Ok(Command::Act(action)) => Some(action),
            _ => None,
        };
        for (line, action) in [
            ("pause", Action::Pause),
            ("reprendre", Action::Resume),
            ("tick", Action::Step(1)),
            ("tick 12", Action::Step(12)),
            ("vitesse 0,25", Action::Speed(0.25)),
            ("aller 1200", Action::Seek(1200)),
            ("revoir", Action::Watch),
            ("conduire", Action::TakeOver),
            (
                "placer 2 -4.5",
                Action::Place {
                    kart: 1,
                    distance: -4.5,
                },
            ),
            ("figer 1", Action::Hold(0)),
            ("ouvrir a b.kart", Action::Open("a b.kart".into())),
            ("piste", Action::ReloadTrack),
        ] {
            assert_eq!(act(line), Some(action), "{line}");
        }
        assert!(matches!(act("grille 4"), Some(Action::Grid(g)) if g.get() == 4));
        let Some(Action::TuneOne(knob, value)) = act("regler grip 4") else {
            panic!("not read");
        };
        assert_eq!(
            (Some(knob.name), value),
            (grip.map(|i| sim::KNOBS[i].name), 4.0)
        );
        for line in [
            "tick 0",
            "tick 1 2",
            "vitesse",
            "vitesse nan",
            "placer 1",
            "placer 0 3",
            "grille 11",
            "regler rien 3",
            "regler grip",
            "ouvrir",
            "pause 3",
        ] {
            assert_eq!(act(line), None, "{line}");
        }
    }
}
