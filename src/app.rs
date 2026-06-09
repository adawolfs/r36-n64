//! Application state machine: address entry → connect → play ↔ file browser.
//!
//! Input is edge-driven for navigation (`edges[i]` = pressed this frame) and
//! level-driven for gameplay (the `InputMapper` diffs the full joystick state).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::config;
use crate::input_map::{InputEvent, InputMapper, BTN_SELECT, BTN_START, BTN_X, BTN_Y};
use crate::input_state::JoystickState;
use crate::net::{self, Connection};
use crate::save_metadata::{parse_save_metadata, SaveMetadata};

pub const PORT: u16 = 80;
/// Canonical directory on the R36S for Transfer-Pak Game Boy games and their saves.
pub const GAMES_DIR: &str = "/roms/gb/n64";
/// Timestamped backup copies live here so the games dir stays clean.
const BACKUPS_SUBDIR: &str = "backups";
/// Expected Game Boy battery-save size (raw SRAM == standard `.srm`).
const SAVE_SIZE: usize = 32 * 1024;
/// Ask the device for a fresh state frame at least this often (detect saves while idle).
const STATE_REQUEST_MS: u64 = 1000;
/// Treat an in-game save as complete once the write sequence has been stable this long.
const SAVE_SETTLE_MS: u64 = 1500;
/// Address-entry key-repeat: wait this long after the first press before repeating.
const REPEAT_DELAY_MS: u64 = 350;
/// Then fire a repeat this often while the button stays held.
const REPEAT_RATE_MS: u64 = 60;
const BTN_B: usize = 0;
const BTN_A: usize = 1;
const BTN_UP: usize = 8;
const BTN_DOWN: usize = 9;

pub const ACTION_MENU_LABELS: [&str; 8] = [
    "POKEMON",
    "BOXES",
    "ITEM",
    "TRAINER",
    "LOAD ROM",
    "LOAD SAVE",
    "OPTIONS",
    "EXIT",
];

#[derive(Clone, Copy)]
enum ActionMenuItem {
    Party,
    Boxes,
    Item,
    Trainer,
    Rom,
    Save,
    Options,
    Exit,
}

const ACTION_MENU_ITEMS: [ActionMenuItem; 8] = [
    ActionMenuItem::Party,
    ActionMenuItem::Boxes,
    ActionMenuItem::Item,
    ActionMenuItem::Trainer,
    ActionMenuItem::Rom,
    ActionMenuItem::Save,
    ActionMenuItem::Options,
    ActionMenuItem::Exit,
];

/// A full-screen Pokemon submenu opened from the main menu.
#[derive(Clone, Copy, PartialEq)]
pub enum MenuView {
    None,
    Party,
    Boxes,
    Item,
    Trainer,
    Options,
    ExitConfirm,
}

#[derive(PartialEq)]
pub enum Screen {
    AddressEntry,
    Playing,
    Browser,
}

#[derive(Clone, Copy, PartialEq)]
pub enum BrowseKind {
    Rom,
    Save,
}

/// Returned to the main loop to request termination.
pub enum Signal {
    None,
    Quit,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub struct Browser {
    pub kind: BrowseKind,
    pub cwd: PathBuf,
    pub entries: Vec<Entry>,
    pub sel: usize,
}

pub struct App {
    pub screen: Screen,
    pub octets: [u8; 4],
    pub port: u16,
    /// Selected Address-Entry field: 0..=3 = octets, 4 = port.
    pub octet_sel: usize,
    pub status: String,
    pub menu_mode: bool,
    pub action_menu_open: bool,
    pub action_menu_sel: usize,
    /// Active full-screen Pokemon submenu (None = main play screen / overlay menu).
    pub menu_view: MenuView,
    pub party_sel: usize,
    pub browser: Option<Browser>,
    conn: Option<Connection>,
    mapper: InputMapper,
    address: String,
    /// Basename of the active ROM, used to name synced saves so the handheld's emulator
    /// finds them. Set on ROM upload (persisted), else falls back to the cartridge title.
    game_name: Option<String>,
    /// In-game-save detection: last observed `saveWriteSeq`, whether a baseline exists,
    /// whether a sync is pending, and when the write sequence last changed.
    last_write_seq: Option<u64>,
    write_baseline: bool,
    sync_pending: bool,
    last_write_change: Instant,
    last_state_request: Instant,
    /// Address-entry auto-repeat: the button currently held for repeat, and when it
    /// next fires.
    repeat_key: Option<usize>,
    repeat_at: Instant,
    /// A file picked in the browser, queued to upload on the next frame so the
    /// "Uploading…" status renders before the (blocking) transfer begins.
    pending_upload: Option<(PathBuf, String)>,
    save_metadata: SaveMetadata,
    /// Last button index that went down this frame (debug HUD in the browser).
    pub last_btn: i32,
}

impl App {
    pub fn new() -> Self {
        let saved = config::load_address();
        let octets = saved
            .as_deref()
            .and_then(parse_octets)
            .unwrap_or([192, 168, 5, 171]);
        let port = saved.as_deref().and_then(parse_port).unwrap_or(PORT);
        Self {
            screen: Screen::AddressEntry,
            octets,
            port,
            octet_sel: 0,
            status: "Enter the espN64 address, then press A".to_string(),
            menu_mode: false,
            action_menu_open: false,
            action_menu_sel: 0,
            menu_view: MenuView::None,
            party_sel: 0,
            browser: None,
            conn: None,
            mapper: InputMapper::new(),
            address: String::new(),
            game_name: config::load_game(),
            last_write_seq: None,
            write_baseline: false,
            sync_pending: false,
            last_write_change: Instant::now(),
            last_state_request: Instant::now(),
            repeat_key: None,
            repeat_at: Instant::now(),
            pending_upload: None,
            save_metadata: SaveMetadata::missing(),
            last_btn: -1,
        }
    }

    pub fn save_metadata(&self) -> &SaveMetadata {
        &self.save_metadata
    }

    /// Title of the cartridge currently running on the N64, if connected.
    pub fn cartridge_title(&self) -> Option<&str> {
        self.conn.as_ref().and_then(|c| c.title())
    }

    /// Drives one frame. `edges[i]` is true when button `i` went down this frame.
    pub fn update(&mut self, state: &JoystickState, edges: &[bool; 32]) -> Signal {
        // Global quit combo (SELECT + START), available on every screen.
        if state.buttons[BTN_SELECT] && state.buttons[BTN_START] {
            return Signal::Quit;
        }

        // Record the last pressed button index for the browser debug HUD.
        if let Some(i) = edges.iter().position(|&e| e) {
            self.last_btn = i as i32;
        }

        match self.screen {
            Screen::AddressEntry => self.update_address_entry(state, edges),
            Screen::Playing => self.update_playing(state, edges),
            Screen::Browser => self.update_browser(edges),
        }
    }

    fn update_address_entry(&mut self, state: &JoystickState, edges: &[bool; 32]) -> Signal {
        // 8/9/10/11 = D-pad U/D/L/R; 4/5 = L1/R1 (±10); 1 = A (connect).
        // Fields 0..=3 are octets, field 4 is the port.
        let now = Instant::now();
        if edges[10] && self.octet_sel > 0 {
            self.octet_sel -= 1;
        }
        if edges[11] && self.octet_sel < 4 {
            self.octet_sel += 1;
        }

        // Value edits auto-repeat while held so big jumps don't need many taps.
        let up = self.repeat(8, state.buttons[8], edges[8], now);
        let down = self.repeat(9, state.buttons[9], edges[9], now);
        let plus = self.repeat(5, state.buttons[5], edges[5], now);
        let minus = self.repeat(4, state.buttons[4], edges[4], now);

        if self.octet_sel < 4 {
            let o = &mut self.octets[self.octet_sel];
            if up {
                *o = o.wrapping_add(1);
            }
            if down {
                *o = o.wrapping_sub(1);
            }
            if plus {
                *o = o.saturating_add(10);
            }
            if minus {
                *o = o.saturating_sub(10);
            }
        } else {
            let p = &mut self.port;
            if up {
                *p = p.wrapping_add(1);
            }
            if down {
                *p = p.wrapping_sub(1);
            }
            if plus {
                *p = p.saturating_add(10);
            }
            if minus {
                *p = p.saturating_sub(10);
            }
        }
        if edges[1] {
            self.connect();
        }
        Signal::None
    }

    /// Edge + auto-repeat for a held button. Returns true on the initial press, then
    /// again every `REPEAT_RATE_MS` once the button has been held for `REPEAT_DELAY_MS`.
    /// Only one button repeats at a time (the most recently pressed).
    fn repeat(&mut self, btn: usize, held: bool, edge: bool, now: Instant) -> bool {
        if edge {
            self.repeat_key = Some(btn);
            self.repeat_at = now + Duration::from_millis(REPEAT_DELAY_MS);
            return true;
        }
        if self.repeat_key == Some(btn) {
            if !held {
                self.repeat_key = None;
            } else if now >= self.repeat_at {
                self.repeat_at = now + Duration::from_millis(REPEAT_RATE_MS);
                return true;
            }
        }
        false
    }

    fn connect(&mut self) {
        let addr = format!(
            "{}.{}.{}.{}:{}",
            self.octets[0], self.octets[1], self.octets[2], self.octets[3], self.port
        );
        self.status = format!("Connecting to {} ...", addr);
        match Connection::connect(&addr) {
            Ok(conn) => {
                self.conn = Some(conn);
                self.address = addr.clone();
                config::save_address(&addr);
                self.mapper = InputMapper::new();
                // Re-baseline save detection for this connection.
                self.last_write_seq = None;
                self.write_baseline = false;
                self.sync_pending = false;
                self.screen = Screen::Playing;
                self.status = format!("Connected to {}", addr);
            }
            Err(e) => {
                self.status = format!("Connect failed: {}", e);
            }
        }
    }

    fn update_playing(&mut self, state: &JoystickState, edges: &[bool; 32]) -> Signal {
        let select_held = state.buttons[BTN_SELECT];
        let chord_held = state.buttons[BTN_X] || state.buttons[BTN_Y] || state.buttons[BTN_START];

        if self.menu_view != MenuView::None {
            self.enter_menu_mode();
            if let Signal::Quit = self.update_menu_view(edges) {
                return Signal::Quit;
            }
        } else if select_held && edges[BTN_X] {
            self.enter_menu_mode();
            self.action_menu_open = false;
            self.open_browser(BrowseKind::Rom);
        } else if select_held && edges[BTN_Y] {
            self.enter_menu_mode();
            self.action_menu_open = false;
            self.open_browser(BrowseKind::Save);
        } else if self.action_menu_open {
            self.enter_menu_mode();
            self.update_action_menu(edges);
        } else if select_held {
            self.enter_menu_mode();
            if edges[BTN_SELECT] && !chord_held {
                self.action_menu_open = true;
                self.action_menu_sel = self.action_menu_sel.min(ACTION_MENU_LABELS.len() - 1);
                self.status = "Menu open".to_string();
            }
        } else {
            if self.menu_mode {
                self.menu_mode = false;
            }
            let events = self.mapper.diff(state);
            self.send_events(events);
        }

        // Maintain the link; drop back to address entry if it died.
        let now = Instant::now();
        let do_request =
            now.duration_since(self.last_state_request) >= Duration::from_millis(STATE_REQUEST_MS);
        let mut write_seq = None;
        let mut title = None;
        if let Some(conn) = self.conn.as_mut() {
            conn.pump();
            if !conn.is_alive() {
                self.conn = None;
                self.screen = Screen::AddressEntry;
                self.status = "Disconnected — reconnect".to_string();
                return Signal::None;
            }
            // Periodically poke the device for state so an in-game save is observed
            // even when the player isn't sending input.
            if do_request {
                conn.request_state();
            }
            write_seq = conn.save_write_seq();
            title = conn.title().map(|s| s.to_string());
        }
        if do_request {
            self.last_state_request = now;
        }

        // Detect an in-game save: the console's save-write sequence advances during the
        // save, then goes quiet. The first observed value is the baseline (no sync).
        if let Some(seq) = write_seq {
            if self.last_write_seq != Some(seq) {
                self.last_write_seq = Some(seq);
                if self.write_baseline {
                    self.sync_pending = true;
                    self.last_write_change = now;
                } else {
                    self.write_baseline = true;
                }
            }
        }
        if self.sync_pending
            && now.duration_since(self.last_write_change) >= Duration::from_millis(SAVE_SETTLE_MS)
        {
            self.sync_pending = false;
            self.sync_save(title);
        }
        Signal::None
    }

    fn enter_menu_mode(&mut self) {
        if !self.menu_mode {
            self.menu_mode = true;
            let releases = self.mapper.release_all();
            self.send_events(releases);
        }
    }

    fn update_action_menu(&mut self, edges: &[bool; 32]) {
        if edges[BTN_SELECT] || edges[BTN_B] {
            self.close_action_menu("Back to play");
            return;
        }
        if edges[BTN_UP] {
            self.action_menu_sel = if self.action_menu_sel == 0 {
                ACTION_MENU_LABELS.len() - 1
            } else {
                self.action_menu_sel - 1
            };
        }
        if edges[BTN_DOWN] {
            self.action_menu_sel = (self.action_menu_sel + 1) % ACTION_MENU_LABELS.len();
        }
        if edges[BTN_A] {
            self.activate_action_menu();
        }
    }

    /// Handles input for the active full-screen submenu. Returns `Signal::Quit` only
    /// when EXIT is confirmed.
    fn update_menu_view(&mut self, edges: &[bool; 32]) -> Signal {
        // EXIT confirmation: A quits, B cancels back to the menu.
        if self.menu_view == MenuView::ExitConfirm {
            if edges[BTN_A] {
                return Signal::Quit;
            }
            if edges[BTN_B] || edges[BTN_SELECT] {
                self.return_to_menu();
            }
            return Signal::None;
        }

        // All other views: B/SELECT returns to the main menu.
        if edges[BTN_B] || edges[BTN_SELECT] {
            self.return_to_menu();
            return Signal::None;
        }

        // Party view scrolls the selected member.
        if self.menu_view == MenuView::Party {
            let n = self.save_metadata.party.len();
            if n > 0 {
                if edges[BTN_UP] {
                    self.party_sel = if self.party_sel == 0 {
                        n - 1
                    } else {
                        self.party_sel - 1
                    };
                }
                if edges[BTN_DOWN] {
                    self.party_sel = (self.party_sel + 1) % n;
                }
            }
        }

        // Options: A re-opens the link-target screen.
        if self.menu_view == MenuView::Options && edges[BTN_A] {
            self.menu_view = MenuView::None;
            self.browser = None;
            if let Some(conn) = self.conn.as_mut() {
                conn.close();
            }
            self.conn = None;
            self.mapper = InputMapper::new();
            self.screen = Screen::AddressEntry;
            self.status = "Edit link target, then press A".to_string();
        }
        Signal::None
    }

    /// Closes any submenu and reopens the main menu overlay.
    fn return_to_menu(&mut self) {
        self.menu_view = MenuView::None;
        self.action_menu_open = true;
        self.status = "Menu open".to_string();
    }

    fn activate_action_menu(&mut self) {
        self.action_menu_open = false;
        match ACTION_MENU_ITEMS[self.action_menu_sel] {
            ActionMenuItem::Party => {
                self.party_sel = 0;
                self.menu_view = MenuView::Party;
                self.status = "Party".to_string();
            }
            ActionMenuItem::Boxes => {
                self.menu_view = MenuView::Boxes;
                self.status = "Boxes".to_string();
            }
            ActionMenuItem::Item => {
                self.menu_view = MenuView::Item;
                self.status = "Items".to_string();
            }
            ActionMenuItem::Trainer => {
                self.menu_view = MenuView::Trainer;
                self.status = "Trainer".to_string();
            }
            ActionMenuItem::Rom => self.open_browser(BrowseKind::Rom),
            ActionMenuItem::Save => self.open_browser(BrowseKind::Save),
            ActionMenuItem::Options => {
                self.menu_view = MenuView::Options;
                self.status = "Options".to_string();
            }
            ActionMenuItem::Exit => {
                self.menu_view = MenuView::ExitConfirm;
                self.status = "Exit?".to_string();
            }
        }
    }

    fn close_action_menu(&mut self, status: &str) {
        self.action_menu_open = false;
        self.status = status.to_string();
    }

    /// Downloads the current save and writes two copies under `/roms/gb/n64`:
    /// the live `<game>.srm` (matches the ROM name so the emulator loads it) and a
    /// timestamped backup in `backups/` so any previous save can be restored later.
    fn sync_save(&mut self, title: Option<String>) {
        let base = self.resolve_game_basename(title.as_deref());

        let bytes = match net::http_get(&self.address, "/api/save") {
            Ok(b) if b.len() == SAVE_SIZE => b,
            Ok(b) => {
                self.status = format!("Save sync: unexpected size {} bytes", b.len());
                return;
            }
            Err(e) => {
                self.status = format!("Save sync failed: {}", e);
                return;
            }
        };

        let dir = PathBuf::from(GAMES_DIR);
        let backups = dir.join(BACKUPS_SUBDIR);
        if let Err(e) = fs::create_dir_all(&backups) {
            self.status = format!("Save sync: mkdir failed: {}", e);
            return;
        }

        // Live copy (overwritten each save) — the one the emulator loads.
        let live = dir.join(format!("{}.srm", base));
        if let Err(e) = fs::write(&live, &bytes) {
            self.status = format!("Save sync write failed: {}", e);
            return;
        }
        self.refresh_save_metadata(&bytes, title.as_deref().or(Some(&base)));
        // Timestamped backup — keep history so the player can roll back.
        let backup = backups.join(format!("{}-{}.srm", base, timestamp_string()));
        match fs::write(&backup, &bytes) {
            Ok(()) => {
                self.status = format!("Saved → {}  (+backup)", live.display());
            }
            Err(e) => {
                self.status = format!("Saved {} (backup failed: {})", live.display(), e);
            }
        }
    }

    /// Picks the filename stem for the synced save. Prefers the **actual ROM file** in
    /// the games directory whose header title matches the running cartridge (so the
    /// save matches whatever ROM is really there, however it was loaded); then the ROM
    /// uploaded from this app; then a sanitized cartridge title.
    fn resolve_game_basename(&self, title: Option<&str>) -> String {
        if let Some(t) = title {
            if let Some(stem) = find_rom_by_title(t) {
                return stem;
            }
        }
        if let Some(g) = &self.game_name {
            return g.clone();
        }
        title
            .map(sanitize_title)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "save".to_string())
    }

    fn send_events(&mut self, events: Vec<InputEvent>) {
        if let Some(conn) = self.conn.as_mut() {
            for ev in events {
                match ev {
                    InputEvent::Button(c, p) => conn.send_button(c, p),
                    InputEvent::Stick(x, y) => conn.send_stick(x, y),
                }
            }
        }
    }

    fn open_browser(&mut self, kind: BrowseKind) {
        let cwd = default_browse_dir(kind);
        let mut browser = Browser {
            kind,
            cwd,
            entries: Vec::new(),
            sel: 0,
        };
        browser.refresh();
        self.browser = Some(browser);
        self.menu_mode = false;
        self.action_menu_open = false;
        self.screen = Screen::Browser;
        self.status = match kind {
            BrowseKind::Rom => "Pick a ROM (.gb/.gbc) — A select, B up, SELECT back",
            BrowseKind::Save => "Pick a save (.srm) — A select, B up, SELECT back",
        }
        .to_string();
    }

    fn update_browser(&mut self, edges: &[bool; 32]) -> Signal {
        // An upload queued last frame: the "Uploading…" status has now rendered, so run
        // the (blocking) transfer. Inputs this frame are ignored while it happens.
        if let Some((path, name)) = self.pending_upload.take() {
            self.upload(&Entry {
                name,
                path,
                is_dir: false,
            });
            return Signal::None;
        }

        // SELECT returns to play without uploading.
        if edges[BTN_SELECT] {
            self.browser = None;
            self.screen = Screen::Playing;
            self.status = "Back to play".to_string();
            return Signal::None;
        }

        let mut action: Option<Entry> = None;
        if let Some(b) = self.browser.as_mut() {
            if edges[8] && b.sel > 0 {
                b.sel -= 1;
            }
            if edges[9] && b.sel + 1 < b.entries.len() {
                b.sel += 1;
            }
            if edges[0] {
                // B → parent directory.
                if let Some(parent) = b.cwd.parent() {
                    b.cwd = parent.to_path_buf();
                    b.sel = 0;
                    b.refresh();
                }
            }
            if edges[1] {
                // A → enter dir or take the selected file.
                if let Some(entry) = b.entries.get(b.sel) {
                    if entry.is_dir {
                        b.cwd = entry.path.clone();
                        b.sel = 0;
                        b.refresh();
                    } else {
                        action = Some(Entry {
                            name: entry.name.clone(),
                            path: entry.path.clone(),
                            is_dir: false,
                        });
                    }
                }
            }
        }

        // Queue the upload for next frame and show feedback now (the transfer blocks).
        if let Some(entry) = action {
            self.status = format!("Uploading {} ...", entry.name);
            self.pending_upload = Some((entry.path, entry.name));
        }
        Signal::None
    }

    fn upload(&mut self, entry: &Entry) {
        let kind = self
            .browser
            .as_ref()
            .map(|b| b.kind)
            .unwrap_or(BrowseKind::Rom);
        let path = match kind {
            BrowseKind::Rom => "/api/rom",
            BrowseKind::Save => "/api/save",
        };
        let body = match fs::read(&entry.path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("Read failed: {}", e);
                return;
            }
        };
        self.status = format!("Uploading {} ...", entry.name);
        match net::http_post(&self.address, path, &body) {
            Ok(code) if (200..300).contains(&code) => {
                self.status = format!("Uploaded {} ({})", entry.name, code);
                // Remember the ROM basename so synced saves match the game's filename
                // (persisted so it survives an app restart / reconnect).
                if kind == BrowseKind::Rom {
                    self.save_metadata = SaveMetadata::missing();
                    if let Some(stem) = entry
                        .path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                    {
                        config::save_game(&stem);
                        self.game_name = Some(stem);
                    }
                    // Also load the ROM's matching battery save so the game resumes.
                    self.status = match find_save_for_rom(&entry.path) {
                        Some(save) => match self.upload_save_file(&save) {
                            Ok(c) if (200..300).contains(&c) => {
                                format!("Loaded {} + save", entry.name)
                            }
                            Ok(c) => format!("Loaded {}; save rejected ({})", entry.name, c),
                            Err(e) => format!("Loaded {}; save failed: {}", entry.name, e),
                        },
                        None => format!("Loaded {} (no save found)", entry.name),
                    };
                } else {
                    self.refresh_save_metadata(&body, Some(&entry.name));
                }
                self.browser = None;
                self.screen = Screen::Playing;
            }
            Ok(code) => self.status = format!("Upload rejected ({}) {}", code, entry.name),
            Err(e) => self.status = format!("Upload failed: {}", e),
        }
    }

    /// Reads a `.srm` and POSTs it to `/api/save`. Returns the HTTP status code.
    fn upload_save_file(&mut self, path: &Path) -> Result<u16, String> {
        let body = fs::read(path).map_err(|e| e.to_string())?;
        let code = net::http_post(&self.address, "/api/save", &body)?;
        if (200..300).contains(&code) {
            let hint = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "save".to_string());
            self.refresh_save_metadata(&body, Some(&hint));
        } else {
            self.save_metadata = SaveMetadata::missing();
        }
        Ok(code)
    }

    fn refresh_save_metadata(&mut self, bytes: &[u8], hint: Option<&str>) {
        let title = self.cartridge_title().map(|s| s.to_string());
        let game = self.game_name.clone();
        let resolved_hint = title
            .as_deref()
            .or(game.as_deref())
            .or(hint)
            .unwrap_or("save");
        self.save_metadata = parse_save_metadata(bytes, Some(resolved_hint));
    }

    pub fn shutdown(&mut self) {
        if let Some(conn) = self.conn.as_mut() {
            conn.close();
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl Browser {
    fn refresh(&mut self) {
        let mut entries = Vec::new();
        if let Ok(read) = fs::read_dir(&self.cwd) {
            for e in read.flatten() {
                let path = e.path();
                let is_dir = path.is_dir();
                let name = e.file_name().to_string_lossy().to_string();
                if is_dir {
                    entries.push(Entry { name, path, is_dir });
                } else if matches_kind(&name, self.kind) {
                    entries.push(Entry { name, path, is_dir });
                }
            }
        }
        // Directories first, then files; each alphabetical.
        entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        self.entries = entries;
        if self.sel >= self.entries.len() {
            self.sel = 0;
        }
    }
}

fn matches_kind(name: &str, kind: BrowseKind) -> bool {
    let lower = name.to_lowercase();
    match kind {
        BrowseKind::Rom => lower.ends_with(".gb") || lower.ends_with(".gbc"),
        BrowseKind::Save => lower.ends_with(".srm"),
    }
}

/// Chooses where the file browser should open. ROMs live in the standard Game Boy
/// folders while saves are synced to `GAMES_DIR`, so prefer the first candidate that
/// actually contains a matching file; otherwise the first that exists; else root.
fn default_browse_dir(kind: BrowseKind) -> PathBuf {
    let candidates = [GAMES_DIR, "/roms/gb", "/roms/gbc", "/roms"];
    if let Some(dir) = candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| dir_has_file_match(p, kind))
    {
        return dir;
    }
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// True if `dir` directly contains at least one file matching `kind`.
fn dir_has_file_match(dir: &Path, kind: BrowseKind) -> bool {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .any(|e| !e.path().is_dir() && matches_kind(&e.file_name().to_string_lossy(), kind))
        })
        .unwrap_or(false)
}

/// Local timestamp `YYYYMMDD-HHMMSS` for backup filenames. Uses libc (already a
/// dependency); falls back to epoch seconds if formatting fails.
#[allow(deprecated)] // libc::time_t alias; resolves to the correct width per target
fn timestamp_string() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return secs.to_string();
        }
        let mut buf = [0u8; 32];
        let n = libc::strftime(
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
            b"%Y%m%d-%H%M%S\0".as_ptr() as *const libc::c_char,
            &tm,
        );
        if n == 0 {
            return secs.to_string();
        }
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// Finds a battery save (`.srm`) to load alongside a ROM. Prefers a save sitting next
/// to the ROM with the same stem, then the synced live save under `GAMES_DIR`.
fn find_save_for_rom(rom_path: &Path) -> Option<PathBuf> {
    let sibling = rom_path.with_extension("srm");
    if sibling.is_file() {
        return Some(sibling);
    }
    let stem = rom_path.file_stem()?.to_string_lossy().to_string();
    let synced = PathBuf::from(GAMES_DIR).join(format!("{}.srm", stem));
    synced.is_file().then_some(synced)
}

/// Searches the games directory for a `.gb`/`.gbc` whose header title matches the
/// running cartridge title, returning its filename stem (the "actual ROM name").
fn find_rom_by_title(title: &str) -> Option<String> {
    let want = normalize_title(title);
    if want.is_empty() {
        return None;
    }
    for entry in fs::read_dir(GAMES_DIR).ok()?.flatten() {
        let path = entry.path();
        let is_rom = path
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| {
                let x = x.to_ascii_lowercase();
                x == "gb" || x == "gbc"
            })
            .unwrap_or(false);
        if !is_rom {
            continue;
        }
        if read_rom_title(&path).map(|t| normalize_title(&t)) == Some(want.clone()) {
            return path.file_stem().map(|s| s.to_string_lossy().to_string());
        }
    }
    None
}

/// Reads the 16-byte Game Boy header title at offset 0x134 from a ROM file. Reads the
/// same bytes (and applies the same printable filter) the device uses, so the two
/// titles compare equal.
fn read_rom_title(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = [0u8; 0x144];
    f.read_exact(&mut buf).ok()?;
    let mut title = String::new();
    for &b in &buf[0x134..0x144] {
        if b == 0 {
            break;
        }
        if (0x20..0x7f).contains(&b) {
            title.push(b as char);
        }
    }
    Some(title)
}

/// Trailing-space/null trim + uppercase for title comparison.
fn normalize_title(t: &str) -> String {
    t.trim_end_matches([' ', '\0']).trim().to_ascii_uppercase()
}

/// Turns a cartridge title into a safe filename stem (fallback when no matching ROM
/// file is found). Non-alphanumerics become `_`; trailing `_` are trimmed.
fn sanitize_title(title: &str) -> String {
    let mut out: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Parses the optional `:port` suffix from `a.b.c.d[:port]`.
fn parse_port(addr: &str) -> Option<u16> {
    addr.split_once(':')
        .and_then(|(_, p)| p.trim().parse().ok())
}

/// Parses `a.b.c.d[:port]` into octets.
fn parse_octets(addr: &str) -> Option<[u8; 4]> {
    let host = addr.split(':').next().unwrap_or(addr);
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut octets = [0u8; 4];
    for (i, p) in parts.iter().enumerate() {
        octets[i] = p.parse().ok()?;
    }
    Some(octets)
}
