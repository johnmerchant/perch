//! Whether this computer is on battery or in Power Saver mode: read from
//! `UPower` and the desktop portal, and followed only while somebody asks
//! (`watch`). And the rule for when that, or a metered network, holds back
//! the grid's live video.

use crate::bus::{self, At, Bus, PROPERTIES};
use dbus::channel::BusType;
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// What the power supply is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub on_battery: bool,
    pub power_saver: bool,
}

/// Why to save power or data; the first that applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    None,
    Battery,
    PowerSaver,
    Metered,
}

impl Reason {
    /// As QML knows it.
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Battery => "battery",
            Self::PowerSaver => "powersaver",
            Self::Metered => "metered",
        }
    }
}

/// Which reason holds, of those the user turned on.
pub fn reason(on_power: bool, on_metered: bool, power: Power, metered: bool) -> Reason {
    if on_power && power.on_battery {
        Reason::Battery
    } else if on_power && power.power_saver {
        Reason::PowerSaver
    } else if on_metered && metered {
        Reason::Metered
    } else {
        Reason::None
    }
}

/// The `PERCH_POWER` test hook, for screenshots: any of "battery",
/// "powersaver" and "metered", as if they were so.
pub fn pretended() -> Option<(Power, bool)> {
    std::env::var("PERCH_POWER").ok().map(|v| pretend(&v))
}

fn pretend(text: &str) -> (Power, bool) {
    let has = |what: &str| text.split(',').any(|w| w.trim() == what);
    let power = Power {
        on_battery: has("battery"),
        power_saver: has("powersaver"),
    };
    (power, has("metered"))
}

/// A true or false D-Bus property that says when it changes.
struct Property {
    bus: BusType,
    of: At<'static>,
    name: &'static str,
}

const ON_BATTERY: Property = Property {
    bus: BusType::System,
    of: At {
        service: "org.freedesktop.UPower",
        path: "/org/freedesktop/UPower",
        interface: "org.freedesktop.UPower",
    },
    name: "OnBattery",
};

/// Through the portal rather than from power-profiles-daemon, so a Flatpak
/// needs no permission for it.
const POWER_SAVER: Property = Property {
    bus: BusType::Session,
    of: At {
        service: "org.freedesktop.portal.Desktop",
        path: "/org/freedesktop/portal/desktop",
        interface: "org.freedesktop.portal.PowerProfileMonitor",
    },
    name: "power-saver-enabled",
};

const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// A property being followed on a bus connection of its own.
struct Followed {
    property: &'static Property,
    bus: Bus,
}

impl Followed {
    fn new(property: &'static Property) -> Result<Self, bus::Error> {
        let bus = Bus::open(property.bus)?;
        bus.follow(&format!(
            "type='signal',interface='{PROPERTIES}',member='PropertiesChanged',path='{}',arg0='{}'",
            property.of.path, property.of.interface
        ))?;
        Ok(Self { property, bus })
    }

    fn read(&self) -> Result<bool, bus::Error> {
        self.bus
            .property(self.property.of, self.property.name, ANSWER_WITHIN)
    }

    /// Take in what has arrived; true if the property may have changed.
    fn signalled(&self) -> bool {
        let _ = self.bus.read_write(Some(Duration::ZERO));
        let mut any = false;
        while let Some(message) = self.bus.pop_message() {
            any |= message.member().is_some_and(|m| &*m == "PropertiesChanged");
        }
        any
    }
}

/// Follows the power supply until dropped.
pub struct Watch {
    /// Closing this end wakes the thread, which then ends.
    _stop: UnixStream,
}

/// Call `changed` with the power supply's state, now and whenever it
/// changes, from a thread that otherwise sleeps.
pub fn watch(changed: impl Fn(Power) + Send + 'static) -> std::io::Result<Watch> {
    let (ours, theirs) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("power".into())
        .spawn(move || follow(&theirs, changed))?;
    Ok(Watch { _stop: ours })
}

fn follow(stop: &UnixStream, changed: impl Fn(Power)) {
    let open = |property: &'static Property| match Followed::new(property) {
        Ok(f) => Some(f),
        Err(e) => {
            log::warn!("cannot follow {}: {e}", property.name);
            None
        }
    };
    let mut battery = open(&ON_BATTERY);
    let mut saver = open(&POWER_SAVER);
    let read = |followed: Option<&Followed>| {
        followed.is_some_and(|f| match f.read() {
            Ok(on) => on,
            Err(e) => {
                // No UPower (a desktop, perhaps) or no portal.
                log::debug!("cannot read {}: {e}", f.property.name);
                false
            }
        })
    };
    let mut last = None;
    loop {
        // Reading may take in more signals: read until none are left.
        loop {
            let power = Power {
                on_battery: read(battery.as_ref()),
                power_saver: read(saver.as_ref()),
            };
            if last != Some(power) {
                last = Some(power);
                changed(power);
            }
            let again = [&battery, &saver]
                .into_iter()
                .flatten()
                .any(Followed::signalled);
            if !again {
                break;
            }
        }
        // A bus that went away would wake the poll for ever.
        battery = battery.filter(|f| f.bus.is_connected());
        saver = saver.filter(|f| f.bus.is_connected());
        let buses: Vec<&Bus> = [&battery, &saver]
            .into_iter()
            .flatten()
            .map(|f| &f.bus)
            .collect();
        if !bus::wait(stop, &buses, None) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUGGED_IN: Power = Power {
        on_battery: false,
        power_saver: false,
    };
    const BATTERY: Power = Power {
        on_battery: true,
        power_saver: false,
    };
    const SAVER: Power = Power {
        on_battery: false,
        power_saver: true,
    };

    #[test]
    fn nothing_is_held_back_unless_asked() {
        assert_eq!(reason(false, false, BATTERY, true), Reason::None);
        assert_eq!(reason(false, false, SAVER, true), Reason::None);
        assert_eq!(reason(true, true, PLUGGED_IN, false), Reason::None);
    }

    #[test]
    fn each_option_answers_for_its_own_reason() {
        assert_eq!(reason(true, false, BATTERY, true), Reason::Battery);
        assert_eq!(reason(true, false, SAVER, false), Reason::PowerSaver);
        assert_eq!(reason(true, false, PLUGGED_IN, true), Reason::None);
        assert_eq!(reason(false, true, BATTERY, false), Reason::None);
        assert_eq!(reason(false, true, BATTERY, true), Reason::Metered);
        // Battery is named first when more than one holds.
        assert_eq!(reason(true, true, BATTERY, true), Reason::Battery);
    }

    #[test]
    fn the_test_hook() {
        assert_eq!(pretend("battery"), (BATTERY, false));
        assert_eq!(pretend("powersaver, metered"), (SAVER, true));
        assert_eq!(pretend(""), (PLUGGED_IN, false));
    }
}
