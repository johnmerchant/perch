//! `PowerSaver`: whether the camera grid should hold back its live video,
//! on battery (or in Power Saver mode) or on a metered network, as the
//! user chose. With both options off it follows nothing. The rule and the
//! D-Bus side are in `power`; the network's is Qt's, in `native`.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The settings: save on battery or in Power Saver mode, and on a
        /// metered network.
        #[qproperty(bool, on_power, cxx_name = "onPower", READ, WRITE = set_on_power, NOTIFY)]
        #[qproperty(bool, on_metered, cxx_name = "onMetered", READ, WRITE = set_on_metered, NOTIFY)]
        /// What there is to save for: "battery", "powersaver", "metered",
        /// or "" for nothing.
        #[qproperty(QString, reason)]
        /// The user wants video for now all the same. Forgotten when the
        /// reason goes away, and when Perch quits.
        #[qproperty(bool, overridden, READ, WRITE = set_overridden, NOTIFY)]
        /// Hold video back: there is a reason, and it is not overridden.
        #[qproperty(bool, saving)]
        type PowerSaver = super::PowerSaverRust;

        #[cxx_name = "setOnPower"]
        fn set_on_power(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setOnMetered"]
        fn set_on_metered(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setOverridden"]
        fn set_overridden(self: Pin<&mut Self>, on: bool);

        /// The grid's video switch was turned `on` or off while its
        /// setting was `setting`: the setting to keep. Turning on video
        /// that is held back overrides that, and keeps the setting.
        #[qinvokable]
        fn switched(self: Pin<&mut Self>, setting: bool, on: bool) -> bool;
    }

    impl cxx_qt::Threading for PowerSaver {}
}

use crate::power::{self, Power, Reason};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

#[derive(Default)]
pub struct PowerSaverRust {
    on_power: bool,
    on_metered: bool,
    reason: QString,
    overridden: bool,
    saving: bool,
    power: Power,
    metered: bool,
    /// Only while their options are on.
    power_watch: Option<power::Watch>,
    metered_watch: Option<cxx_qt::QMetaObjectConnectionGuard>,
}

impl qobject::PowerSaver {
    pub fn set_on_power(mut self: Pin<&mut Self>, on: bool) {
        if self.on_power == on {
            return;
        }
        self.as_mut().rust_mut().on_power = on;
        self.as_mut().rust_mut().power_watch = None;
        self.as_mut().rust_mut().power = Power::default();
        if on {
            if let Some((power, _)) = power::pretended() {
                self.as_mut().rust_mut().power = power;
            } else {
                let qt_thread = self.qt_thread();
                let watch = power::watch(move |power| {
                    let _ = qt_thread.queue(move |mut this| {
                        // Not one still on its way when it was turned off.
                        if this.on_power {
                            this.as_mut().rust_mut().power = power;
                            this.judge();
                        }
                    });
                });
                match watch {
                    Ok(w) => self.as_mut().rust_mut().power_watch = Some(w),
                    Err(e) => log::warn!("cannot follow the power supply: {e}"),
                }
            }
        }
        self.as_mut().on_power_changed();
        self.judge();
    }

    pub fn set_on_metered(mut self: Pin<&mut Self>, on: bool) {
        if self.on_metered == on {
            return;
        }
        self.as_mut().rust_mut().on_metered = on;
        self.as_mut().rust_mut().metered_watch = None;
        self.as_mut().rust_mut().metered = false;
        if on {
            if let Some((_, metered)) = power::pretended() {
                self.as_mut().rust_mut().metered = metered;
            } else {
                let qt_thread = self.qt_thread();
                let watch = crate::native::watch_metered(move |metered| {
                    let _ = qt_thread.queue(move |mut this| {
                        if this.on_metered {
                            this.as_mut().rust_mut().metered = metered;
                            this.judge();
                        }
                    });
                });
                if let Some((metered, guard)) = watch {
                    self.as_mut().rust_mut().metered = metered;
                    self.as_mut().rust_mut().metered_watch = Some(guard);
                }
            }
        }
        self.as_mut().on_metered_changed();
        self.judge();
    }

    pub fn set_overridden(mut self: Pin<&mut Self>, on: bool) {
        if self.overridden != on {
            self.as_mut().rust_mut().overridden = on;
            self.as_mut().overridden_changed();
            self.judge();
        }
    }

    pub fn switched(self: Pin<&mut Self>, setting: bool, on: bool) -> bool {
        if setting && self.saving {
            self.set_overridden(true);
            return true;
        }
        on
    }

    fn judge(mut self: Pin<&mut Self>) {
        let reason = power::reason(self.on_power, self.on_metered, self.power, self.metered);
        if reason == Reason::None && self.overridden {
            self.as_mut().rust_mut().overridden = false;
            self.as_mut().overridden_changed();
        }
        let saving = reason != Reason::None && !self.overridden;
        self.as_mut().set_reason(QString::from(reason.key()));
        self.set_saving(saving);
    }
}
