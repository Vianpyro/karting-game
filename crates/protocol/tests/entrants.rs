use std::fmt::Debug;

use protocol::invitation::VERSION;
use sim::{Driver, Vehicle};

fn names(all: &[impl Debug]) -> String {
    let names: Vec<_> = all.iter().map(|one| format!("{one:?}")).collect();
    names.join(" ")
}

#[test]
fn a_new_vehicle_or_driver_changes_the_version() {
    let known = (
        "Clockwork Soapbox Racer Tractor",
        "Helmet Aviator Chef Crown Beanie Straw Buns Curls Wizard Propeller",
        18,
    );
    let (vehicles, drivers) = (names(Vehicle::ALL), names(Driver::ALL));
    assert_eq!(
        (vehicles.as_str(), drivers.as_str(), VERSION),
        known,
        "an older game cannot read these entrants"
    );
}
