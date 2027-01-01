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
    Click { x: u16, y: u16, button: Button },
    Release,
    Move { dx: i16, dy: i16 },
    Wheel { delta: i16, horizontal: bool },
    Mouse { button: Button, down: bool },
    Key { vk: u16, extended: bool, down: bool },
    Unicode(#[serde(deserialize_with = "read_unicode")] String),
}

// Match the Java/DOM input length, including two units per supplementary scalar.
pub(crate) fn valid_unicode(text: &str) -> bool {
    !text.is_empty()
        && text.encode_utf16().take(257).count() <= 256
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

fn read_unicode<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<String, D::Error> {
    let text = String::deserialize(decoder)?;
    if valid_unicode(&text) {
        Ok(text)
    } else {
        Err(serde::de::Error::custom(
            "请输入 1–256 个 UTF-16 码元的单行文字",
        ))
    }
}
