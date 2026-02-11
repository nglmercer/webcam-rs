use log::LevelFilter;

/// Initialize the logger with improved formatting and filtering
///
/// Features:
/// - Timestamps in all log messages
/// - Module name and log level
/// - Colors for different log levels (in debug mode)
/// - Configurable via RUST_LOG environment variable
/// - In release mode, defaults to Warn level to catch issues in production
/// - Filters noisy dependencies (wgpu, pixels) to reduce log spam
pub fn init() {
    let mut builder = env_logger::Builder::new();

    if cfg!(debug_assertions) {
        // En modo debug: permitir Debug para nuestra aplicación
        // pero filtrar wgpu, pixels y otras dependencias ruidosas
        builder
            .filter_module("wgpu", LevelFilter::Warn)
            .filter_module("wgpu_core", LevelFilter::Warn)
            .filter_module("wgpu_hal", LevelFilter::Error) // Suppress "Suboptimal present" warnings
            .filter_module("naga", LevelFilter::Warn) // Suppress shader compilation debug logs
            .filter_module("pixels", LevelFilter::Warn)
            .filter_level(LevelFilter::Debug);
    } else {
        // En release: Info level for our app, but filter noisy deps
        builder
            .filter_module("wgpu", LevelFilter::Warn)
            .filter_module("wgpu_core", LevelFilter::Warn)
            .filter_module("wgpu_hal", LevelFilter::Error) // Suppress "Suboptimal present" warnings
            .filter_module("naga", LevelFilter::Warn)
            .filter_module("pixels", LevelFilter::Warn)
            .filter_level(LevelFilter::Info);
    }

    builder
        .format_timestamp_millis()
        .format_level(true)
        .format_target(true)
        .parse_default_env()
        .init();

    log::info!("Logger initialized (debug mode with filtered dependencies)");
}
