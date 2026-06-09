//! SDL2 joystick/controller input normalized to the existing R36S button/axis model.

use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::Event;
use sdl2::joystick::Joystick;
use sdl2::{GameControllerSubsystem, JoystickSubsystem};

use crate::input_state::JoystickState;

pub struct SdlInput {
    controllers: Vec<GameController>,
    joysticks: Vec<Joystick>,
    state: JoystickState,
    prev_buttons: [bool; 32],
}

impl SdlInput {
    pub fn open(
        controllers: &GameControllerSubsystem,
        joysticks: &JoystickSubsystem,
    ) -> Result<Self, String> {
        let count = joysticks.num_joysticks()?;
        let mut opened_controllers = Vec::new();
        let mut opened_joysticks = Vec::new();

        for id in 0..count {
            if controllers.is_game_controller(id) {
                match controllers.open(id) {
                    Ok(controller) => opened_controllers.push(controller),
                    Err(_) => {
                        if let Ok(joystick) = joysticks.open(id) {
                            opened_joysticks.push(joystick);
                        }
                    }
                }
            } else if let Ok(joystick) = joysticks.open(id) {
                opened_joysticks.push(joystick);
            }
        }

        Ok(Self {
            controllers: opened_controllers,
            joysticks: opened_joysticks,
            state: JoystickState::new(),
            prev_buttons: [false; 32],
        })
    }

    pub fn controller_count(&self) -> usize {
        self.controllers.len()
    }

    pub fn joystick_count(&self) -> usize {
        self.joysticks.len()
    }

    pub fn state(&self) -> &JoystickState {
        &self.state
    }

    pub fn edges(&self) -> [bool; 32] {
        let mut edges = [false; 32];
        for (i, edge) in edges.iter_mut().enumerate() {
            *edge = self.state.buttons[i] && !self.prev_buttons[i];
        }
        edges
    }

    pub fn finish_frame(&mut self) {
        self.prev_buttons = self.state.buttons;
    }

    pub fn apply_event(&mut self, event: &Event) {
        match *event {
            Event::JoyButtonDown { button_idx, .. } => {
                if self.accept_raw_button(button_idx as usize) {
                    self.set_button(button_idx as usize, true);
                }
            }
            Event::JoyButtonUp { button_idx, .. } => {
                if self.accept_raw_button(button_idx as usize) {
                    self.set_button(button_idx as usize, false);
                }
            }
            Event::JoyAxisMotion {
                axis_idx, value, ..
            } => {
                if self.accept_raw_axis() {
                    self.set_axis(axis_idx as usize, value);
                }
            }
            Event::ControllerButtonDown { button, .. } => {
                if let Some(idx) = controller_button_index(button) {
                    self.set_button(idx, true);
                }
            }
            Event::ControllerButtonUp { button, .. } => {
                if let Some(idx) = controller_button_index(button) {
                    self.set_button(idx, false);
                }
            }
            Event::ControllerAxisMotion { axis, value, .. } => {
                if let Some(idx) = controller_axis_index(axis) {
                    self.set_axis(idx, value);
                }
            }
            _ => {}
        }
    }

    fn set_button(&mut self, idx: usize, pressed: bool) {
        if idx < self.state.buttons.len() {
            self.state.buttons[idx] = pressed;
        }
    }

    fn set_axis(&mut self, idx: usize, value: i16) {
        if idx < self.state.axes.len() {
            self.state.axes[idx] = value;
        }
    }

    fn accept_raw_button(&self, idx: usize) -> bool {
        self.controllers.is_empty() || idx == 12 || idx == 13
    }

    fn accept_raw_axis(&self) -> bool {
        self.controllers.is_empty()
    }
}

fn controller_button_index(button: Button) -> Option<usize> {
    match button {
        // R36S face buttons are labelled Nintendo-style (A=east, B=south, X=north,
        // Y=west) but SDL names them positionally (Button::A=south, B=east, X=west,
        // Y=north). Map by physical label so app index 1 ("A") is the button the
        // user reads as A, etc.
        Button::A => Some(0), // SDL south = physical "B"
        Button::B => Some(1), // SDL east  = physical "A"
        Button::X => Some(3), // SDL west  = physical "Y"
        Button::Y => Some(2), // SDL north = physical "X"
        Button::LeftShoulder => Some(4),
        Button::RightShoulder => Some(5),
        Button::LeftStick => Some(14),
        Button::RightStick => Some(15),
        Button::DPadUp => Some(8),
        Button::DPadDown => Some(9),
        Button::DPadLeft => Some(10),
        Button::DPadRight => Some(11),
        Button::Back => Some(12),
        Button::Start => Some(13),
        _ => None,
    }
}

fn controller_axis_index(axis: Axis) -> Option<usize> {
    match axis {
        Axis::LeftX => Some(0),
        Axis::LeftY => Some(1),
        Axis::RightX => Some(2),
        Axis::RightY => Some(3),
        _ => None,
    }
}
