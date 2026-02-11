// Test binary for rdev key detection
// Run with: cargo run --bin test_rdev

use rdev::{listen, EventType, Key};
use std::io::{self, Write};

fn callback(event: rdev::Event) {
    match event.event_type {
        EventType::KeyPress(key) => {
            println!("Key PRESSED: {:?}", key);
            io::stdout().flush().unwrap();
        }
        EventType::KeyRelease(key) => {
            println!("Key RELEASED: {:?}", key);
            io::stdout().flush().unwrap();
        }
        _ => {}
    }
}

fn main() {
    println!("=== rdev Key Detection Test ===");
    println!("Press any keys to see their rdev::Key enum values");
    println!("Press Escape to quit\n");

    // This will fail on Wayland without proper permissions
    if let Err(e) = listen(callback) {
        eprintln!("Error: Could not start rdev listener: {:?}", e);
        eprintln!("\nThis is likely due to one of the following:");
        eprintln!("1. On Wayland: Need to run with input device permissions");
        eprintln!("2. Another application is capturing input");
        eprintln!("3. X11/Wayland display server access issues");
        eprintln!(
            "\nTry running with: sudo {}",
            std::env::args().next().unwrap_or("test_rdev".to_string())
        );
    }
}
