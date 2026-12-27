//! Windows input wire types only. Phone gestures use a separate protocol.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InputEvent {
    Begin,
    Point { x: u16, y: u16 },
    Release,
    Move { dx: i16, dy: i16 },
    Wheel { delta: i16, horizontal: bool },
    Mouse { button: Button, down: bool },
    Key { vk: u16, extended: bool, down: bool },
}
