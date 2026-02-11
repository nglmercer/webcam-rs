# webcam-rs

A minimal Rust webcam application with system tray support.

## Features

- Cross-platform webcam capture (Linux, Windows, macOS)
- System tray icon with quick controls
- Configurable hotkeys
- Simple GTK-based UI on Linux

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