//! SDL2 rendering wrapper, primitives, bitmap text, and PNG texture cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sdl2::image::{InitFlag, LoadTexture, Sdl2ImageContext};
use sdl2::pixels::Color;
use sdl2::rect::Rect;
use sdl2::render::{Canvas, Texture, TextureCreator};
use sdl2::video::{Window, WindowContext};
use sdl2::{EventPump, GameControllerSubsystem, JoystickSubsystem, Sdl, VideoSubsystem};

pub struct Gfx {
    _sdl: Sdl,
    _video: VideoSubsystem,
    _image: Sdl2ImageContext,
    canvas: Canvas<Window>,
    event_pump: EventPump,
    size: (u32, u32),
    display_size: (i32, i32),
}

impl Gfx {
    pub fn new(title: &str) -> Result<Self, String> {
        let sdl = sdl2::init()?;
        let video = sdl.video()?;
        let image = sdl2::image::init(InitFlag::PNG)?;

        let mode = video.current_display_mode(0)?;
        let fullscreen = std::env::var_os("POKEDEX_FULLSCREEN").is_some();
        let (win_w, win_h) = if fullscreen {
            (mode.w.max(1) as u32, mode.h.max(1) as u32)
        } else {
            (640, 480)
        };

        let mut builder = video.window(title, win_w, win_h);
        builder.position_centered();
        if fullscreen {
            builder.fullscreen_desktop();
        }
        let window = builder.build().map_err(|e| e.to_string())?;
        let size = window.size();
        let canvas = window
            .into_canvas()
            .accelerated()
            .present_vsync()
            .build()
            .map_err(|e| e.to_string())?;
        let event_pump = sdl.event_pump()?;

        Ok(Self {
            _sdl: sdl,
            _video: video,
            _image: image,
            canvas,
            event_pump,
            size,
            display_size: (mode.w, mode.h),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn display_size(&self) -> (i32, i32) {
        self.display_size
    }

    pub fn canvas(&mut self) -> &mut Canvas<Window> {
        &mut self.canvas
    }

    pub fn event_pump(&mut self) -> &mut EventPump {
        &mut self.event_pump
    }

    pub fn game_controller_subsystem(&self) -> Result<GameControllerSubsystem, String> {
        self._sdl.game_controller()
    }

    pub fn joystick_subsystem(&self) -> Result<JoystickSubsystem, String> {
        self._sdl.joystick()
    }

    pub fn texture_creator(&self) -> TextureCreator<WindowContext> {
        self.canvas.texture_creator()
    }

    pub fn clear(&mut self, color: Color) {
        self.canvas.set_draw_color(color);
        self.canvas.clear();
    }

    pub fn present(&mut self) {
        self.canvas.present();
    }
}

pub struct TextureCache<'tc> {
    textures: HashMap<PathBuf, Texture<'tc>>,
}

impl<'tc> TextureCache<'tc> {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    /// Loads (and caches) a PNG texture by path. Errors propagate so callers can fall
    /// back to a placeholder when a sprite file is missing.
    pub fn load(
        &mut self,
        creator: &'tc TextureCreator<WindowContext>,
        path: impl AsRef<Path>,
    ) -> Result<&Texture<'tc>, String> {
        let path = path.as_ref().to_path_buf();
        if !self.textures.contains_key(&path) {
            let tex = creator.load_texture(&path)?;
            self.textures.insert(path.clone(), tex);
        }
        self.textures
            .get(&path)
            .ok_or_else(|| "texture cache miss".to_string())
    }

    pub fn clear(&mut self) {
        self.textures.clear();
    }
}

/// Resolves a runtime asset relative path against the binary dir, the cwd, and the
/// ArkOS install dir, returning the first that exists (else the bare path).
pub fn asset_path(file: &str) -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(file));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(file));
    }
    candidates.push(PathBuf::from("/roms/ports/r36s_input_demo").join(file));
    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(file))
}

/// Draws the top square frame of a (possibly multi-frame) sprite sheet, scaled to fit
/// `area` and centered. Front sprites are `W x (W*frames)`, so the top `W x W` is the
/// base pic.
pub fn draw_texture_top_square(
    canvas: &mut Canvas<Window>,
    texture: &Texture<'_>,
    area: Rect,
) -> Result<(), String> {
    let q = texture.query();
    if q.width == 0 || area.width() == 0 || area.height() == 0 {
        return Ok(());
    }
    let side = q.width.min(q.height);
    let src = Rect::new(0, 0, side, side);
    let d = area.width().min(area.height());
    let x = area.x() + (area.width() as i32 - d as i32) / 2;
    let y = area.y() + (area.height() as i32 - d as i32) / 2;
    canvas.copy(texture, src, Rect::new(x, y, d, d))
}

pub fn fill_rect(canvas: &mut Canvas<Window>, rect: Rect, color: Color) -> Result<(), String> {
    canvas.set_draw_color(color);
    canvas.fill_rect(rect)
}

pub fn outline_rect(canvas: &mut Canvas<Window>, rect: Rect, color: Color) -> Result<(), String> {
    canvas.set_draw_color(color);
    canvas.draw_rect(rect)
}

pub fn line(
    canvas: &mut Canvas<Window>,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    color: Color,
) -> Result<(), String> {
    canvas.set_draw_color(color);
    canvas.draw_line((x1, y1), (x2, y2))
}

pub fn fill_circle(canvas: &mut Canvas<Window>, cx: i32, cy: i32, r: i32, color: Color) {
    if r <= 0 {
        return;
    }
    canvas.set_draw_color(color);
    for dy in -r..=r {
        let dx = ((r * r - dy * dy) as f64).sqrt() as i32;
        let _ = canvas.fill_rect(Rect::new(cx - dx, cy + dy, (dx * 2).max(1) as u32, 1));
    }
}

#[derive(Clone, Copy)]
pub struct PokedexFrame {
    pub shell: Rect,
    pub header: Rect,
    pub screen_outer: Rect,
    pub screen_inner: Rect,
    pub lens_center: (i32, i32),
    pub lens_radius: i32,
    pub light_radius: i32,
    pub light_centers: [(i32, i32); 3],
    pub unit: i32,
}

impl PokedexFrame {
    pub fn from_size(w: u32, h: u32) -> Self {
        let unit = ((w.min(h) as i32) / 24).max(6);
        let margin = unit;
        let shell = Rect::new(
            margin,
            margin,
            w - (margin as u32 * 2),
            h - (margin as u32 * 2),
        );
        let header_h = unit * 4;
        let header = Rect::new(shell.x(), shell.y(), shell.width(), header_h as u32);
        let lens_center = (shell.x() + unit * 3, shell.y() + unit * 2);
        let light_y = shell.y() + unit * 2;
        let light_x = lens_center.0 + unit * 3;
        let screen_outer = Rect::new(
            shell.x() + unit * 2,
            shell.y() + unit * 5,
            shell.width().saturating_sub((unit * 4) as u32),
            shell.height().saturating_sub((unit * 7) as u32),
        );
        let bezel = (unit / 3).max(2);
        let screen_inner = inset(screen_outer, bezel);

        Self {
            shell,
            header,
            screen_outer,
            screen_inner,
            lens_center,
            lens_radius: unit,
            light_radius: (unit / 3).max(2),
            light_centers: [
                (light_x, light_y),
                (light_x + unit, light_y),
                (light_x + unit * 2, light_y),
            ],
            unit,
        }
    }
}

pub fn draw_pokedex_frame(
    canvas: &mut Canvas<Window>,
    frame: &PokedexFrame,
    palette: &crate::theme::sdl::Palette,
    active: bool,
) -> Result<(), String> {
    fill_rect(canvas, frame.shell, palette.shell_red)?;
    fill_rect(
        canvas,
        Rect::new(
            frame.shell.x(),
            frame.shell.y(),
            frame.shell.width(),
            (frame.unit / 2).max(2) as u32,
        ),
        palette.shell_highlight,
    )?;
    fill_rect(canvas, frame.header, palette.deep_red)?;
    outline_rect(canvas, frame.shell, palette.shadow)?;
    outline_rect(
        canvas,
        Rect::new(
            frame.shell.x() + frame.unit / 2,
            frame.shell.y() + frame.unit / 2,
            frame.shell.width().saturating_sub(frame.unit as u32),
            frame.shell.height().saturating_sub(frame.unit as u32),
        ),
        palette.shell_mid,
    )?;

    let hinge_x = frame.shell.x() + frame.shell.width() as i32 - frame.unit * 2;
    fill_rect(
        canvas,
        Rect::new(
            hinge_x,
            frame.shell.y(),
            (frame.unit / 2).max(2) as u32,
            frame.shell.height(),
        ),
        palette.deep_red,
    )?;
    for i in 1..5 {
        let y = frame.shell.y() + i * frame.unit * 2;
        line(
            canvas,
            hinge_x,
            y,
            hinge_x + frame.unit / 2,
            y,
            palette.shadow,
        )?;
    }

    fill_circle(
        canvas,
        frame.lens_center.0,
        frame.lens_center.1,
        frame.lens_radius,
        palette.lens_blue,
    );
    fill_circle(
        canvas,
        frame.lens_center.0,
        frame.lens_center.1,
        (frame.lens_radius * 2 / 3).max(2),
        Color::RGB(0x2D, 0xB7, 0xFF),
    );
    fill_circle(
        canvas,
        frame.lens_center.0 - frame.unit / 3,
        frame.lens_center.1 - frame.unit / 3,
        frame.lens_radius / 3,
        palette.lens_highlight,
    );
    let lights = [
        if active {
            palette.light_green
        } else {
            palette.light_red
        },
        palette.light_yellow,
        palette.light_green,
    ];
    for (i, center) in frame.light_centers.iter().enumerate() {
        fill_circle(canvas, center.0, center.1, frame.light_radius, lights[i]);
    }
    fill_rect(canvas, frame.screen_outer, palette.screen_edge)?;
    outline_rect(canvas, frame.screen_outer, palette.screen_edge_dark)?;
    fill_rect(canvas, frame.screen_inner, palette.screen_bg)?;
    for y in (frame.screen_inner.y()..frame.screen_inner.y() + frame.screen_inner.height() as i32)
        .step_by((frame.unit / 2).max(4) as usize)
    {
        line(
            canvas,
            frame.screen_inner.x(),
            y,
            frame.screen_inner.x() + frame.screen_inner.width() as i32,
            y,
            palette.screen_grid,
        )?;
    }
    outline_rect(canvas, frame.screen_inner, palette.shadow)?;

    let btn_y = frame.shell.y() + frame.shell.height() as i32 - frame.unit * 3;
    fill_rect(
        canvas,
        Rect::new(
            frame.shell.x() + frame.unit * 2,
            btn_y,
            (frame.unit * 3) as u32,
            (frame.unit / 2).max(3) as u32,
        ),
        palette.deep_red,
    )?;
    fill_rect(
        canvas,
        Rect::new(
            frame.shell.x() + frame.unit * 6,
            btn_y,
            (frame.unit * 3) as u32,
            (frame.unit / 2).max(3) as u32,
        ),
        palette.screen_edge_dark,
    )?;
    for i in 0..5 {
        let x = frame.shell.x() + frame.shell.width() as i32 - frame.unit * 7 + i * frame.unit;
        line(
            canvas,
            x,
            btn_y,
            x + frame.unit / 2,
            btn_y + frame.unit,
            palette.shadow,
        )?;
    }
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

/// Pixel width of `text` rendered at `scale` (bitmap font advances 6 px/char).
pub fn text_width(text: &str, scale: i32) -> i32 {
    let chars = text.chars().filter(|&c| c != '\n').count() as i32;
    (chars * 6 * scale).max(0)
}

/// Largest scale in `1..=max_scale` whose rendered width fits within `max_width`.
pub fn fit_scale(text: &str, max_scale: i32, max_width: i32) -> i32 {
    let chars = text.chars().filter(|&c| c != '\n').count().max(1) as i32;
    let fit = (max_width / (chars * 6)).max(1);
    fit.min(max_scale.max(1))
}

pub fn draw_text(
    canvas: &mut Canvas<Window>,
    x: i32,
    y: i32,
    scale: i32,
    text: &str,
    color: Color,
) -> Result<i32, String> {
    let scale = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        if ch == '\n' {
            cx = x;
            continue;
        }
        draw_char(canvas, cx, y, scale, ch, color)?;
        cx += 6 * scale;
    }
    Ok(cx)
}

fn draw_char(
    canvas: &mut Canvas<Window>,
    x: i32,
    y: i32,
    scale: i32,
    ch: char,
    color: Color,
) -> Result<(), String> {
    let glyph = glyph(ch);
    canvas.set_draw_color(color);
    for (row, bits) in glyph.iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                canvas.fill_rect(Rect::new(
                    x + col * scale,
                    y + row as i32 * scale,
                    scale as u32,
                    scale as u32,
                ))?;
            }
        }
    }
    Ok(())
}

fn glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1F],
        'J' => [0x01, 0x01, 0x01, 0x01, 0x11, 0x11, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x10, 0x1E, 0x01, 0x01, 0x1E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        '<' => [0x01, 0x02, 0x04, 0x08, 0x04, 0x02, 0x01],
        '^' => [0x04, 0x0A, 0x11, 0, 0, 0, 0],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        _ => [0x1F, 0x01, 0x02, 0x04, 0x04, 0, 0x04],
    }
}
