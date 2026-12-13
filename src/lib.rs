//! Jellyfish: a jellyfish that swims to the music, drawn with Braille dots.
//! It strokes on every beat and swims faster to faster music. Kick, snare and
//! hi-hat each light a different part of it.
//!
//! The way through: render (jelly.rs) turns the time since the last frame
//! into ticks of 25 ms. play runs a tick of music: it finds the drums, the
//! tempo and the drops in the bands (music.rs, tempo.rs) and moves the
//! jellies (swim.rs). rest is a tick of a pause. draw then makes the picture
//! from the state (draw.rs), in the colors of the theme (theme.rs).
mod draw;
mod music;
mod state;
mod swim;
mod tempo;
mod theme;

use cliamp_plugin::{Frame, Reply, Value, plugin};

fn handle(_: &str, _: &Value) -> Reply {
    Ok(Value::Null)
}

// An empty panel for now.
fn draw(frame: &Frame) -> Vec<u8> {
    let line = "\u{2800}".repeat(frame.cols);
    vec![line; frame.rows].join("\n").into_bytes()
}

plugin!(handle, draw);
