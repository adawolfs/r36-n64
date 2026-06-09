//! SDL2 Pokédex UI for the espN64 R36S remote-control app.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use sdl2::event::Event;
use sdl2::keyboard::Keycode;

#[path = "../app.rs"]
mod app;
#[path = "../config.rs"]
mod config;
#[path = "../gfx.rs"]
mod gfx;
#[path = "../input_map.rs"]
mod input_map;
#[path = "../input_state.rs"]
mod input_state;
#[path = "../menu_ui.rs"]
mod menu_ui;
#[path = "../net.rs"]
mod net;
#[allow(dead_code)]
#[path = "../pokemon_data.rs"]
mod pokemon_data;
#[path = "../save_metadata.rs"]
mod save_metadata;
#[allow(dead_code)]
#[path = "../sdl_input.rs"]
mod sdl_input;
#[allow(dead_code)]
#[path = "../theme.rs"]
mod theme;
#[path = "../ui.rs"]
mod ui;

fn main() {
    if let Err(e) = run() {
        eprintln!("[pokedex] fatal: {e}");
        std::process::exit(1);
    }
}

fn log_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("pokedex.log")))
        .unwrap_or_else(|| PathBuf::from("pokedex.log"))
}

fn log_line(s: &str) {
    eprintln!("[pokedex] {s}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = writeln!(f, "{s}");
    }
}

fn run() -> Result<(), String> {
    let _ = std::fs::write(log_path(), "");
    let mut gfx = gfx::Gfx::new("espN64 Pokédex")?;
    let size = gfx.size();
    let (display_w, display_h) = gfx.display_size();
    log_line(&format!(
        "display: {display_w}x{display_h}; window: {}x{}",
        size.0, size.1
    ));

    let controller_subsystem = gfx.game_controller_subsystem()?;
    let joystick_subsystem = gfx.joystick_subsystem()?;
    let mut input = sdl_input::SdlInput::open(&controller_subsystem, &joystick_subsystem)?;
    log_line(&format!(
        "controllers: {}; joysticks: {}",
        input.controller_count(),
        input.joystick_count()
    ));

    let texture_creator = gfx.texture_creator();
    let mut texture_cache = gfx::TextureCache::new();
    let mut app = app::App::new();

    'main: loop {
        for event in gfx.event_pump().poll_iter() {
            input.apply_event(&event);
            match event {
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } => break 'main,
                _ => {}
            }
        }

        let edges = input.edges();
        if let app::Signal::Quit = app.update(input.state(), &edges) {
            break 'main;
        }

        let palette = theme::sdl::PALETTE;
        gfx.clear(palette.shell_red);
        ui::render(
            gfx.canvas(),
            &texture_creator,
            &mut texture_cache,
            size,
            &app,
            input.state(),
        )?;
        gfx.present();
        input.finish_frame();
        std::thread::sleep(Duration::from_millis(8));
    }

    app.shutdown();
    texture_cache.clear();
    Ok(())
}
