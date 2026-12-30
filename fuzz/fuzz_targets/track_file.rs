#![no_main]

use libfuzzer_sys::fuzz_target;
use track::Track;

fuzz_target!(|source: &str| {
    if let Ok(track) = Track::parse(source) {
        for sample in track.samples() {
            assert!(sample.position.is_finite());
            assert!(sample.right.is_normalized() && sample.forward.is_normalized());
        }
        for road in track.forks() {
            let mut near = track.place(road[0].position, 0.0).spot();
            for sample in road {
                assert!(sample.right.is_normalized() && sample.forward.is_normalized());
                near = track.place(sample.position, near).spot();
                assert!(track.at(near).position.is_finite());
            }
        }
        for strip in track.strips() {
            assert!(strip.samples.len() > 1);
        }
        for metre in 0..=track.length() as u32 {
            assert!(track.has_ground(track.way_back((metre as f32).into())));
        }
        for object in track.objects() {
            assert!(object.radius() > 0.0 && object.base.is_finite());
        }
        for tread in track.storeys().iter().flat_map(|storey| storey.treads()) {
            assert!(tread.top.is_finite() && tread.to.cmpgt(tread.from).all());
        }
        for prop in track.props() {
            assert!(prop.height > 0.0 && prop.foot.is_finite());
        }
        for point in track.strokes().iter().flat_map(|stroke| &stroke.along) {
            assert!(point.iter().all(|metres| metres.abs() <= 3_000.0));
        }
        for spot in track.grid() {
            let place = track.place(spot.position, track.start());
            assert!(place.offset.abs() < spot.half_width);
        }
    }
});
