#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt's bridge generates unsafe FFI glue and takes no attribute itself"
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
        #[qproperty(bool, on_power, cxx_name = "onPower", READ, WRITE = set_on_power, NOTIFY)]
        #[qproperty(bool, on_metered, cxx_name = "onMetered", READ, WRITE = set_on_metered, NOTIFY)]
        #[qproperty(QString, reason)]
        #[qproperty(bool, overridden, READ, WRITE = set_overridden, NOTIFY)]
        #[qproperty(bool, saving)]
        type PowerSaver = super::PowerSaverRust;

        #[cxx_name = "setOnPower"]
        fn set_on_power(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setOnMetered"]
        fn set_on_metered(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setOverridden"]
        fn set_overridden(self: Pin<&mut Self>, on: bool);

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
                        let sent_before_turned_off = !this.on_power;
                        if !sent_before_turned_off {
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
        let turned_on_while_held_back = setting && self.saving;
        if turned_on_while_held_back {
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
