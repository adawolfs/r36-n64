//! Shared R36S controller state consumed by UI navigation and N64 input mapping.

#[derive(Debug, Clone)]
pub struct JoystickState {
    pub buttons: [bool; 32],
    pub axes: [i16; 4],
}

impl JoystickState {
    pub fn new() -> Self {
        Self {
            buttons: [false; 32],
            axes: [0; 4],
        }
    }
}

impl Default for JoystickState {
    fn default() -> Self {
        Self::new()
    }
}
