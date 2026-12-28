//! Everything the debug mode can show.

/// How much a tool can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accuracy {
    /// Read from the state of the game.
    Exact,
    /// Close to the truth, for this reason.
    Estimate(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Race,
    Space,
    Physics,
    Machine,
    #[cfg(feature = "workshop")]
    Workshop,
}

impl Category {
    pub const ALL: &[Self] = &[
        Self::Race,
        Self::Space,
        Self::Physics,
        Self::Machine,
        #[cfg(feature = "workshop")]
        Self::Workshop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Race => "Course",
            Self::Space => "Espace",
            Self::Physics => "Physique",
            Self::Machine => "Machine",
            #[cfg(feature = "workshop")]
            Self::Workshop => "Atelier",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Window,
    /// Drawn in the views, in this colour unless another is chosen.
    Drawing([u8; 3]),
}

#[derive(Debug)]
pub struct Description {
    /// In the console and in the preferences.
    pub id: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub category: Category,
    pub kind: Kind,
    pub accuracy: Accuracy,
    /// Pressed while F3 is held. The letters are all taken, so a new tool has none.
    pub key: Option<char>,
}

macro_rules! tools {
    ($($(#[$cfg:meta])* $tool:ident = $id:literal, $key:expr, $category:ident, $kind:expr, $accuracy:expr, $name:literal, $help:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Tool {
            $($(#[$cfg])* $tool,)*
        }

        impl Tool {
            pub const ALL: &[Self] = &[$($(#[$cfg])* Self::$tool,)*];

            pub fn describe(self) -> &'static Description {
                match self {
                    $($(#[$cfg])* Self::$tool => &Description {
                        id: $id,
                        name: $name,
                        help: $help,
                        category: Category::$category,
                        kind: $kind,
                        accuracy: $accuracy,
                        key: $key,
                    },)*
                }
            }
        }
    };
}

use Accuracy::{Estimate, Exact};
use Kind::{Drawing, Window};

tools! {
    Race = "course", Some('r'), Race, Window, Exact, "Course",
        "Horloge, tick, classement, joueurs et commandes reçues.";
    Kart = "kart", Some('k'), Race, Window, Exact, "Kart inspecté",
        "Tout ce que la simulation sait d'un kart. Un clic dans une vue choisit le kart.";
    Telemetry = "telemetrie", Some('t'), Race, Window, Exact, "Télémétrie",
        "Vitesse, direction, glisse et dérapage au cours du temps, et comparaison de deux tours.";
    Events = "evenements", Some('e'), Race, Window, Exact, "Événements",
        "Boosts, dérapages, contacts, chutes, tours et arrivées.";

    Colliders = "collisions", Some('c'), Space, Drawing([255, 90, 90]), Exact, "Volumes de collision",
        "Les sphères utilisées par la simulation, deux pour le corps et une par roue. Les modèles 3D ne comptent pas.";
    Edges = "bords", Some('b'), Space, Drawing([255, 220, 60]), Exact, "Bords de la route",
        "Bord de la route, puis bord de l'accotement. Au-delà, le kart tombe.";
    CentreLine = "axe", Some('a'), Space, Drawing([120, 200, 255]), Exact, "Ligne centrale",
        "Les échantillons de la piste, avec la distance tous les 25 m.";
    Surface = "surface", Some('u'), Space, Drawing([170, 255, 170]), Exact, "Axes de la surface",
        "Avant, droite et normale de la route sous chaque kart.";
    Grid = "grille", Some('g'), Space, Drawing([255, 255, 255]), Exact, "Grille et ligne de départ",
        "Les dix places de départ et la ligne qui compte les tours.";
    Pads = "bandes", Some('p'), Space, Drawing([255, 180, 40]), Exact, "Bandes de boost",
        "Portée réelle de chaque bande, mesurée depuis le centre du kart.";
    Boxes = "caisses", Some('x'), Space, Drawing([220, 140, 255]), Exact, "Caisses d'objets",
        "Emplacements prévus. Les objets n'existent pas encore.";
    FallLimit = "chute", Some('h'), Space, Drawing([255, 60, 160]), Exact, "Limite de chute",
        "Hauteur sous la route à laquelle un kart est remis en piste.";
    Distances = "distances", Some('d'), Space, Drawing([240, 240, 160]), Exact, "Distances",
        "Du kart inspecté aux autres, en ligne droite.";

    Velocity = "vitesse", Some('v'), Physics, Drawing([90, 220, 255]), Exact, "Vitesse",
        "Vecteur vitesse et direction du kart. 1 m tracé pour 5 m/s.";
    Forces = "forces", Some('f'), Physics, Drawing([255, 150, 60]), Exact, "Forces",
        "Moteur ou frein, adhérence et gravité du prochain tick. 1 m tracé pour 10 m/s².";
    Balance = "equilibre", None, Physics, Drawing([255, 80, 220]), Exact, "Centre de gravité",
        "Centre de gravité, son aplomb et le rectangle des roues. Hors du rectangle, le kart bascule.";
    Contacts = "contacts", Some('o'), Physics, Drawing([255, 40, 40]), Exact, "Contacts",
        "Chocs entre karts de la dernière seconde, avec leur normale.";
    Ticks = "ticks", Some('i'), Physics, Drawing([200, 200, 200]), Exact, "Ticks et interpolation",
        "Les deux états de la simulation entre lesquels l'image est calculée.";
    Trail = "trace", Some('j'), Physics, Drawing([120, 255, 200]), Exact, "Trajectoire suivie",
        "Les dix dernières secondes du kart inspecté.";
    Prediction = "prevision", Some('n'), Physics, Drawing([200, 130, 255]),
        Estimate("suppose que chacun garde ses commandes actuelles"), "Trajectoire prévue",
        "Position du kart inspecté pendant la prochaine seconde.";

    Network = "reseau", None, Machine, Window,
        Estimate("les pertes et les débits sont ceux des cinq dernières secondes"),
        "Réseau", "Ping, pertes, débits, avance sur le serveur et téléphones.";
    Performance = "performances", Some('m'), Machine, Window,
        Estimate("le temps d'image comprend l'attente de l'écran, et le coût du mode debug exclut le dessin de ses fenêtres"),
        "Performances",
        "Temps par image et par étape, ticks, températures, mémoire et coût du mode debug.";
    Logs = "journal", Some('l'), Machine, Window, Exact, "Journal",
        "Messages, avertissements et erreurs du programme, regroupés.";
    Console = "console", Some('y'), Machine, Window, Exact, "Console",
        "Commandes au clavier. « aide » donne la liste.";
    Report = "rapport", Some('z'), Machine, Window, Exact, "Rapport",
        "Enregistre un diagnostic à joindre à un signalement.";

    #[cfg(feature = "workshop")]
    Time = "temps", Some('s'), Workshop, Window, Exact, "Temps",
        "Pause, pas à pas, vitesse et retour en arrière.";
    #[cfg(feature = "workshop")]
    Tuning = "reglages", Some('q'), Workshop, Window, Exact, "Réglages de conduite",
        "Modifie la conduite en roulant. Rien n'est gardé sans export.";
    #[cfg(feature = "workshop")]
    Picture = "image", Some('w'), Workshop, Window, Exact, "Image",
        "Fil de fer, profondeur, normales, bords de l'interface, caméra libre et temps graphique.";
}

impl Tool {
    pub fn find(id: &str) -> Option<Self> {
        let mut all = Self::ALL.iter().copied();
        all.find(|tool| tool.describe().id == id)
    }

    /// True when the words are all in the name, the help or the category, whatever the accents.
    pub fn matches(self, search: &str) -> bool {
        let about = self.describe();
        let text = plain(&format!(
            "{} {} {} {}",
            about.id,
            about.name,
            about.help,
            about.category.name()
        ));
        plain(search).split_whitespace().all(|w| text.contains(w))
    }
}

/// Lower case, without accents.
pub(crate) fn plain(text: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'â' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' => 'o',
        'ù' | 'û' => 'u',
        'ç' => 'c',
        other => other,
    };
    text.to_lowercase().chars().map(letter).collect()
}

/// A starting point for one kind of question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    General,
    Driving,
    Performance,
    #[cfg(feature = "workshop")]
    Picture,
}

impl Profile {
    pub const ALL: &[Self] = &[
        Self::General,
        Self::Driving,
        Self::Performance,
        #[cfg(feature = "workshop")]
        Self::Picture,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::General => "Général",
            Self::Driving => "Conduite",
            Self::Performance => "Performances",
            #[cfg(feature = "workshop")]
            Self::Picture => "Image",
        }
    }

    pub fn tools(self) -> &'static [Tool] {
        match self {
            Self::General => &[Tool::Race, Tool::Kart, Tool::Colliders, Tool::Edges],
            Self::Driving => &[
                Tool::Kart,
                Tool::Telemetry,
                Tool::Velocity,
                Tool::Forces,
                Tool::Balance,
                Tool::Trail,
                #[cfg(feature = "workshop")]
                Tool::Time,
                #[cfg(feature = "workshop")]
                Tool::Tuning,
            ],
            Self::Performance => &[Tool::Performance, Tool::Logs],
            #[cfg(feature = "workshop")]
            Self::Picture => &[Tool::Picture, Tool::Performance],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_keys_are_unique_and_usable() {
        for (index, tool) in Tool::ALL.iter().enumerate() {
            let about = tool.describe();
            assert_eq!(Tool::find(about.id), Some(*tool));
            assert!(about.id.chars().all(|c| c.is_ascii_lowercase()));
            let Some(key) = about.key else { continue };
            assert!(key.is_ascii_lowercase());
            for other in &Tool::ALL[..index] {
                assert_ne!(other.describe().key, Some(key), "{}", about.id);
            }
        }
        assert_eq!(Tool::find("rien"), None);
    }

    #[test]
    fn a_search_ignores_accents_and_the_order_of_words() {
        assert!(Tool::Trail.matches("SUIVIE trajectoire"));
        assert!(Tool::Events.matches("evenements"));
        assert!(Tool::Pads.matches("portée espace"));
        assert!(!Tool::Pads.matches("portée journal"));
        assert!(Tool::Pads.matches(""));
        assert_eq!(plain("ÀâÉèêëîïôùûç"), "aaeeeeiiouuc");
    }

    #[test]
    fn every_category_and_profile_holds_something() {
        for category in Category::ALL {
            assert!(!category.name().is_empty());
            let held = |tool: &&Tool| tool.describe().category == *category;
            assert!(Tool::ALL.iter().any(|t| held(&t)));
        }
        for profile in Profile::ALL {
            assert!(!profile.name().is_empty() && !profile.tools().is_empty());
        }
    }
}
