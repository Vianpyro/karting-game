#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use track::{Catalog, CatalogError, Drafts, Release, Track};

const FILES: [(&str, &str); 3] = [("a", "file a"), ("b", "file b"), ("c", "file c")];

/// A cup with these tracks. A `!` marks a draft.
fn cup(id: &str, tracks: &[&str]) -> String {
    let mark = |id: &str| (id.trim_end_matches('!').to_owned(), id.ends_with('!'));
    let tracks: Vec<_> = tracks
        .iter()
        .map(|track| {
            let (id, draft) = mark(track);
            format!(
                "{{ id = \"{id}\", name = {{ en = \"{id}\", fr = \"{id}\" }}, draft = {draft} }}"
            )
        })
        .collect();
    let (id, draft) = mark(id);
    let tracks = tracks.join(", ");
    format!(
        "[[cups]]\nid = \"{id}\"\nname = {{ en = \"{id}\", fr = \"{id}\" }}\ndraft = {draft}\ntracks = [{tracks}]\n"
    )
}

fn parse(cups: &[String], drafts: Drafts) -> Result<Catalog, CatalogError> {
    Catalog::parse(&cups.concat(), &FILES, drafts)
}

/// What each cup holds.
fn sources(catalog: &Catalog) -> Vec<Vec<&str>> {
    let cups = catalog.cups();
    cups.map(|cup| cup.tracks().map(|track| track.source.as_str()).collect())
        .collect()
}

#[test]
fn every_track_file_is_in_the_catalogue_and_can_be_raced_on() {
    let catalog = Catalog::of_the_game(Drafts::Kept).unwrap();
    let mut listed: Vec<_> = catalog.cups().flat_map(|cup| cup.tracks()).collect();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tracks");
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        // The others say something about a track or about all of them.
        let is_track = name != "catalog.toml" && name.matches('.').count() == 1;
        if is_track {
            let source = fs::read_to_string(&path).unwrap();
            let at = listed.iter().position(|track| track.source == source);
            listed.remove(at.unwrap_or_else(|| panic!("{name} is not listed")));
            let track = Track::parse(&source).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!track.item_boxes().is_empty(), "{name}");
        }
    }
    assert_eq!(listed, [] as [&track::Entry; 0]);
}

#[test]
fn players_always_have_something_to_play() {
    let catalog = Catalog::of_the_game(Drafts::Left).unwrap();
    let cups = catalog.cups();
    assert!(cups.into_iter().all(|cup| cup.release == Release::Public));
}

#[test]
fn cups_and_tracks_keep_their_order() {
    let cups = [cup("one", &["b", "a"]), cup("two", &["c"])];
    let catalog = parse(&cups, Drafts::Left).unwrap();
    assert_eq!(
        sources(&catalog),
        [vec!["file b", "file a"], vec!["file c"]]
    );
    assert_eq!(catalog.first().first().source, "file b");
    assert_eq!(catalog.first().first().id.to_string(), "b");
}

#[test]
fn drafts_are_only_there_when_they_are_kept() {
    let cups = [cup("one!", &["a"]), cup("two", &["b!", "c"])];
    let kept = parse(&cups, Drafts::Kept).unwrap();
    assert_eq!(sources(&kept), [vec!["file a"], vec!["file b", "file c"]]);
    assert_eq!(kept.first().release, Release::Draft);
    let left = parse(&cups, Drafts::Left).unwrap();
    assert_eq!(sources(&left), [["file c"]]);

    let unfinished = [cup("one", &["a!"]), cup("two", &["b"])];
    let left = parse(&unfinished, Drafts::Left).unwrap();
    assert_eq!(sources(&left), [["file b"]]);
    assert_eq!(
        parse(&unfinished[..1], Drafts::Left),
        Err(CatalogError::Empty)
    );
}

#[test]
fn a_catalogue_that_says_nonsense_is_refused() {
    let refused = |cups: &[String]| parse(cups, Drafts::Left).unwrap_err();
    let twice = |id: &str| CatalogError::Repeated(id.into());
    assert_eq!(refused(&[cup("one", &["a", "a"])]), twice("a"));
    assert_eq!(
        refused(&[cup("one", &["a"]), cup("one", &["b"])]),
        twice("one")
    );
    assert_eq!(
        refused(&[cup("one", &["a"]), cup("two", &["a!"])]),
        twice("a")
    );
    assert_eq!(
        refused(&[cup("one", &["d!"])]),
        CatalogError::NoFile("d".into())
    );
    assert_eq!(
        refused(&[cup("one", &[])]),
        CatalogError::EmptyCup("one".into())
    );
    assert_eq!(refused(&["cups = []".into()]), CatalogError::Empty);
    assert!(matches!(
        refused(&["cups = 3".into()]),
        CatalogError::Syntax(_)
    ));
}
