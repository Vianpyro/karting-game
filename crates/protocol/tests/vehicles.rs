use protocol::invitation::VERSION;
use sim::Vehicle;

#[test]
fn a_new_vehicle_changes_the_version() {
    let known = ["Clockwork", "Soapbox", "Racer", "Tractor"];
    let vehicles: Vec<_> = Vehicle::ALL.iter().map(|v| format!("{v:?}")).collect();
    assert_eq!(
        (vehicles.as_slice(), VERSION),
        (known.map(String::from).as_slice(), 4),
        "an older game cannot read these vehicles"
    );
}
