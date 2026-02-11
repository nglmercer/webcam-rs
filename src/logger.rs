use log::LevelFilter;

/// Initialize the logger with improved formatting and filtering
///
/// Features:
/// - Timestamps in all log messages
/// - Module name and log level
/// - Colors for different log levels (in debug mode)
/// - Configurable via RUST_LOG environment variable
/// - In release mode, defaults to Warn level to catch issues in production
pub fn init() {
    // Always use env_logger, even in release
    // Users can control verbosity with RUST_LOG env var
    // Default: info in debug, warn in release
    let default_filter = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Warn
    };

    env_logger::Builder::new()
        .filter_level(default_filter)
        .format_timestamp_millis()
        .format_level(true)
        .format_target(true)
        .parse_default_env()
        .init();

    log::info!("Logger initialized in debug mode");
}
