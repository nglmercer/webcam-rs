use log::LevelFilter;

/// Initialize the logger
/// In debug builds, initializes env_logger with default filter (info level)
/// In release builds, initializes a no-op logger that discards all log messages
pub fn init() {
    if cfg!(debug_assertions) {
        // In debug mode, initialize env_logger
        env_logger::Builder::new()
            .filter_level(LevelFilter::Info)
            .parse_default_env()
            .init();
        log::info!("Logger initialized in debug mode");
    } else {
        // In release mode, initialize a no-op logger
        struct NoOpLogger;

        impl log::Log for NoOpLogger {
            fn enabled(&self, _metadata: &log::Metadata) -> bool {
                false
            }

            fn log(&self, _record: &log::Record) {}

            fn flush(&self) {}
        }

        let _ = log::set_boxed_logger(Box::new(NoOpLogger))
            .map(|()| log::set_max_level(LevelFilter::Off));
    }
}
