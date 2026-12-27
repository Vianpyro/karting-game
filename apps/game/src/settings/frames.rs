//! How many frames are drawn each second.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Frames in a second, few enough to draw and enough to answer the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hertz(u16);

impl Hertz {
    const fn new(hertz: u16) -> Self {
        Self(if hertz < 10 {
            10
        } else if hertz > 1000 {
            1000
        } else {
            hertz
        })
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub enum Rate {
    Limited(Hertz),
    /// As many as the screen can show.
    Screen,
    Unlimited,
}

/// A rate in the file.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Written {
    Number(u16),
    Word(Word),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Word {
    Screen,
    Unlimited,
}

impl From<Written> for Rate {
    fn from(written: Written) -> Self {
        match written {
            Written::Number(hertz) => Self::Limited(Hertz::new(hertz)),
            Written::Word(Word::Screen) => Self::Screen,
            Written::Word(Word::Unlimited) => Self::Unlimited,
        }
    }
}

impl From<Rate> for Written {
    fn from(rate: Rate) -> Self {
        match rate {
            Rate::Limited(hertz) => Self::Number(hertz.get()),
            Rate::Screen => Self::Word(Word::Screen),
            Rate::Unlimited => Self::Word(Word::Unlimited),
        }
    }
}

impl Rate {
    const STEPS: [Self; 12] = [
        Self::limited(10),
        Self::limited(30),
        Self::limited(60),
        Self::limited(75),
        Self::limited(100),
        Self::limited(120),
        Self::limited(144),
        Self::limited(165),
        Self::limited(240),
        Self::limited(360),
        Self::Screen,
        Self::Unlimited,
    ];

    const fn limited(hertz: u16) -> Self {
        Self::Limited(Hertz::new(hertz))
    }

    /// The next step, or the one before, in a circle. A file may hold a rate between two steps.
    pub(super) fn turn(self, by: i8) -> Self {
        let count = Self::STEPS.len();
        let below = |step: &&Self| match (step, self) {
            (Self::Limited(step), Self::Limited(hertz)) => *step < hertz,
            _ => false,
        };
        let known = Self::STEPS.iter().position(|step| *step == self);
        let after = known.unwrap_or_else(|| Self::STEPS.iter().filter(below).count());
        Self::STEPS[match (known, by < 0) {
            (_, true) => (after + count - 1) % count,
            (Some(at), false) => (at + 1) % count,
            (None, false) => after,
        }]
    }

    /// The time from one frame to the next, zero without a limit. The screen is in millihertz.
    pub(crate) fn period(self, screen: Option<u32>) -> Duration {
        /// For a screen that does not tell.
        const USUAL: u32 = 60_000;
        let millihertz = match self {
            Self::Limited(hertz) => 1000 * u32::from(hertz.get()),
            Self::Screen => screen.filter(|rate| *rate > 0).unwrap_or(USUAL),
            Self::Unlimited => return Duration::ZERO,
        };
        Duration::from_secs(1000) / millihertz
    }
}

/// When a rate applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Menus,
    Race,
    /// While the player is elsewhere.
    Background,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Here,
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frames {
    menus: Rate,
    race: Rate,
    background: Rate,
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            menus: Rate::limited(60),
            race: Rate::Screen,
            background: Rate::limited(10),
        }
    }
}

impl Frames {
    pub fn rate(&self, moment: Moment) -> Rate {
        match moment {
            Moment::Menus => self.menus,
            Moment::Race => self.race,
            Moment::Background => self.background,
        }
    }

    pub(super) fn turn(&mut self, moment: Moment, by: i8) {
        let rate = match moment {
            Moment::Menus => &mut self.menus,
            Moment::Race => &mut self.race,
            Moment::Background => &mut self.background,
        };
        *rate = rate.turn(by);
    }

    /// The time from one frame to the next. In the background, the slower of both rates.
    pub fn period(&self, moment: Moment, focus: Focus, screen: Option<u32>) -> Duration {
        let period = |moment| self.rate(moment).period(screen);
        match focus {
            Focus::Here => period(moment),
            Focus::Elsewhere => period(moment).max(period(Moment::Background)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hertz(period: Duration) -> f64 {
        1.0 / period.as_secs_f64()
    }

    #[test]
    fn menus_the_race_and_the_background_have_their_own_rate() {
        let frames = Frames::default();
        let of = |moment, focus| hertz(frames.period(moment, focus, Some(239_760))).round();
        assert_eq!(of(Moment::Menus, Focus::Here), 60.0);
        assert_eq!(of(Moment::Race, Focus::Here), 240.0);
        assert_eq!(of(Moment::Menus, Focus::Elsewhere), 10.0);
        assert_eq!(of(Moment::Race, Focus::Elsewhere), 10.0);
    }

    #[test]
    fn the_background_is_never_faster() {
        let frames = Frames {
            menus: Rate::limited(30),
            race: Rate::Unlimited,
            background: Rate::limited(120),
        };
        let of = |moment, focus| frames.period(moment, focus, None);
        let slow = Duration::from_secs(1) / 30;
        assert_eq!(of(Moment::Menus, Focus::Elsewhere), slow);
        assert_eq!(of(Moment::Race, Focus::Here), Duration::ZERO);
        assert_eq!(hertz(of(Moment::Race, Focus::Elsewhere)).round(), 120.0);
    }

    #[test]
    fn a_screen_that_does_not_tell_its_rate_is_an_ordinary_one() {
        for silent in [None, Some(0)] {
            assert_eq!(hertz(Rate::Screen.period(silent)).round(), 60.0);
        }
    }

    #[test]
    fn rates_follow_each_other_in_a_circle() {
        let mut rate = Rate::STEPS[0];
        for expected in Rate::STEPS.iter().cycle().skip(1).take(14) {
            let before = rate;
            rate = rate.turn(1);
            assert_eq!(rate, *expected);
            assert_eq!(rate.turn(-1), before);
        }
        let between = Rate::limited(80);
        assert_eq!(between.turn(1), Rate::limited(100));
        assert_eq!(between.turn(-1), Rate::limited(75));
        assert_eq!(Rate::limited(20).turn(-1), Rate::limited(10));
        assert_eq!(Rate::limited(500).turn(1), Rate::Screen);
    }

    #[test]
    fn a_file_holds_numbers_or_words() {
        let read = |text: &str| toml::from_str::<Frames>(text);
        let frames = read("menus = 0\nrace = \"unlimited\"").unwrap_or_default();
        assert_eq!(frames.menus, Rate::limited(10));
        assert_eq!(frames.race, Rate::Unlimited);
        assert_eq!(frames.background, Rate::limited(10));
        assert_eq!(
            read("race = 9999").unwrap_or_default().race,
            Rate::limited(1000)
        );
        assert!(read("race = \"fast\"").is_err());
        let written = toml::to_string(&frames).unwrap_or_default();
        assert_eq!(read(&written), Ok(frames));
    }
}
