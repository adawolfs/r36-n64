//! SDL2 Pokédex screens rendered from `App` state.

use std::time::{SystemTime, UNIX_EPOCH};

use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::{Canvas, TextureCreator};
use sdl2::video::{Window, WindowContext};

use crate::app::{App, BrowseKind, MenuView, Screen, ACTION_MENU_LABELS};
use crate::gfx::{self, PokedexFrame, TextureCache};
use crate::input_state::JoystickState;
use crate::menu_ui::{self, ListRow};
use crate::save_metadata::{PartyMember, SaveMetadata, SaveStatus};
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
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, "LINK TARGET")?;
    let body = menu_ui::draw_footer(
        canvas,
        &palette,
        metrics,
        content,
        "DPAD FIELD/VALUE  L/R +/-10  A LINK",
    )?;
    let mut x = body.x();
    let y = body.y() + metrics.gap;
    let max_w = body.width() as i32;
    let scale = gfx::fit_scale("000.000.000.000:65535", metrics.text_scale, max_w);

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

    let status_y = y + metrics.row_h * 2;
    menu_ui::draw_fit(
        canvas,
        &palette,
        body.x(),
        status_y,
        metrics.text_scale,
        "READY FOR N64",
        body.width() as i32,
        palette.screen_fg,
    )?;
    Ok(())
}

fn render_playing<'tc>(
    canvas: &mut Canvas<Window>,
    creator: &'tc TextureCreator<WindowContext>,
    textures: &mut TextureCache<'tc>,
    frame: &PokedexFrame,
    app: &App,
    _state: &JoystickState,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);

    // A full-screen Pokemon submenu takes over the play screen when open.
    match app.menu_view {
        MenuView::Party => return render_party_view(canvas, creator, textures, frame, app),
        MenuView::Boxes => {
            return render_placeholder_view(
                canvas,
                frame,
                "BOXES",
                "PC BOXES - READ ONLY",
                "BOX DATA NOT YET PARSED",
            )
        }
        MenuView::Item => {
            return render_placeholder_view(
                canvas,
                frame,
                "ITEM",
                "ITEM POCKETS - READ ONLY",
                "ITEM DATA NOT YET PARSED",
            )
        }
        MenuView::Trainer => return render_trainer_view(canvas, frame, app),
        MenuView::Options => return render_options_view(canvas, frame),
        MenuView::ExitConfirm | MenuView::None => {}
    }
    let screen = metrics.screen_area(frame);
    let gap = metrics.gap;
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

    let game_content = menu_ui::draw_window(canvas, &palette, metrics, game_panel, "GAME")?;
    let title = active_game_title(app);
    let meta = app.save_metadata();
    menu_ui::draw_marquee(
        canvas,
        &palette,
        game_content.x(),
        game_content.y(),
        metrics.text_scale,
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
    let game_line = format!("{}  {}  {}", source, meta.status.label(), family);
    menu_ui::draw_fit(
        canvas,
        &palette,
        game_content.x(),
        game_content.y() + metrics.row_h,
        metrics.small_scale,
        &game_line,
        game_content.width() as i32,
        palette.screen_dim,
    )?;

    let save_content = menu_ui::draw_window(canvas, &palette, metrics, save_panel, "TRAINER")?;
    let trainer = meta.trainer_name.as_deref().unwrap_or("UNKNOWN");
    let player = meta
        .player_id
        .map(|id| format!("{:05}", id))
        .unwrap_or_else(|| "-----".to_string());
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        save_content,
        0,
        "NAME",
        trainer,
        true,
    )?;
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        save_content,
        1,
        "ID",
        &player,
        false,
    )?;
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        save_content,
        2,
        "STATE",
        meta.status.label(),
        false,
    )?;
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        save_content,
        3,
        "PARTY",
        &format!("{}/6", meta.party_count()),
        false,
    )?;

    let party_content = menu_ui::draw_window(canvas, &palette, metrics, party_panel, "PARTY")?;
    draw_party(canvas, metrics, party_content, meta)?;
    if app.menu_view == MenuView::ExitConfirm {
        render_exit_confirm(canvas, frame)?;
    } else if app.action_menu_open {
        render_action_menu(canvas, frame, app)?;
    }
    Ok(())
}

fn active_game_title(app: &App) -> String {
    clean(app.cartridge_title().unwrap_or("NO GAME LOADED"))
}

fn draw_party(
    canvas: &mut Canvas<Window>,
    metrics: menu_ui::Metrics,
    area: Rect,
    meta: &SaveMetadata,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let x = area.x();
    let y = area.y();
    let max_w = area.width() as i32;
    let scale = metrics.small_scale;

    if meta.party.is_empty() {
        let empty = if meta.status == SaveStatus::Loaded {
            "NO PARTY DATA"
        } else {
            "LOAD SAVE TO INSPECT"
        };
        menu_ui::draw_fit(
            canvas,
            &palette,
            x,
            y,
            scale,
            empty,
            max_w,
            palette.screen_fg,
        )?;
        return Ok(());
    }

    let cols = if max_w >= scale * 102 { 2 } else { 1 };
    let col_w = max_w / cols;
    for (i, member) in meta.party.iter().take(6).enumerate() {
        let col = if cols == 2 { i % 2 } else { 0 };
        let row = if cols == 2 { i / 2 } else { i };
        let px = x + col as i32 * col_w;
        let py = y + row as i32 * metrics.row_h;
        let text = format!("{} {}", member.slot, member.display_name());
        menu_ui::draw_fit(
            canvas,
            &palette,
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

fn render_party_view<'tc>(
    canvas: &mut Canvas<Window>,
    creator: &'tc TextureCreator<WindowContext>,
    textures: &mut TextureCache<'tc>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, "POKEMON")?;
    let body = menu_ui::draw_footer(canvas, &palette, metrics, content, "UP/DOWN  A/B BACK")?;

    let meta = app.save_metadata();
    if meta.party.is_empty() {
        menu_ui::draw_fit(
            canvas,
            &palette,
            body.x(),
            body.y(),
            metrics.text_scale,
            "NO PARTY DATA — LOAD A SAVE",
            body.width() as i32,
            palette.screen_fg,
        )?;
        return Ok(());
    }

    let gap = metrics.gap;
    let list_w = (body.width() as i32 * 44 / 100).max(metrics.text_scale * 36);
    let list_area = Rect::new(body.x(), body.y(), list_w as u32, body.height());
    let detail_area = Rect::new(
        body.x() + list_w + gap,
        body.y(),
        (body.width() as i32 - list_w - gap).max(1) as u32,
        body.height(),
    );

    let sel = app.party_sel.min(meta.party.len() - 1);
    let labels: Vec<String> = meta
        .party
        .iter()
        .map(|m| format!("{} {}", m.slot, m.display_name()))
        .collect();
    let rights: Vec<String> = meta
        .party
        .iter()
        .map(|m| {
            m.level
                .map(|l| format!("L{}", l))
                .unwrap_or_else(|| "--".into())
        })
        .collect();
    let rows: Vec<ListRow<'_>> = labels
        .iter()
        .zip(rights.iter())
        .map(|(l, r)| ListRow {
            label: l,
            right: Some(r),
            dim: false,
        })
        .collect();
    menu_ui::draw_list(canvas, &palette, metrics, list_area, &rows, sel)?;

    render_party_detail(
        canvas,
        creator,
        textures,
        metrics,
        detail_area,
        &meta.party[sel],
    )?;
    Ok(())
}

fn render_party_detail<'tc>(
    canvas: &mut Canvas<Window>,
    creator: &'tc TextureCreator<WindowContext>,
    textures: &mut TextureCache<'tc>,
    metrics: menu_ui::Metrics,
    area: Rect,
    mon: &PartyMember,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let side = (area.width() as i32).min(area.height() as i32 / 2).max(16);
    let sprite_rect = Rect::new(
        area.x() + (area.width() as i32 - side) / 2,
        area.y(),
        side as u32,
        side as u32,
    );
    gfx::outline_rect(canvas, sprite_rect, palette.screen_dim)?;
    let drawn = crate::pokemon_data::sprite_relpath(mon.dex)
        .and_then(|rel| textures.load(creator, gfx::asset_path(&rel)).ok())
        .map(|tex| {
            gfx::draw_texture_top_square(canvas, tex, menu_ui::inset(sprite_rect, metrics.border))
        })
        .is_some();
    if !drawn {
        menu_ui::draw_fit(
            canvas,
            &palette,
            sprite_rect.x() + side / 2 - metrics.text_scale * 3,
            sprite_rect.y() + side / 2 - metrics.text_scale * 4,
            metrics.text_scale,
            "?",
            side,
            palette.screen_dim,
        )?;
    }

    let x = area.x();
    let w = area.width() as i32;
    let mut y = sprite_rect.y() + sprite_rect.height() as i32 + metrics.gap;
    let s = metrics.small_scale;

    menu_ui::draw_fit(
        canvas,
        &palette,
        x,
        y,
        metrics.text_scale,
        mon.species_label(),
        w,
        palette.light_yellow,
    )?;
    y += metrics.row_h;

    let lv = mon
        .level
        .map(|l| format!("LV {}", l))
        .unwrap_or_else(|| "LV --".into());
    let st = mon.status.unwrap_or("OK");
    menu_ui::draw_fit(
        canvas,
        &palette,
        x,
        y,
        s,
        &format!("{}  {}", lv, st),
        w,
        palette.screen_fg,
    )?;
    y += metrics.row_h;

    // HP digits + bar.
    if let (Some(cur), Some(max)) = (mon.cur_hp, mon.max_hp) {
        menu_ui::draw_fit(
            canvas,
            &palette,
            x,
            y,
            s,
            &format!("HP {}/{}", cur, max),
            w,
            palette.screen_fg,
        )?;
        y += metrics.row_h;
        let bar = Rect::new(x, y, w.max(1) as u32, (s * 4).max(4) as u32);
        gfx::outline_rect(canvas, bar, palette.screen_dim)?;
        if max > 0 {
            let ratio = (cur as f32 / max as f32).clamp(0.0, 1.0);
            let fill_w = ((w - 2) as f32 * ratio) as i32;
            let color = if ratio > 0.5 {
                palette.light_green
            } else if ratio > 0.2 {
                palette.light_yellow
            } else {
                palette.light_red
            };
            if fill_w > 0 {
                gfx::fill_rect(
                    canvas,
                    Rect::new(x + 1, y + 1, fill_w as u32, (s * 4).max(4) as u32 - 2),
                    color,
                )?;
            }
        }
        y += (s * 4).max(4) + metrics.gap;
    }

    if let Some(item) = mon.held_item {
        menu_ui::draw_fit(
            canvas,
            &palette,
            x,
            y,
            s,
            &format!("@ {}", crate::pokemon_data::item_name(item)),
            w,
            palette.screen_dim,
        )?;
        y += metrics.row_h;
    }

    for id in mon.moves.iter().take(4) {
        menu_ui::draw_fit(
            canvas,
            &palette,
            x,
            y,
            s,
            crate::pokemon_data::move_name(*id),
            w,
            palette.screen_fg,
        )?;
        y += metrics.row_h;
    }
    Ok(())
}

fn render_placeholder_view(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    title: &str,
    line1: &str,
    line2: &str,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, title)?;
    let body = menu_ui::draw_footer(canvas, &palette, metrics, content, "B BACK")?;
    menu_ui::draw_fit(
        canvas,
        &palette,
        body.x(),
        body.y(),
        metrics.text_scale,
        line1,
        body.width() as i32,
        palette.screen_fg,
    )?;
    menu_ui::draw_fit(
        canvas,
        &palette,
        body.x(),
        body.y() + metrics.row_h,
        metrics.small_scale,
        line2,
        body.width() as i32,
        palette.screen_dim,
    )?;
    Ok(())
}

fn render_trainer_view(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, "TRAINER")?;
    let body = menu_ui::draw_footer(canvas, &palette, metrics, content, "B BACK")?;
    let meta = app.save_metadata();
    let player = meta
        .player_id
        .map(|id| format!("{:05}", id))
        .unwrap_or_else(|| "-----".to_string());
    let family = meta.family.as_ref().map(|f| f.label()).unwrap_or("UNKNOWN");
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        body,
        0,
        "NAME",
        meta.trainer_name.as_deref().unwrap_or("UNKNOWN"),
        true,
    )?;
    menu_ui::draw_pair(canvas, &palette, metrics, body, 1, "ID", &player, false)?;
    menu_ui::draw_pair(canvas, &palette, metrics, body, 2, "GAME", family, false)?;
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        body,
        3,
        "STATE",
        meta.status.label(),
        false,
    )?;
    menu_ui::draw_pair(
        canvas,
        &palette,
        metrics,
        body,
        4,
        "PARTY",
        &format!("{}/6", meta.party_count()),
        false,
    )?;
    Ok(())
}

fn render_options_view(canvas: &mut Canvas<Window>, frame: &PokedexFrame) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, "OPTIONS")?;
    let body = menu_ui::draw_footer(canvas, &palette, metrics, content, "A SELECT  B BACK")?;
    let rows = [ListRow {
        label: "CHANGE LINK TARGET",
        right: Some("A"),
        dim: false,
    }];
    menu_ui::draw_list(canvas, &palette, metrics, body, &rows, 0)?;
    Ok(())
}

fn render_exit_confirm(canvas: &mut Canvas<Window>, frame: &PokedexFrame) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let w = (screen.width() as i32 * 70 / 100).max(frame.unit * 8);
    let h = (metrics.header_h + metrics.row_h * 2 + metrics.footer_h).max(frame.unit * 5);
    let area = Rect::new(
        screen.x() + (screen.width() as i32 - w) / 2,
        screen.y() + (screen.height() as i32 - h) / 2,
        w as u32,
        h as u32,
    );
    let content = menu_ui::draw_window(canvas, &palette, metrics, area, "EXIT")?;
    menu_ui::draw_footer(canvas, &palette, metrics, content, "A QUIT   B CANCEL")?;
    menu_ui::draw_fit(
        canvas,
        &palette,
        content.x(),
        content.y(),
        metrics.text_scale,
        "QUIT POKEDEX?",
        content.width() as i32,
        palette.screen_fg,
    )?;
    Ok(())
}

fn render_action_menu(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    app: &App,
) -> Result<(), String> {
    let palette = theme::sdl::PALETTE;
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let menu_w = (screen.width() as i32 * 56 / 100).max(frame.unit * 7);
    let menu_h = (metrics.header_h
        + metrics.row_h * ACTION_MENU_LABELS.len() as i32
        + metrics.footer_h
        + metrics.gap)
        .min(screen.height() as i32 - metrics.gap * 2)
        .max(metrics.header_h + metrics.row_h * 2);
    let area = Rect::new(
        screen.x() + screen.width() as i32 - menu_w - metrics.gap,
        screen.y() + metrics.gap,
        menu_w as u32,
        menu_h as u32,
    );
    let content = menu_ui::draw_window(canvas, &palette, metrics, area, "MENU")?;
    let list_area = menu_ui::draw_footer(canvas, &palette, metrics, content, "A OK  B/SEL BACK")?;
    let rows: Vec<ListRow<'_>> = ACTION_MENU_LABELS
        .iter()
        .map(|label| ListRow {
            label,
            right: None,
            dim: false,
        })
        .collect();
    menu_ui::draw_list(
        canvas,
        &palette,
        metrics,
        list_area,
        &rows,
        app.action_menu_sel.min(rows.len().saturating_sub(1)),
    )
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
    let metrics = menu_ui::Metrics::from_frame(frame);
    let screen = metrics.screen_area(frame);
    let title = match app.browser.as_ref().map(|b| b.kind) {
        Some(BrowseKind::Rom) => "ROM INDEX",
        Some(BrowseKind::Save) => "SAVE INDEX",
        None => "DATA INDEX",
    };
    let content = menu_ui::draw_window(canvas, &palette, metrics, screen, title)?;
    if let Some(browser) = app.browser.as_ref() {
        let footer = format!(
            "{}/{}  {}",
            (browser.sel + 1).min(browser.entries.len()),
            browser.entries.len(),
            browser.cwd.display()
        );
        let list_area = menu_ui::draw_footer(canvas, &palette, metrics, content, &footer)?;
        let labels: Vec<String> = browser
            .entries
            .iter()
            .map(|entry| menu_ui::clean(&entry.name))
            .collect();
        let kinds: Vec<&'static str> = browser
            .entries
            .iter()
            .map(|entry| if entry.is_dir { "BOX" } else { "PK" })
            .collect();
        let rows: Vec<ListRow<'_>> = labels
            .iter()
            .zip(kinds.iter())
            .map(|(label, kind)| ListRow {
                label,
                right: Some(*kind),
                dim: false,
            })
            .collect();
        menu_ui::draw_list(
            canvas,
            &palette,
            metrics,
            list_area,
            &rows,
            browser.sel.min(rows.len().saturating_sub(1)),
        )?;
        if browser.entries.is_empty() {
            menu_ui::draw_fit(
                canvas,
                &palette,
                list_area.x(),
                list_area.y() + metrics.row_h,
                metrics.text_scale,
                "B UP  SELECT PLAY",
                list_area.width() as i32,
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

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii() { c } else { ' ' })
        .collect()
}
