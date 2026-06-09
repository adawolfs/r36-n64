//! Crystal Legacy-inspired SDL menu/window primitives.
//!
//! The implementation keeps the existing Gen 1 Pokedex palette. Crystal is used
//! as a reference for framed windows, cursor rows, wrap-like menu movement, and
//! scrolling-list affordances rather than as a runtime asset source.

use std::time::{SystemTime, UNIX_EPOCH};

use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::Canvas;
use sdl2::video::Window;

use crate::gfx::{self, PokedexFrame};
use crate::theme::sdl::Palette;

#[derive(Clone, Copy)]
pub struct Metrics {
    pub pad: i32,
    pub gap: i32,
    pub border: i32,
    pub header_h: i32,
    pub footer_h: i32,
    pub row_h: i32,
    pub text_scale: i32,
    pub small_scale: i32,
    pub cursor_w: i32,
}

impl Metrics {
    pub fn from_frame(frame: &PokedexFrame) -> Self {
        let text_scale = (frame.unit / 10).max(1).min(2);
        let small_scale = text_scale;
        let row_h = (text_scale * 10).max((frame.unit * 2) / 3).max(10);
        let pad = (frame.unit / 2).max(5);
        let header_h = (text_scale * 11).max(frame.unit);
        Self {
            pad,
            gap: (frame.unit / 3).max(4),
            border: 2,
            header_h,
            footer_h: (text_scale * 10).max(frame.unit),
            row_h,
            text_scale,
            small_scale,
            cursor_w: text_scale * 8,
        }
    }

    pub fn screen_area(self, frame: &PokedexFrame) -> Rect {
        inset(frame.screen_inner, self.pad)
    }
}

pub struct ListRow<'a> {
    pub label: &'a str,
    pub right: Option<&'a str>,
    pub dim: bool,
}

pub fn draw_window(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    title: &str,
) -> Result<Rect, String> {
    gfx::fill_rect(canvas, area, palette.screen_bg)?;

    let shadow = Rect::new(area.x() + 2, area.y() + 2, area.width(), area.height());
    gfx::outline_rect(canvas, shadow, palette.shadow)?;
    gfx::outline_rect(canvas, area, palette.screen_edge_dark)?;
    gfx::outline_rect(canvas, inset(area, metrics.border), palette.screen_edge)?;

    draw_corner_tiles(canvas, palette, metrics, area)?;

    let header = Rect::new(
        area.x() + metrics.border,
        area.y() + metrics.border,
        area.width().saturating_sub((metrics.border * 2) as u32),
        metrics.header_h as u32,
    );
    gfx::fill_rect(canvas, header, palette.screen_dim)?;
    gfx::line(
        canvas,
        header.x(),
        header.y() + header.height() as i32,
        header.x() + header.width() as i32,
        header.y() + header.height() as i32,
        palette.screen_edge_dark,
    )?;

    let title_x = header.x() + metrics.pad / 2;
    let title_w = header.width() as i32 - metrics.pad;
    let title_scale = gfx::fit_scale(title, metrics.text_scale, title_w);
    gfx::draw_text(
        canvas,
        title_x,
        header.y() + ((metrics.header_h - title_scale * 7) / 2).max(1),
        title_scale,
        &clip_text(title, chars_for_width(title_w, title_scale)),
        palette.light_yellow,
    )?;

    let content = Rect::new(
        area.x() + metrics.pad,
        header.y() + header.height() as i32 + metrics.gap / 2,
        area.width().saturating_sub((metrics.pad * 2) as u32),
        area.height().saturating_sub(
            (metrics.header_h + metrics.border * 2 + metrics.gap + metrics.pad / 2) as u32,
        ),
    );

    let grid_step = (metrics.row_h / 2).max(6);
    let mut y = content.y() + grid_step;
    let bottom = content.y() + content.height() as i32;
    while y < bottom {
        gfx::line(
            canvas,
            content.x(),
            y,
            content.x() + content.width() as i32,
            y,
            palette.screen_grid,
        )?;
        y += grid_step;
    }

    Ok(content)
}

fn draw_corner_tiles(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
) -> Result<(), String> {
    let size = (metrics.pad / 2).max(3);
    let right = area.x() + area.width() as i32 - size;
    let bottom = area.y() + area.height() as i32 - size;
    let corners = [
        Rect::new(area.x(), area.y(), size as u32, size as u32),
        Rect::new(right, area.y(), size as u32, size as u32),
        Rect::new(area.x(), bottom, size as u32, size as u32),
        Rect::new(right, bottom, size as u32, size as u32),
    ];
    for rect in corners {
        gfx::fill_rect(canvas, rect, palette.screen_edge)?;
        gfx::outline_rect(canvas, rect, palette.screen_edge_dark)?;
    }
    Ok(())
}

pub fn draw_footer(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    text: &str,
) -> Result<Rect, String> {
    let footer_h = metrics.footer_h.min(area.height() as i32).max(1);
    let footer = Rect::new(
        area.x(),
        area.y() + area.height() as i32 - footer_h,
        area.width(),
        footer_h as u32,
    );
    gfx::fill_rect(canvas, footer, palette.screen_dim)?;
    gfx::line(
        canvas,
        footer.x(),
        footer.y(),
        footer.x() + footer.width() as i32,
        footer.y(),
        palette.screen_edge_dark,
    )?;
    let y = footer.y() + ((footer_h - metrics.small_scale * 7) / 2).max(1);
    draw_fit(
        canvas,
        palette,
        footer.x() + metrics.pad / 2,
        y,
        metrics.small_scale,
        text,
        footer.width() as i32 - metrics.pad,
        palette.light_yellow,
    )?;
    Ok(Rect::new(
        area.x(),
        area.y(),
        area.width(),
        area.height().saturating_sub(footer_h as u32),
    ))
}

pub fn draw_pair(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    row: i32,
    label: &str,
    value: &str,
    marquee: bool,
) -> Result<(), String> {
    let y = area.y() + row * metrics.row_h;
    if y + metrics.text_scale * 7 > area.y() + area.height() as i32 {
        return Ok(());
    }
    let label_w = (metrics.text_scale * 42).min(area.width() as i32 / 2);
    let value_x = area.x() + label_w + metrics.text_scale * 2;
    let value_w = area.width() as i32 - label_w - metrics.text_scale * 2;
    draw_fit(
        canvas,
        palette,
        area.x(),
        y,
        metrics.text_scale,
        label,
        label_w,
        palette.light_yellow,
    )?;
    if marquee {
        draw_marquee(
            canvas,
            palette,
            value_x,
            y,
            metrics.text_scale,
            value,
            value_w,
            palette.screen_fg,
        )
    } else {
        draw_fit(
            canvas,
            palette,
            value_x,
            y,
            metrics.text_scale,
            value,
            value_w,
            palette.screen_fg,
        )
    }
}

pub fn draw_list(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    rows: &[ListRow<'_>],
    selected: usize,
) -> Result<(), String> {
    if rows.is_empty() {
        draw_fit(
            canvas,
            palette,
            area.x(),
            area.y(),
            metrics.text_scale,
            "NO ENTRIES",
            area.width() as i32,
            palette.screen_fg,
        )?;
        return Ok(());
    }

    let visible = visible_rows(metrics, area);
    let start = list_start(selected, visible, rows.len());
    draw_scroll_arrows(
        canvas,
        palette,
        metrics,
        area,
        start > 0,
        start + visible < rows.len(),
    )?;

    for (line, idx) in (start..rows.len().min(start + visible)).enumerate() {
        let row = &rows[idx];
        let y = area.y() + line as i32 * metrics.row_h;
        let selected_row = idx == selected;
        draw_list_row(canvas, palette, metrics, area, y, row, selected_row)?;
    }
    Ok(())
}

pub fn visible_rows(metrics: Metrics, area: Rect) -> usize {
    ((area.height() as i32) / metrics.row_h).max(1) as usize
}

pub fn list_start(selected: usize, visible: usize, total: usize) -> usize {
    if total <= visible {
        return 0;
    }
    let half = visible / 2;
    let max_start = total - visible;
    selected.saturating_sub(half).min(max_start)
}

fn draw_list_row(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    y: i32,
    row: &ListRow<'_>,
    selected: bool,
) -> Result<(), String> {
    let row_rect = Rect::new(area.x(), y, area.width(), metrics.row_h as u32);
    let text_y = y + ((metrics.row_h - metrics.text_scale * 7) / 2).max(1);
    let cursor_x = area.x() + metrics.text_scale;
    let label_x = area.x() + metrics.cursor_w;
    let right_w = row
        .right
        .map(|s| gfx::text_width(s, metrics.small_scale) + metrics.text_scale * 2)
        .unwrap_or(0)
        .min((area.width() as i32 / 3).max(0));
    let label_w = area.width() as i32 - metrics.cursor_w - right_w - metrics.text_scale;

    if selected {
        gfx::fill_rect(canvas, row_rect, palette.light_yellow)?;
        gfx::draw_text(
            canvas,
            cursor_x,
            text_y,
            metrics.text_scale,
            ">",
            palette.screen_bg,
        )?;
        draw_marquee(
            canvas,
            palette,
            label_x,
            text_y,
            metrics.text_scale,
            row.label,
            label_w,
            palette.screen_bg,
        )?;
    } else {
        let color = if row.dim {
            palette.screen_dim
        } else {
            palette.screen_fg
        };
        draw_fit(
            canvas,
            palette,
            label_x,
            text_y,
            metrics.text_scale,
            row.label,
            label_w,
            color,
        )?;
    }

    if let Some(right) = row.right {
        let right_x = area.x() + area.width() as i32 - right_w;
        let color = if selected {
            palette.screen_bg
        } else {
            palette.light_yellow
        };
        draw_fit(
            canvas,
            palette,
            right_x,
            text_y,
            metrics.small_scale,
            right,
            right_w,
            color,
        )?;
    }
    Ok(())
}

fn draw_scroll_arrows(
    canvas: &mut Canvas<Window>,
    palette: &Palette,
    metrics: Metrics,
    area: Rect,
    up: bool,
    down: bool,
) -> Result<(), String> {
    let x = area.x() + area.width() as i32 - metrics.text_scale * 6;
    if up {
        gfx::draw_text(
            canvas,
            x,
            area.y(),
            metrics.text_scale,
            "^",
            palette.light_yellow,
        )?;
    }
    if down {
        let y = area.y() + area.height() as i32 - metrics.row_h;
        gfx::draw_text(canvas, x, y, metrics.text_scale, "v", palette.light_yellow)?;
    }
    Ok(())
}

pub fn draw_fit(
    canvas: &mut Canvas<Window>,
    _palette: &Palette,
    x: i32,
    y: i32,
    scale: i32,
    text: &str,
    max_w: i32,
    color: Color,
) -> Result<(), String> {
    let max_chars = chars_for_width(max_w, scale);
    gfx::draw_text(canvas, x, y, scale, &clip_text(text, max_chars), color)?;
    Ok(())
}

pub fn draw_marquee(
    canvas: &mut Canvas<Window>,
    _palette: &Palette,
    x: i32,
    y: i32,
    scale: i32,
    text: &str,
    max_w: i32,
    color: Color,
) -> Result<(), String> {
    let max_chars = chars_for_width(max_w, scale);
    gfx::draw_text(canvas, x, y, scale, &marquee_text(text, max_chars), color)?;
    Ok(())
}

pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii() { c } else { ' ' })
        .collect()
}

fn chars_for_width(max_w: i32, scale: i32) -> usize {
    (max_w / (scale.max(1) * 6)).max(1) as usize
}

fn clip_text(text: &str, max_chars: usize) -> String {
    clean(text).chars().take(max_chars).collect()
}

fn marquee_text(text: &str, max_chars: usize) -> String {
    let text = clean(text);
    let len = text.chars().count();
    if len <= max_chars {
        return text;
    }
    let gap = "   ";
    let looped = format!("{}{}{}", text, gap, text);
    let span = len + gap.chars().count();
    let hold = 6;
    let phase = marquee_phase(span + hold);
    let start = phase.saturating_sub(hold) % span;
    looped.chars().skip(start).take(max_chars).collect()
}

fn marquee_phase(span: usize) -> usize {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as usize)
        .unwrap_or(0);
    (millis / 180) % span.max(1)
}

pub fn inset(rect: Rect, by: i32) -> Rect {
    Rect::new(
        rect.x() + by,
        rect.y() + by,
        rect.width().saturating_sub((by * 2) as u32),
        rect.height().saturating_sub((by * 2) as u32),
    )
}
