# webcam-rs

A minimal Rust webcam application with system tray support.

## Features

- Cross-platform webcam capture (Linux, Windows, macOS)
- System tray icon with quick controls
- Configurable hotkeys
- Simple GTK-based UI on Linux

## Logging and Debugging

The application includes comprehensive logging to help with debugging and monitoring:

### Log Levels

- **ERROR**: Critical errors that prevent operation
- **WARN**: Warnings about potential issues
- **INFO**: Important lifecycle events and state changes
- **DEBUG**: Detailed diagnostic information (default in debug builds)
- **TRACE**: Very verbose debugging (use sparingly)

### Controlling Log Verbosity

Use the `RUST_LOG` environment variable to control log level:

```bash
# Show only errors and warnings (default in release builds)
RUST_LOG=warn cargo run --release

# Show info, warnings, and errors (default in debug builds)
RUST_LOG=info cargo run

# Show all debug messages
RUST_LOG=debug cargo run

# Show trace-level logs (very verbose)
RUST_LOG=trace cargo run

# Filter by module (e.g., only camera module)
RUST_LOG=camera=debug cargo run

# Multiple modules with different levels
RUST_LOG=camera=debug,hotkeys=info,tray=warn cargo run
```

### Example Log Output

```
2025-10-02T20:15:41.123Z INFO  logger: Logger initialized (debug=true, default_filter=Info)
2025-10-02T20:15:41.124Z INFO  config: Configuration loaded (always_on_top: false, start_minimized: false, window_size: Medium)
2025-10-02T20:15:41.125Z INFO  camera: Successfully enumerated 2 cameras
2025-10-02T20:15:41.126Z DEBUG camera: Starting camera 'Integrated Camera' (index: 0, frame_rate: 30, resolution: 640x480)
2025-10-02T20:15:41.200Z INFO  camera: Camera stream started successfully
```

### Debugging Tips

1. **Camera issues**: Use `RUST_LOG=camera=debug` to see detailed camera operations
2. **Hotkey problems**: Use `RUST_LOG=hotkeys=debug` to see key parsing and detection
3. **UI/Window issues**: Use `RUST_LOG=ui=debug` for window events
4. **General troubleshooting**: `RUST_LOG=debug` shows all important events

## Requirements

- Rust toolchain (2021 edition)
- GTK3 3.24+ (Linux only)
- V4L2 devices (Linux)

## Building

```bash
cargo build --release
```

## Running

```bash
cargo run --release
```

## Configuration

Configuration file is stored at:

- Linux: `~/.config/webcam-rs/config.toml`
- Windows: `%APPDATA%\webcam-rs\config.toml`
- macOS: `~/Library/Application Support/webcam-rs/config.toml`

## License

MIT