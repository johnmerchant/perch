use log::{Level, LevelFilter, Log, Metadata, Record};

struct Logger;

static LOGGER: Logger = Logger;

fn level_or_info(setting: Option<&str>) -> LevelFilter {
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

pub fn init() {
    let level = level_or_info(std::env::var("PERCH_LOG").ok().as_deref());
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_is_info_when_unset_or_unknown() {
        assert_eq!(level_or_info(None), LevelFilter::Info);
        assert_eq!(level_or_info(Some("DEBUG")), LevelFilter::Debug);
        assert_eq!(level_or_info(Some(" warn ")), LevelFilter::Warn);
        assert_eq!(level_or_info(Some("nonsense")), LevelFilter::Info);
    }

    #[test]
    fn libraries_say_only_warnings_and_errors_except_at_trace() {
        assert!(shows(LevelFilter::Info, "perch::events", Level::Info));
        assert!(!shows(LevelFilter::Info, "perch::events", Level::Debug));
        assert!(!shows(LevelFilter::Debug, "ureq::unit", Level::Debug));
        assert!(shows(LevelFilter::Debug, "ureq::unit", Level::Warn));
        assert!(shows(LevelFilter::Trace, "ureq::unit", Level::Debug));
        assert!(!shows(LevelFilter::Error, "perch", Level::Warn));
    }
}
