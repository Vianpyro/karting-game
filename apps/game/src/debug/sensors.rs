//! Temperatures of the computer, read once per second by a thread that lives while they are shown.

use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bevy::log::warn;
use bevy::prelude::Resource;

const PERIOD: Duration = Duration::from_secs(1);

/// In degrees Celsius. None where the system does not tell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heat {
    pub processor: Option<f32>,
    pub graphics: Option<f32>,
}

#[derive(Default, Resource)]
pub struct Sensors(Option<Watch>);

struct Watch {
    heat: Arc<Mutex<Option<Heat>>>,
    /// The thread ends when this is dropped.
    _alive: Sender<()>,
}

impl Sensors {
    /// The last reading, or none before the first. `card` is the address of the graphics card on
    /// the PCI bus.
    pub fn read(&mut self, card: &str) -> Option<Heat> {
        let watch = self.0.get_or_insert_with(|| Watch::start(card.to_owned()));
        *watch.heat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_reading(&self) -> bool {
        self.0.is_some()
    }

    pub fn stop(&mut self) {
        self.0 = None;
    }
}

impl Watch {
    fn start(card: String) -> Self {
        let heat = Arc::new(Mutex::new(None));
        let (alive, end) = channel();
        let theirs = heat.clone();
        let thread = std::thread::Builder::new().name("sensors".into());
        if let Err(e) = thread.spawn(move || follow(&card, &theirs, &end)) {
            warn!("the temperatures cannot be read: {e}");
        }
        Self {
            heat,
            _alive: alive,
        }
    }
}

fn follow(card: &str, heat: &Mutex<Option<Heat>>, end: &Receiver<()>) {
    #[cfg(not(target_os = "macos"))]
    let nvidia = nvidia::open();
    loop {
        let read = Heat {
            processor: processor(Path::new("/sys/class/hwmon")),
            #[cfg(not(target_os = "macos"))]
            graphics: match &nvidia {
                Some(nvidia) => nvidia::heat(nvidia, card),
                None => None,
            }
            .or_else(|| graphics(Path::new("/sys/bus/pci/devices"), card)),
            #[cfg(target_os = "macos")]
            graphics: graphics(Path::new("/sys/bus/pci/devices"), card),
        };
        *heat.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
        if end.recv_timeout(PERIOD) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// The drivers of Linux whose first sensor is the whole processor.
const PROCESSORS: [&str; 4] = ["k10temp", "zenpower", "coretemp", "cpu_thermal"];

/// `all` holds one folder per chip.
fn processor(all: &Path) -> Option<f32> {
    let mut chips = all.read_dir().ok()?.flatten().map(|chip| chip.path());
    chips.find_map(|chip| {
        let name = std::fs::read_to_string(chip.join("name")).ok()?;
        PROCESSORS.contains(&name.trim()).then(|| first(&chip))?
    })
}

/// `all` holds one folder per device of the PCI bus.
fn graphics(all: &Path, card: &str) -> Option<f32> {
    if card.is_empty() {
        return None;
    }
    let mut chips = all.join(card).join("hwmon").read_dir().ok()?.flatten();
    chips.find_map(|chip| first(&chip.path()))
}

fn first(chip: &Path) -> Option<f32> {
    let text = std::fs::read_to_string(chip.join("temp1_input")).ok()?;
    let thousandths: f32 = text.trim().parse().ok()?;
    Some(thousandths / 1e3)
}

/// The driver of NVIDIA tells the temperature through its own library only.
#[cfg(not(target_os = "macos"))]
mod nvidia {
    use std::ffi::OsStr;

    use nvml_wrapper::Nvml;
    use nvml_wrapper::enum_wrappers::device::TemperatureSensor;

    /// The second is for NixOS.
    #[cfg(target_os = "linux")]
    const LIBRARIES: [&str; 2] = [
        "libnvidia-ml.so.1",
        "/run/opengl-driver/lib/libnvidia-ml.so.1",
    ];
    #[cfg(not(target_os = "linux"))]
    const LIBRARIES: [&str; 1] = ["nvml.dll"];

    /// None without this driver.
    pub(super) fn open() -> Option<Nvml> {
        LIBRARIES.iter().find_map(|library| {
            let mut builder = Nvml::builder();
            builder.lib_path(OsStr::new(library)).init().ok()
        })
    }

    pub(super) fn heat(nvidia: &Nvml, card: &str) -> Option<f32> {
        let card = nvidia.device_by_pci_bus_id(card).ok()?;
        let degrees = card.temperature(TemperatureSensor::Gpu).ok()?;
        Some(degrees as f32)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;
    use std::time::Instant;

    use super::*;

    #[test]
    fn the_right_sensors_are_read() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("karting-sensors-{}", std::process::id()));
        let chip = |path: &str, name: &str, heat: &str| {
            let folder = root.join(path);
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("name"), format!("{name}\n"))?;
            fs::write(folder.join("temp1_input"), format!("{heat}\n"))
        };
        chip("chips/hwmon0", "nvme", "38850")?;
        assert_eq!(processor(&root.join("chips")), None);
        chip("chips/hwmon1", "k10temp", "61250")?;
        chip("devices/0000:01:00.0/hwmon/hwmon2", "amdgpu", "70000")?;
        assert_eq!(processor(&root.join("chips")), Some(61.25));
        let devices = root.join("devices");
        assert_eq!(graphics(&devices, "0000:01:00.0"), Some(70.0));
        assert_eq!(graphics(&devices, "0000:02:00.0"), None);
        assert_eq!(graphics(&devices, ""), None);
        assert_eq!(processor(&root.join("nothing")), None);
        fs::remove_dir_all(root)
    }

    #[test]
    fn the_thread_reads_and_ends() {
        let mut sensors = Sensors::default();
        let started = Instant::now();
        while sensors.read("").is_none() {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        let heat = sensors.0.as_ref().map(|watch| Arc::downgrade(&watch.heat));
        sensors.stop();
        assert!(!sensors.is_reading());
        while heat.as_ref().is_some_and(|heat| heat.strong_count() > 0) {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
