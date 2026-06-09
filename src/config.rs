//! Tiny persistence for the last-used ESP32 address, stored next to the binary so it
//! survives across launches on the R36S (`/roms/ports/...`).

use std::fs;
use std::path::PathBuf;

const CONFIG_FILE: &str = "espn64.conf";
const GAME_FILE: &str = "espn64_game.conf";

fn path_for(file: &str) -> PathBuf {
    // Prefer the directory the binary lives in; fall back to the current directory.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(file);
        }
    }
    PathBuf::from(file)
}

fn read_first_line(file: &str) -> Option<String> {
    let s = fs::read_to_string(path_for(file)).ok()?;
    let line = s.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

/// Loads the last-used address (`host:port`), if any.
pub fn load_address() -> Option<String> {
    read_first_line(CONFIG_FILE)
}

/// Saves the last-used address. Best-effort; failures are ignored.
pub fn save_address(addr: &str) {
    let _ = fs::write(path_for(CONFIG_FILE), format!("{}\n", addr));
}

/// Loads the last active game basename (used to name synced saves), if any.
pub fn load_game() -> Option<String> {
    read_first_line(GAME_FILE)
}

/// Saves the active game basename. Best-effort; failures are ignored.
pub fn save_game(name: &str) {
    let _ = fs::write(path_for(GAME_FILE), format!("{}\n", name));
}
