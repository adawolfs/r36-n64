//! SDL2 Pokédex screens rendered from `App` state.

use std::time::{SystemTime, UNIX_EPOCH};

use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::{Canvas, TextureCreator};
use sdl2::video::{Window, WindowContext};

use crate::app::{App, BrowseKind, Screen};
use crate::gfx::{self, PokedexFrame, TextureCache};
use crate::input_state::JoystickState;
use crate::save_metadata::{SaveMetadata, SaveStatus};
use crate::theme;

pub fn render<'tc>(
    canvas: &mut Canvas<Window>,
    creator: &'tc TextureCreator<WindowContext>,
    textures: &mut TextureCache<'tc>,
    size: (u32, u32),
    app: &App,
    state: &JoystickState,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let frame = PokedexFrame::from_size(size.0, size.1);
    let active = state.buttons.iter().any(|&b| b);
    gfx::draw_pokedex_frame(canvas, &frame, &palette, active)?;

    let title = match app.screen {
        Screen::AddressEntry => "POKEDEX LINK",
        Screen::Playing => "POKEDEX STATUS",
        Screen::Browser => "POKEDEX STORAGE",
    };
    let title_x = frame.header.x() + frame.unit * 7;
    let title_max = (frame.shell.x() + frame.shell.width() as i32) - title_x - frame.unit;
    let scale = gfx::fit_scale(title, (frame.unit / 8).max(1), title_max);
    gfx::draw_text(
        canvas,
        title_x,
        frame.header.y() + frame.unit,
        scale,
        title,
        palette.shell_text,
    )?;

    match app.screen {
        Screen::AddressEntry => render_address(canvas, &frame, app)?,
        Screen::Playing => render_playing(canvas, creator, textures, &frame, app, state)?,
        Screen::Browser => render_browser(canvas, &frame, app)?,
    }
    render_status(canvas, &frame, app)?;
    Ok(())
}

fn render_address(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let mut x = frame.screen_inner.x() + frame.unit;
    let mut y = frame.screen_inner.y() + frame.unit;
    // Row advances ~138*scale px ("000.000.000.000:00000" with gaps); keep it in the screen.
    let octet_max = frame.screen_inner.width() as i32 - frame.unit * 2;
    let scale = (frame.unit / 6).max(1).min((octet_max / 138).max(1));
    draw_screen_title(canvas, frame, "LINK TARGET")?;
    y += frame.unit * 2;

    // A field is drawn highlighted when selected; returns the new x after the text.
    let draw_field =
        |canvas: &mut Canvas<Window>, x: i32, text: &str, selected: bool| -> Result<i32, String> {
            if selected {
                let bg = Rect::new(
                    x - scale,
                    y - scale,
                    (text.len() as i32 * 6 * scale + scale * 2) as u32,
                    (9 * scale) as u32,
                );
                gfx::fill_rect(canvas, bg, palette.light_yellow)?;
                gfx::draw_text(canvas, x, y, scale, text, palette.screen_bg)?;
            } else {
                gfx::draw_text(canvas, x, y, scale, text, palette.screen_fg)?;
            }
            Ok(x + text.len() as i32 * 6 * scale)
        };

    for i in 0..4 {
        let text = format!("{:03}", app.octets[i]);
        x = draw_field(canvas, x, &text, i == app.octet_sel)? + scale * 3;
        if i < 3 {
            gfx::draw_text(canvas, x, y, scale, ".", palette.screen_fg)?;
            x += 6 * scale;
        }
    }
    // Port is the 5th field, after a ":" separator.
    gfx::draw_text(canvas, x, y, scale, ":", palette.screen_fg)?;
    x += 6 * scale;
    let port_text = format!("{}", app.port);
    draw_field(canvas, x, &port_text, app.octet_sel == 4)?;

    y += frame.unit * 2;
    draw_line(canvas, frame, y, "DPAD FIELD  UP/DOWN VALUE")?;
    y += frame.unit;
    draw_line(canvas, frame, y, "L/R JUMP 10  A LINK")?;
    y += frame.unit;
    draw_line(canvas, frame, y, "STATUS READY FOR N64")?;
    Ok(())
}

fn render_playing<'tc>(
    canvas: &mut Canvas<Window>,
    _creator: &'tc TextureCreator<WindowContext>,
    _textures: &mut TextureCache<'tc>,
    frame: &PokedexFrame,
    app: &App,
    _state: &JoystickState,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let pad = (frame.unit / 2).max(5);
    let gap = (frame.unit / 3).max(4);
    let screen = inset(frame.screen_inner, pad);
    let usable_h = screen.height() as i32;
    let game_h = (usable_h * 30 / 100).max(frame.unit * 3);
    let save_h = (usable_h * 31 / 100).max(frame.unit * 4);
    let party_h = (usable_h - game_h - save_h - gap * 2).max(frame.unit * 3);

    let game_panel = Rect::new(screen.x(), screen.y(), screen.width(), game_h as u32);
    let save_panel = Rect::new(
        screen.x(),
        game_panel.y() + game_panel.height() as i32 + gap,
        screen.width(),
        save_h as u32,
    );
    let party_panel = Rect::new(
        screen.x(),
        save_panel.y() + save_panel.height() as i32 + gap,
        screen.width(),
        party_h as u32,
    );

    let game_content = draw_lcd_panel(canvas, game_panel, "GAME")?;
    let title = active_game_title(app);
    let meta = app.save_metadata();
    let title_scale = (frame.unit / 5).max(1).min(2);
    draw_scrolled_text(
        canvas,
        game_content.x(),
        game_content.y(),
        title_scale,
        &title,
        game_content.width() as i32,
        palette.screen_fg,
    )?;
    let family = meta.family.as_ref().map(|f| f.label()).unwrap_or("UNKNOWN");
    let source = if app.cartridge_title().is_some() {
        "CARTRIDGE ACTIVE"
    } else {
        "WAITING FOR GAME"
    };
    let game_line = format!("{}   {}   {}", source, meta.status.label(), family);
    draw_scrolled_text(
        canvas,
        game_content.x(),
        game_content.y() + title_scale * 10,
        panel_body_scale(game_content, 2, 1),
        &game_line,
        game_content.width() as i32,
        palette.screen_dim,
    )?;

    let save_content = draw_lcd_panel(canvas, save_panel, "TRAINER")?;
    let trainer = meta.trainer_name.as_deref().unwrap_or("UNKNOWN");
    let player = meta
        .player_id
        .map(|id| format!("{:05}", id))
        .unwrap_or_else(|| "-----".to_string());
    let save_scale = panel_body_scale(save_content, 4, frame.unit / 8);
    draw_pair(canvas, save_content, 0, save_scale, "NAME", trainer, true)?;
    draw_pair(canvas, save_content, 1, save_scale, "ID", &player, false)?;
    draw_pair(
        canvas,
        save_content,
        2,
        save_scale,
        "STATE",
        meta.status.label(),
        false,
    )?;
    draw_pair(
        canvas,
        save_content,
        3,
        save_scale,
        "PARTY",
        &format!("{}/6", meta.party_count()),
        false,
    )?;

    let party_content = draw_lcd_panel(canvas, party_panel, "PARTY")?;
    draw_party(canvas, frame, party_content, meta)?;
    Ok(())
}

fn active_game_title(app: &App) -> String {
    clean(app.cartridge_title().unwrap_or("NO GAME LOADED"))
}

fn draw_party(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    area: Rect,
    meta: &SaveMetadata,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let x = area.x();
    let y = area.y();
    let max_w = area.width() as i32;
    let scale = panel_body_scale(area, 4, frame.unit / 10);

    if meta.party.is_empty() {
        let empty = if meta.status == SaveStatus::Loaded {
            "NO PARTY DATA"
        } else {
            "LOAD SAVE TO INSPECT"
        };
        draw_scrolled_text(canvas, x, y, scale, empty, max_w, palette.screen_fg)?;
        return Ok(());
    }

    let cols = if max_w >= scale * 102 { 2 } else { 1 };
    let col_w = max_w / cols;
    for (i, member) in meta.party.iter().take(6).enumerate() {
        let col = if cols == 2 { i % 2 } else { 0 };
        let row = if cols == 2 { i / 2 } else { i };
        let px = x + col as i32 * col_w;
        let py = y + row as i32 * scale * 10;
        let text = format!("{} {}", member.slot, member.display_name());
        draw_scrolled_text(
            canvas,
            px,
            py,
            scale,
            &text,
            col_w.saturating_sub(scale * 3),
            palette.screen_fg,
        )?;
    }
    Ok(())
}

fn draw_lcd_panel(canvas: &mut Canvas<Window>, area: Rect, title: &str) -> Result<Rect, String> {
    let palette = theme::sdl::PALETTE;
    let edge = 2;
    let header_scale = ((area.height() as i32 / 46).max(1)).min(2);
    let header_pad = (header_scale * 2).max(2);
    let header_h = header_scale * 9 + header_pad * 2;
    let content_pad = (header_scale * 3).max(4);

    gfx::fill_rect(canvas, area, palette.screen_bg)?;
    gfx::outline_rect(canvas, area, palette.screen_edge_dark)?;
    gfx::outline_rect(canvas, inset(area, edge), palette.screen_edge)?;
    for y in (area.y() + header_h + content_pad..area.y() + area.height() as i32 - content_pad)
        .step_by((header_scale * 6).max(4) as usize)
    {
        gfx::line(
            canvas,
            area.x() + content_pad,
            y,
            area.x() + area.width() as i32 - content_pad,
            y,
            palette.screen_grid,
        )?;
    }

    let header = Rect::new(
        area.x() + edge,
        area.y() + edge,
        area.width().saturating_sub((edge * 2) as u32),
        header_h as u32,
    );
    gfx::fill_rect(canvas, header, palette.screen_dim)?;
    gfx::draw_text(
        canvas,
        header.x() + header_pad,
        header.y() + header_pad,
        header_scale,
        title,
        palette.light_yellow,
    )?;
    let content_y = header.y() + header.height() as i32 + content_pad;
    let content_bottom = area.y() + area.height() as i32 - content_pad;
    Ok(Rect::new(
        area.x() + content_pad,
        content_y,
        area.width().saturating_sub((content_pad * 2) as u32),
        (content_bottom - content_y).max(1) as u32,
    ))
}

fn panel_body_scale(area: Rect, rows: i32, max_scale: i32) -> i32 {
    let vertical = ((area.height() as i32) / (rows.max(1) * 10)).max(1);
    vertical.min(max_scale.max(1)).max(1)
}

fn draw_pair(
    canvas: &mut Canvas<Window>,
    area: Rect,
    row: i32,
    scale: i32,
    label: &str,
    value: &str,
    scroll: bool,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let y = area.y() + row * scale * 10;
    if y + scale * 7 > area.y() + area.height() as i32 {
        return Ok(());
    }
    let label_w = scale * 42;
    let value_x = area.x() + label_w + scale * 4;
    let value_w = area.width() as i32 - label_w - scale * 4;
    gfx::draw_text(canvas, area.x(), y, scale, label, palette.light_yellow)?;
    if scroll {
        draw_scrolled_text(canvas, value_x, y, scale, value, value_w, palette.screen_fg)
    } else {
        draw_fitted_text(canvas, value_x, y, scale, value, value_w, palette.screen_fg)
    }
}

fn draw_fitted_text(
    canvas: &mut Canvas<Window>,
    x: i32,
    y: i32,
    scale: i32,
    text: &str,
    max_w: i32,
    color: Color,
) -> Result<(), String> {
    let max_chars = (max_w / (scale.max(1) * 6)).max(1) as usize;
    gfx::draw_text(canvas, x, y, scale, &clip(&clean(text), max_chars), color)?;
    Ok(())
}

fn draw_scrolled_text(
    canvas: &mut Canvas<Window>,
    x: i32,
    y: i32,
    scale: i32,
    text: &str,
    max_w: i32,
    color: Color,
) -> Result<(), String> {
    let max_chars = (max_w / (scale.max(1) * 6)).max(1) as usize;
    gfx::draw_text(canvas, x, y, scale, &scroll_text(text, max_chars), color)?;
    Ok(())
}

fn scroll_text(text: &str, max_chars: usize) -> String {
    let text = clean(text);
    let len = text.chars().count();
    if len <= max_chars {
        return text;
    }
    let gap = "   ";
    let looped = format!("{}{}{}", text, gap, text);
    let span = len + gap.chars().count();
    let start = scroll_phase(span);
    looped.chars().skip(start).take(max_chars).collect()
}

fn scroll_phase(span: usize) -> usize {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as usize)
        .unwrap_or(0);
    (millis / 180) % span.max(1)
}

fn render_browser(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    // Rows are clipped to 36 chars; keep that width inside the screen.
    let row_max = frame.screen_inner.width() as i32 - frame.unit * 2;
    let scale = (frame.unit / 10).max(1).min((row_max / (36 * 6)).max(1));
    let mut y = frame.screen_inner.y() + frame.unit;
    let x = frame.screen_inner.x() + frame.unit;
    let title = match app.browser.as_ref().map(|b| b.kind) {
        Some(BrowseKind::Rom) => "ROM INDEX",
        Some(BrowseKind::Save) => "SAVE INDEX",
        None => "DATA INDEX",
    };
    draw_screen_title(canvas, frame, title)?;
    y += frame.unit;
    if let Some(browser) = app.browser.as_ref() {
        draw_scrolled_text(
            canvas,
            x,
            y,
            scale,
            &browser.cwd.display().to_string(),
            row_max,
            palette.screen_fg,
        )?;
        y += frame.unit;
        let hud = format!(
            "ENTRY {}/{}  A OPEN  B BACK",
            (browser.sel + 1).min(browser.entries.len()),
            browser.entries.len()
        );
        gfx::draw_text(canvas, x, y, scale, &clip(&hud, 36), palette.light_yellow)?;
        y += frame.unit;
        let visible =
            ((frame.screen_inner.height() as i32 - frame.unit * 3) / (scale * 9)).max(1) as usize;
        let start = browser.sel.saturating_sub(visible.saturating_sub(1));
        for (i, entry) in browser.entries.iter().enumerate().skip(start).take(visible) {
            let selected = i == browser.sel;
            let marker = if selected { ">" } else { " " };
            let kind = if entry.is_dir { "BOX" } else { "PK" };
            let line = format!("{}{} {}", marker, kind, clean(&entry.name));
            if selected {
                gfx::fill_rect(
                    canvas,
                    Rect::new(
                        x - scale,
                        y - scale,
                        frame
                            .screen_inner
                            .width()
                            .saturating_sub((frame.unit * 2) as u32),
                        (9 * scale) as u32,
                    ),
                    palette.light_yellow,
                )?;
                draw_scrolled_text(canvas, x, y, scale, &line, row_max, palette.screen_bg)?;
            } else {
                draw_fitted_text(canvas, x, y, scale, &line, row_max, palette.screen_fg)?;
            }
            y += scale * 9;
        }
        if browser.entries.is_empty() {
            gfx::draw_text(canvas, x, y, scale, "NO MATCHING FILES", palette.screen_fg)?;
            y += frame.unit;
            gfx::draw_text(
                canvas,
                x,
                y,
                scale,
                "B GOES UP A DIRECTORY",
                palette.screen_fg,
            )?;
        }
    }
    Ok(())
}

fn render_status(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let want = (frame.unit / 10).max(1);
    let y = frame.shell.y() + frame.shell.height() as i32 - frame.unit * 2;
    let shell_right = frame.shell.x() + frame.shell.width() as i32;

    // Right-align the quit hint from its own measured width.
    let quit = "SEL+START QUIT";
    let quit_scale = gfx::fit_scale(quit, want, frame.shell.width() as i32 / 3);
    let quit_x = shell_right - gfx::text_width(quit, quit_scale) - frame.unit;
    gfx::draw_text(canvas, quit_x, y, quit_scale, quit, palette.shell_text)?;

    // Status fills the space left of the quit hint.
    let status_x = frame.shell.x() + frame.unit;
    let status_max = (quit_x - frame.unit) - status_x;
    let status_scale = want.min((status_max / 36).max(1)).max(1);
    draw_scrolled_text(
        canvas,
        status_x,
        y,
        status_scale,
        &app.status,
        status_max,
        palette.shell_text,
    )?;
    Ok(())
}

fn draw_screen_title(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    text: &str,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let x = frame.screen_inner.x() + frame.unit;
    let y = frame.screen_inner.y() + frame.unit / 2;
    let max_w = frame.screen_inner.width() as i32 - frame.unit * 2;
    let scale = gfx::fit_scale(text, (frame.unit / 9).max(1), max_w);
    gfx::draw_text(canvas, x, y, scale, text, palette.light_yellow)?;
    gfx::line(
        canvas,
        x,
        y + scale * 9,
        x + max_w,
        y + scale * 9,
        palette.screen_dim,
    )?;
    Ok(())
}

fn inset(rect: Rect, by: i32) -> Rect {
    Rect::new(
        rect.x() + by,
        rect.y() + by,
        rect.width().saturating_sub((by * 2) as u32),
        rect.height().saturating_sub((by * 2) as u32),
    )
}

fn draw_line(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    y: i32,
    text: &str,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let max_w = frame.screen_inner.width() as i32 - frame.unit * 2;
    let scale = gfx::fit_scale(text, (frame.unit / 8).max(1), max_w);
    gfx::draw_text(
        canvas,
        frame.screen_inner.x() + frame.unit,
        y,
        scale,
        text,
        palette.screen_fg,
    )?;
    Ok(())
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii() { c } else { ' ' })
        .collect()
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}
