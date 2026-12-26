//! Which sound card plays.

use serde::{Deserialize, Serialize};

/// A sound card that was chosen, even when it is unplugged now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// How the system finds it again.
    pub id: String,
    /// What players read.
    pub name: String,
}

/// The next card, or the one before, in a circle where None is the one the system chooses.
pub(super) fn turn(now: Option<&Card>, cards: &[Card], by: i8) -> Option<Card> {
    let at = now.and_then(|now| cards.iter().position(|card| card.id == now.id));
    let at = at.map_or(0, |at| at + 1);
    let count = cards.len() + 1;
    let next = if by < 0 { at + count - 1 } else { at + 1 } % count;
    next.checked_sub(1).map(|next| cards[next].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str) -> Card {
        Card {
            id: id.into(),
            name: id.to_uppercase(),
        }
    }

    #[test]
    fn cards_follow_each_other_after_the_one_of_the_system() {
        let cards = ["hdmi", "headset"].map(card);
        let turn = |now: Option<&Card>, by| turn(now, &cards, by);
        assert_eq!(turn(None, 1), Some(card("hdmi")));
        assert_eq!(turn(Some(&cards[0]), 1), Some(card("headset")));
        assert_eq!(turn(Some(&cards[1]), 1), None);
        assert_eq!(turn(None, -1), Some(card("headset")));
        assert_eq!(turn(Some(&cards[0]), -1), None);
        assert_eq!(turn(Some(&card("unplugged")), 1), Some(card("hdmi")));
    }

    #[test]
    fn without_a_card_the_system_chooses() {
        for by in [-1, 1] {
            assert_eq!(turn(None, &[], by), None);
            assert_eq!(turn(Some(&card("unplugged")), &[], by), None);
        }
    }
}
