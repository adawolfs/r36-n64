//! Maps the R36S joystick state to N64 controller events.
//!
//! Layout (from the input demo): btn 0=B,1=A,2=X,3=Y; 4/5/6/7=L1/R1/L2/R2;
//! 8/9/10/11=D-pad U/D/L/R; 12=SELECT,13=START,16=FN; 14/15=stick presses;
//! axes 0,1=left stick; axes 2,3=right stick.
//!
//! Mapping to N64:
//! - A→A, B→B, START→START, D-pad→D-pad, L1→L, R1→R, L2→Z
//! - left stick → N64 analog stick
//! - right stick → the four N64 C-buttons (threshold)
//! SELECT is reserved as the on-device menu modifier (handled by the app, not mapped).

use crate::input_state::JoystickState;

/// R36S button index reserved as the "menu" modifier.
pub const BTN_SELECT: usize = 12;
pub const BTN_START: usize = 13;
/// R36S face buttons used for menu actions while SELECT is held.
pub const BTN_X: usize = 2;
pub const BTN_Y: usize = 3;

/// Digital R36S button index → N64 control name accepted by the ESP32.
const BUTTON_MAP: &[(usize, &str)] = &[
    (1, "A"),
    (0, "B"),
    (13, "START"),
    (8, "UP"),
    (9, "DOWN"),
    (10, "LEFT"),
    (11, "RIGHT"),
    (4, "L"),
    (5, "R"),
    (6, "Z"),
];

/// Right-stick directions → C-buttons, in [neg, pos] order per axis.
const C_BUTTONS: [(&str, &str); 2] = [("C_LEFT", "C_RIGHT"), ("C_UP", "C_DOWN")];

const STICK_DEADZONE: i16 = 3000;
const C_THRESHOLD: i16 = 16000;

/// One change to push to the ESP32.
pub enum InputEvent {
    Button(&'static str, bool),
    Stick(i8, i8),
}

/// Tracks the previously-sent state so only changes are emitted.
pub struct InputMapper {
    prev_buttons: [bool; 32],
    last_stick: (i8, i8),
    c_state: [bool; 4], // c_left, c_right, c_up, c_down
    initialized: bool,
}

impl InputMapper {
    pub fn new() -> Self {
        Self {
            prev_buttons: [false; 32],
            last_stick: (0, 0),
            c_state: [false; 4],
            initialized: false,
        }
    }

    /// Computes the events needed to bring the ESP32 in line with `state`.
    pub fn diff(&mut self, state: &JoystickState) -> Vec<InputEvent> {
        let mut events = Vec::new();

        for (idx, control) in BUTTON_MAP {
            let now = state.buttons[*idx];
            let was = self.prev_buttons[*idx];
            if !self.initialized {
                if now {
                    events.push(InputEvent::Button(control, true));
                }
            } else if now != was {
                events.push(InputEvent::Button(control, now));
            }
        }

        // Left stick → analog stick.
        let sx = scale_axis(state.axes[0]);
        let sy = scale_axis(state.axes[1]);
        if !self.initialized || (sx, sy) != self.last_stick {
            events.push(InputEvent::Stick(sx, sy));
            self.last_stick = (sx, sy);
        }

        // Right stick → C-buttons (axis 2 = x, axis 3 = y).
        let rx = state.axes[2];
        let ry = state.axes[3];
        let desired = [
            rx < -C_THRESHOLD, // C_LEFT
            rx > C_THRESHOLD,  // C_RIGHT
            ry < -C_THRESHOLD, // C_UP
            ry > C_THRESHOLD,  // C_DOWN
        ];
        let names = [
            C_BUTTONS[0].0,
            C_BUTTONS[0].1,
            C_BUTTONS[1].0,
            C_BUTTONS[1].1,
        ];
        for i in 0..4 {
            if !self.initialized || desired[i] != self.c_state[i] {
                events.push(InputEvent::Button(names[i], desired[i]));
                self.c_state[i] = desired[i];
            }
        }

        self.prev_buttons = state.buttons;
        self.initialized = true;
        events
    }

    /// Returns release events for everything currently held, and zeroes the stick.
    /// Used when entering menu mode or disconnecting so nothing is left "stuck".
    pub fn release_all(&mut self) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for (idx, control) in BUTTON_MAP {
            if self.prev_buttons[*idx] {
                events.push(InputEvent::Button(control, false));
            }
        }
        let names = [
            C_BUTTONS[0].0,
            C_BUTTONS[0].1,
            C_BUTTONS[1].0,
            C_BUTTONS[1].1,
        ];
        for i in 0..4 {
            if self.c_state[i] {
                events.push(InputEvent::Button(names[i], false));
                self.c_state[i] = false;
            }
        }
        if self.last_stick != (0, 0) {
            events.push(InputEvent::Stick(0, 0));
            self.last_stick = (0, 0);
        }
        self.prev_buttons = [false; 32];
        events
    }
}

impl Default for InputMapper {
    fn default() -> Self {
        Self::new()
    }
}

/// Scales a raw joystick axis (i16) to the N64 int8 range with a deadzone.
fn scale_axis(v: i16) -> i8 {
    if v.abs() < STICK_DEADZONE {
        return 0;
    }
    let scaled = (v as i32 * 127) / 32767;
    scaled.clamp(-127, 127) as i8
}
