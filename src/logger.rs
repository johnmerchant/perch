//! Perch's own messages (`log::warn!` and the rest) on standard error,
//! beside Qt's. `PERCH_LOG` sets how much: `error`, `warn`, `info` (the
//! default) or `debug`, or `trace`. The libraries Perch uses say only their
//! warnings and errors unless it is `trace`.

use log::{Level, LevelFilter, Log, Metadata, Record};

struct Logger;

static LOGGER: Logger = Logger;

/// The level named by `PERCH_LOG`'s value; `info` when unset or unknown.
fn level(setting: Option<&str>) -> LevelFilter {
    match setting
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("off") => LevelFilter::Off,
        Some("error") => LevelFilter::Error,
        Some("warn" | "warning") => LevelFilter::Warn,
        Some("debug") => LevelFilter::Debug,
        Some("trace") => LevelFilter::Trace,
        _ => LevelFilter::Info,
    }
}

/// Whether a message from `target` at `at` is shown at `level`: Perch's
/// own up to the level, other crates' only warnings and errors (all of
/// them at `trace`).
fn shows(level: LevelFilter, target: &str, at: Level) -> bool {
    let ours = target == "perch" || target.starts_with("perch::");
    if ours || level == LevelFilter::Trace {
        at <= level
    } else {
        at <= Level::Warn && at <= level
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        shows(log::max_level(), metadata.target(), metadata.level())
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "perch {}: {}",
                record.level().as_str().to_ascii_lowercase(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

/// Send `log` messages to standard error; once, at start.
pub fn init() {
    let level = level(std::env::var("PERCH_LOG").ok().as_deref());
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_level() {
        assert_eq!(level(None), LevelFilter::Info);
        assert_eq!(level(Some("DEBUG")), LevelFilter::Debug);
        assert_eq!(level(Some(" warn ")), LevelFilter::Warn);
        assert_eq!(level(Some("nonsense")), LevelFilter::Info);
    }

    #[test]
    fn libraries_say_only_warnings() {
        assert!(shows(LevelFilter::Info, "perch::events", Level::Info));
        assert!(!shows(LevelFilter::Info, "perch::events", Level::Debug));
        assert!(!shows(LevelFilter::Debug, "ureq::unit", Level::Debug));
        assert!(shows(LevelFilter::Debug, "ureq::unit", Level::Warn));
        assert!(shows(LevelFilter::Trace, "ureq::unit", Level::Debug));
        assert!(!shows(LevelFilter::Error, "perch", Level::Warn));
    }
}
