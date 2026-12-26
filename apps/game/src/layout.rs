//! Where the views of a station go on its screen, and what the cells they leave free show.

use bevy::math::{URect, UVec2, uvec2};

/// From the bottom to the top of a wide view, in radians. A narrow one sees higher.
const FIELD: f32 = 1.05;
/// The least a player sees from left to right.
const LEAST_ACROSS: f32 = 75.0_f32.to_radians();
/// How many times more a boosted kart sees.
const WIDER: f32 = 1.25;

/// What a cell without a view shows to everyone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Board {
    Standings,
    Map,
    Both,
}

impl Board {
    pub(crate) fn has_map(self) -> bool {
        self != Self::Standings
    }

    pub(crate) fn has_standings(self) -> bool {
        self != Self::Map
    }
}

/// Where a player looks for the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MapPlace {
    /// Of their own view.
    Corner,
    Board,
    /// In their own view, with the standings, while they hold the button.
    Button,
}

impl MapPlace {
    pub(crate) fn of(players: usize) -> Self {
        if boards(players).iter().any(|(_, board)| board.has_map()) {
            Self::Board
        } else if players <= 4 {
            Self::Corner
        } else {
            Self::Button
        }
    }
}

/// Columns and rows for this many players.
pub(crate) fn cells(players: usize) -> UVec2 {
    match players {
        0..=1 => uvec2(1, 1),
        2 => uvec2(2, 1),
        3..=4 => uvec2(2, 2),
        5..=6 => uvec2(3, 2),
        7..=9 => uvec2(3, 3),
        _ => uvec2(4, 3),
    }
}

/// The cells without a view, by column and row. The views go around them.
pub(crate) fn boards(players: usize) -> &'static [(UVec2, Board)] {
    match players {
        3 => const { &[(uvec2(1, 1), Board::Standings)] },
        5 | 8 => const { &[(uvec2(1, 1), Board::Both)] },
        7 => const { &[(uvec2(1, 1), Board::Map), (uvec2(1, 2), Board::Standings)] },
        10 => const { &[(uvec2(1, 1), Board::Map), (uvec2(2, 1), Board::Standings)] },
        _ => &[],
    }
}

/// The pixels of one view.
pub(crate) fn cell(index: usize, players: usize, screen: UVec2) -> URect {
    let cells = cells(players);
    let is_free = |at: &UVec2| boards(players).iter().any(|(board, _)| board == at);
    let at = (0..cells.element_product())
        .map(|i| uvec2(i % cells.x, i / cells.x))
        .filter(|at| !is_free(at))
        .nth(index);
    area(at.unwrap_or_default(), players, screen)
}

/// The pixels of a cell. Cells leave no gap when the screen does not divide evenly.
pub(crate) fn area(at: UVec2, players: usize, screen: UVec2) -> URect {
    let cells = cells(players);
    URect::from_corners(at * screen / cells, (at + UVec2::ONE) * screen / cells)
}

/// From the bottom to the top of a view, for its width divided by its height. A boost widens it
/// as `rush` goes from 0 to 1.
pub(crate) fn field(aspect: f32, rush: f32) -> f32 {
    let half = (FIELD / 2.0).tan().max((LEAST_ACROSS / 2.0).tan() / aspect);
    2.0 * (half * (1.0 + (WIDER - 1.0) * rush)).atan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_view_sees_enough_from_left_to_right() {
        let across = |aspect: f32, rush| {
            let half = (field(aspect, rush) / 2.0).tan() * aspect;
            (2.0 * half.atan()).to_degrees()
        };
        assert!((field(16.0 / 9.0, 0.0) - FIELD).abs() < 1e-5);
        assert!((across(16.0 / 9.0, 0.0) - 91.7).abs() < 0.1);
        for aspect in [0.5, 8.0 / 9.0, 1.2] {
            assert!((across(aspect, 0.0) - 75.0).abs() < 0.01, "{aspect}");
        }
        for aspect in [8.0 / 9.0, 16.0 / 9.0] {
            let seen = [0.0, 0.5, 1.0].map(|rush| across(aspect, rush));
            assert!(seen.is_sorted() && seen[2] > seen[0] + 10.0, "{seen:?}");
        }
        assert!((field(16.0 / 9.0, 1.0) - 1.25).abs() < 0.01);
    }

    const SCREENS: [UVec2; 3] = [uvec2(1280, 720), uvec2(2560, 1440), uvec2(1366, 767)];

    #[test]
    fn views_and_boards_fill_the_screen_without_covering_each_other() {
        for screen in SCREENS {
            for players in 1..=10 {
                let views = (0..players).map(|i| cell(i, players, screen));
                let boards = boards(players).iter();
                let boards = boards.map(|(at, _)| area(*at, players, screen));
                let areas: Vec<_> = views.chain(boards).collect();
                for (i, a) in areas.iter().enumerate() {
                    for b in &areas[i + 1..] {
                        assert!(a.intersect(*b).is_empty(), "{players} on {screen}");
                    }
                }
                let covered: u32 = areas.iter().map(|a| a.size().element_product()).sum();
                assert_eq!(covered, screen.element_product(), "{players} on {screen}");
            }
        }
    }

    #[test]
    fn views_are_read_from_the_top_left_around_the_boards() {
        let middles = |players| -> Vec<_> {
            let grid = cells(players);
            (0..players)
                .map(|i| cell(i, players, grid * 100).min / 100)
                .map(|at| (at.x, at.y))
                .collect()
        };
        assert_eq!(middles(3), [(0, 0), (1, 0), (0, 1)]);
        assert_eq!(middles(5), [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1)]);
        let around = [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1), (0, 2), (2, 2)];
        assert_eq!(middles(7), around);
        assert_eq!(middles(10)[4..6], [(0, 1), (3, 1)]);
    }

    #[test]
    fn everyone_has_one_map_and_no_board_repeats_it() {
        let places = [
            (1..=4, MapPlace::Corner),
            (5..=5, MapPlace::Board),
            (6..=6, MapPlace::Button),
            (7..=8, MapPlace::Board),
            (9..=9, MapPlace::Button),
            (10..=10, MapPlace::Board),
        ];
        for (players, place) in places {
            for players in players {
                assert_eq!(MapPlace::of(players), place, "{players}");
                let count = |has: fn(Board) -> bool| {
                    boards(players).iter().filter(|(_, b)| has(*b)).count()
                };
                assert_eq!(count(Board::has_map), usize::from(place == MapPlace::Board));
                let shared = usize::from(!boards(players).is_empty());
                assert_eq!(count(Board::has_standings), shared, "{players}");
            }
        }
    }
}
