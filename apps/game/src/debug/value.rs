//! Every value that the windows show and that can be pinned.

use super::tool::{Tool, plain};

/// Where values come from. Those of one source are read together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Race,
    /// The inspected one.
    Kart,
    /// The frames of the race.
    Performance,
    Computer,
    Network,
}

impl Source {
    pub const ALL: [Self; 5] = [
        Self::Computer,
        Self::Network,
        Self::Performance,
        Self::Race,
        Self::Kart,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Race => "Course",
            Self::Kart => "Kart inspecté",
            Self::Performance => "Images de la course",
            Self::Computer => "Ordinateur",
            Self::Network => "Réseau",
        }
    }

    /// The window that shows them.
    pub fn tool(self) -> Tool {
        match self {
            Self::Race => Tool::Race,
            Self::Kart => Tool::Kart,
            Self::Performance | Self::Computer => Tool::Performance,
            Self::Network => Tool::Network,
        }
    }
}

macro_rules! values {
    ($($source:ident { $($value:ident = $id:literal, $name:literal;)* })*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Value {
            $($($value,)*)*
        }

        impl Value {
            pub const ALL: &[Self] = &[$($(Self::$value,)*)*];

            /// In the console and in the preferences.
            pub fn id(self) -> &'static str {
                match self {
                    $($(Self::$value => $id,)*)*
                }
            }

            /// Says enough to be read far from its window.
            pub fn name(self) -> &'static str {
                match self {
                    $($(Self::$value => $name,)*)*
                }
            }

            pub fn source(self) -> Source {
                match self {
                    $($(Self::$value => Source::$source,)*)*
                }
            }
        }
    };
}

values! {
    Computer {
        FrameRate = "fps", "FPS";
        ProcessorHeat = "cpu", "Température CPU";
        GraphicsHeat = "gpu", "Température GPU";
        ProcessorLoad = "charge", "Charge CPU";
        Memory = "memoire", "Mémoire du jeu";
        Contents = "contenu", "Entités, maillages, images";
    }
    Network {
        Ping = "ping", "Ping";
        Lost = "pertes", "Paquets perdus";
        States = "etats", "États reçus";
        Received = "reception", "Réception";
        Sent = "envoi", "Envoi";
        Lead = "avance", "Avance sur le serveur";
        Correction = "correction", "Correction affichée";
        Room = "salon", "Salon";
        Server = "serveur", "Serveur";
        Phones = "telephones", "Téléphones";
    }
    Performance {
        Average = "moyenne", "Image moyenne";
        Median = "mediane", "Image médiane";
        Slowest1 = "centile", "Image, 99e centile";
        Slowest01 = "millile", "Image, 99,9e centile";
        Longest = "maximum", "Image la plus longue";
        SlowFrames = "lentes", "Images lentes";
        DebugCost = "debug", "Mode debug";
        Before = "entrees", "Entrées";
        Simulation = "simulation", "Simulation";
        Game = "jeu", "Jeu";
        After = "miseenpage", "Mise en page";
        Drawing = "dessin", "Dessin et attente";
        Ticks = "ticks", "Ticks par image";
        Dropped = "omis", "Course non simulée";
    }
    Race {
        Clock = "horloge", "Horloge";
        Tick = "tick", "Tick";
        Track = "piste", "Piste";
        Fingerprint = "empreinte", "Empreinte";
        ByHand = "changements", "Changements à la main";
    }
    Kart {
        Position = "position", "Position";
        Heading = "cap", "Cap";
        Speed = "vitesse", "Vitesse";
        Velocity = "vecteur", "Vecteur vitesse";
        Acceleration = "acceleration", "Accélération";
        Slip = "glisse", "Angle de glisse";
        Motion = "etat", "État";
        Boost = "boost", "Boost restant";
        Progress = "tour", "Tour et distance";
        Offset = "ecart", "Écart au centre";
        Height = "hauteur", "Hauteur";
        Asked = "commandes", "Commandes";
        Forces = "forces", "Forces";
        Target = "visee", "Vitesse visée";
        Finish = "arrivee", "Arrivée";
    }
}

impl Value {
    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|value| value.id() == id)
    }

    /// True when the words are all in the name or the source, whatever the accents.
    pub fn matches(self, search: &str) -> bool {
        let text = plain(&format!(
            "{} {} {}",
            self.id(),
            self.name(),
            self.source().name()
        ));
        plain(search).split_whitespace().all(|w| text.contains(w))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub value: Value,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_easy_to_type() {
        for value in Value::ALL {
            assert_eq!(Value::find(value.id()), Some(*value));
            assert!(value.id().chars().all(|c| c.is_ascii_lowercase()));
        }
        assert_eq!(Value::find("rien"), None);
    }

    #[test]
    fn names_are_unique_and_every_source_holds_values() {
        for (index, value) in Value::ALL.iter().enumerate() {
            let same = |other: &Value| other.name() == value.name();
            assert!(!Value::ALL[..index].iter().any(same), "{}", value.name());
        }
        for source in Source::ALL {
            assert!(!source.name().is_empty());
            assert!(Value::ALL.iter().any(|value| value.source() == source));
        }
    }

    #[test]
    fn a_search_reads_names_and_sources() {
        assert!(Value::ProcessorHeat.matches("temperature ordinateur"));
        assert!(Value::Ping.matches("RÉSEAU"));
        assert!(!Value::Ping.matches("réseau kart"));
    }
}
