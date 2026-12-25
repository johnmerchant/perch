use crate::bus::{self, At, Bus, PROPERTIES};
use dbus::channel::BusType;
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub on_battery: bool,
    pub power_saver: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    None,
    Battery,
    PowerSaver,
    Metered,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Battery => "battery",
            Self::PowerSaver => "powersaver",
            Self::Metered => "metered",
        }
    }
}

pub fn reason(save_on_power: bool, save_on_metered: bool, power: Power, metered: bool) -> Reason {
    if save_on_power && power.on_battery {
        Reason::Battery
    } else if save_on_power && power.power_saver {
        Reason::PowerSaver
    } else if save_on_metered && metered {
        Reason::Metered
    } else {
        Reason::None
    }
}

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

const POWER_SAVER_NEEDING_NO_FLATPAK_PERMISSION: Property = Property {
    bus: BusType::Session,
    of: At {
        service: "org.freedesktop.portal.Desktop",
        path: "/org/freedesktop/portal/desktop",
        interface: "org.freedesktop.portal.PowerProfileMonitor",
    },
    name: "power-saver-enabled",
};

const ANSWER_WITHIN: Duration = Duration::from_secs(5);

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

    fn take_in_signals(&self) -> bool {
        let _ = self.bus.read_write(Some(Duration::ZERO));
        let mut any = false;
        while let Some(message) = self.bus.pop_message() {
            any |= message.member().is_some_and(|m| &*m == "PropertiesChanged");
        }
        any
    }

    fn would_not_wake_poll_for_ever(&self) -> bool {
        self.bus.is_connected()
    }
}

pub struct Watch {
    _closing_ends_thread: UnixStream,
}

pub fn watch(changed: impl Fn(Power) + Send + 'static) -> std::io::Result<Watch> {
    let (ours, theirs) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("power".into())
        .spawn(move || follow(&theirs, changed))?;
    Ok(Watch {
        _closing_ends_thread: ours,
    })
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
    let mut saver = open(&POWER_SAVER_NEEDING_NO_FLATPAK_PERMISSION);
    let read = |followed: Option<&Followed>| {
        followed.is_some_and(|f| match f.read() {
            Ok(on) => on,
            Err(no_upower_or_portal) => {
                log::debug!("cannot read {}: {no_upower_or_portal}", f.property.name);
                false
            }
        })
    };
    let mut last = None;
    loop {
        loop {
            let power = Power {
                on_battery: read(battery.as_ref()),
                power_saver: read(saver.as_ref()),
            };
            if last != Some(power) {
                last = Some(power);
                changed(power);
            }
            let more_came_while_reading = [&battery, &saver]
                .into_iter()
                .flatten()
                .any(Followed::take_in_signals);
            if !more_came_while_reading {
                break;
            }
        }
        battery = battery.filter(Followed::would_not_wake_poll_for_ever);
        saver = saver.filter(Followed::would_not_wake_poll_for_ever);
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
    }

    #[test]
    fn battery_is_named_first_when_more_than_one_holds() {
        assert_eq!(reason(true, true, BATTERY, true), Reason::Battery);
    }

    #[test]
    fn the_test_hook() {
        assert_eq!(pretend("battery"), (BATTERY, false));
        assert_eq!(pretend("powersaver, metered"), (SAVER, true));
        assert_eq!(pretend(""), (PLUGGED_IN, false));
    }
}
