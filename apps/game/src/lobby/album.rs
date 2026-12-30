//! The races that are over, to see them again.

use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use replay::{Label, Standing};

use super::front::{Goal, Way, opened};
use super::hands::Target;
use super::steps::{Look, cards, share};
use super::{Format, Front, shown};
use crate::Screen;
use crate::cardboard::{Drawing, Kit};
use crate::choice::Offer;
use crate::hud::minutes;
use crate::races::{Album, Projector, Races, Souvenir, Stay};
use crate::set::Stage;
use crate::settings::Settings;
use crate::table::Table;
use crate::texts::{Language, LobbyTexts, Texts};

/// Tells that a race is on its way.
#[derive(Component)]
pub(super) struct Threading;

pub(super) fn open(races: Option<Res<Races>>, mut album: ResMut<Album>, mut front: ResMut<Front>) {
    if let Some(races) = races {
        album.0 = races.all();
    }
    if let Front::Races(at) = &mut *front {
        *at = (*at).min(album.0.len().saturating_sub(1));
    }
}

/// The menu starts from its first tile, except after a race that was seen
/// again, or that was on a track of the players.
pub(super) fn close(projector: Res<Projector>, mut front: ResMut<Front>) {
    if projector.0.is_none() && !matches!(*front, Front::Mine(_)) {
        *front = Front::default();
    }
}

/// Shows the chosen race once it can be drawn, unless the player leaves or the room races.
pub(super) fn roll(
    front: Res<Front>,
    table: Res<Table>,
    stage: Option<Res<Stage>>,
    mut projector: ResMut<Projector>,
    mut next: ResMut<NextState<Screen>>,
) {
    let Some(tape) = &projector.0 else { return };
    if table.race().is_some() || !matches!(*front, Front::Races(_)) {
        projector.0 = None;
    } else if stage.is_none_or(|stage| stage.is_settled_for(tape.source())) {
        next.set(Screen::Race);
    }
}

pub(super) fn spawn(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    (album, leaf): (&Album, usize),
    offer: &Offer,
    language: Language,
) {
    let texts = language.texts();
    let (seen, sides) = opened(leaf, album.0.len());
    let head = Node {
        align_items: AlignItems::Center,
        column_gap: vmin(2),
        ..default()
    };
    place.spawn(head).with_children(|head| {
        head.spawn((kit.text(texts.lobby.races, 5.4), TextLayout::no_wrap()));
        if let Some([left, right]) = sides {
            kit.button(head, "‹", Goal::Leaf(Way::Left), shown(left));
            kit.button(head, "›", Goal::Leaf(Way::Right), shown(right));
        }
        let warming = kit.text(texts.lobby.warming_up, 2.8);
        head.spawn((
            Threading,
            warming,
            TextLayout::no_wrap(),
            Visibility::Hidden,
        ));
    });
    if album.0.is_empty() {
        place.spawn(kit.text(texts.lobby.no_races, 3.4));
        return;
    }
    let races = &album.0[seen.clone()];
    let goals: Vec<_> = seen.clone().map(Goal::Race).collect();
    let (title, line, button) = match (format, goals.len()) {
        (Format::Square | Format::Tall, 3..) => (2.0, 1.9, 2.2),
        (_, count) => (Look::of(count, format).title, 2.4, 3.0),
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |since| since.as_secs());
    cards(kit, place, format, &goals, |card, at| {
        let Souvenir { label, stay, .. } = &races[at];
        let mut tracks = offer.cups().flat_map(|cup| cup.tracks());
        let track = tracks.find(|track| track.id.to_string() == label.track);
        let drawing = track.map(|track| Drawing::Whole(&track.id));
        // A track may have left the game since then.
        let name = track.map_or(label.track.as_str(), |track| language.of(&track.name));
        kit.hole(card, share(), drawing, (), |_| {});
        kit.sticker(card, name, title, ());
        let foot = Node {
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: vmin(1),
            row_gap: vmin(0.6),
            ..default()
        };
        card.spawn(foot).with_children(|foot| {
            let words = Node {
                flex_direction: FlexDirection::Column,
                ..default()
            };
            foot.spawn(words).with_children(|words| {
                let ago = (texts.lobby.ago)(now.saturating_sub(label.raced_at));
                for words_of in [result(label, texts), ago] {
                    words.spawn((kit.text(words_of, line), TextLayout::no_wrap()));
                }
            });
            let keep = Goal::Keep(seen.start + at);
            foot.spawn((Node::default(), Target(keep)))
                .with_children(|place| kit.key(place, stay_of(*stay, &texts.lobby), button));
        });
    });
}

fn stay_of(stay: Stay, texts: &LobbyTexts) -> &'static str {
    match stay {
        Stay::Recent => texts.keep,
        Stay::Kept => texts.kept,
    }
}

/// Of the best player here.
fn result(label: &Label, texts: &Texts) -> String {
    let best = label.standings.iter().min_by_key(|one| one.place);
    let Some(Standing { place, time }) = best else {
        return String::new();
    };
    let place = (texts.ordinal)((*place).into());
    match time {
        Some(time) => format!("{place}, {}", minutes(*time, 2)),
        None => place,
    }
}

pub(super) fn tell(
    album: Res<Album>,
    projector: Res<Projector>,
    settings: Res<Settings>,
    buttons: Query<(Entity, &Target)>,
    children: Query<&Children>,
    mut labels: Query<&mut Text>,
    mut threading: Query<&mut Visibility, With<Threading>>,
) {
    for mut visibility in &mut threading {
        visibility.set_if_neq(shown(projector.0.is_some()));
    }
    if !album.is_changed() {
        return;
    }
    for (button, Target(goal)) in &buttons {
        if let Goal::Keep(at) = goal
            && let Some(race) = album.0.get(*at)
        {
            for part in children.iter_descendants(button) {
                let Ok(mut label) = labels.get_mut(part) else {
                    continue;
                };
                let now = stay_of(race.stay, &settings.texts().lobby);
                label.set_if_neq(Text::new(now));
            }
        }
    }
}
