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
mod jelly;
mod music;
mod state;
mod swim;
mod tempo;
#[cfg(test)]
mod tests;
mod theme;

use cliamp_plugin::{Frame, Reply, Value, call, json, plugin};
use jelly::{FRAME, Host, Jellyfish, Status};
use state::BANDS;
use std::cell::{Cell, RefCell};
use theme::Config;

thread_local! {
    static ACTIVE: RefCell<Option<Jellyfish>> = const { RefCell::new(None) };
    static LAST_FRAME: Cell<u64> = const { Cell::new(0) };
}

struct Cliamp;

// A failed host call is not worth stopping the picture for.
impl Host for Cliamp {
    fn now(&mut self) -> f64 {
        // The diagnostic host has no clock. Count the frames there.
        match call("time", json!({})).ok().and_then(|t| t.as_f64()) {
            Some(ms) => ms / 1000.0,
            None => LAST_FRAME.get() as f64 * FRAME,
        }
    }

    fn recall(&mut self, key: &str) -> Value {
        call("store.get", json!({"key": key})).unwrap_or(Value::Null)
    }

    fn remember(&mut self, key: &str, value: &str) {
        let _ = call("store.set", json!({"key": key, "value": value}));
    }

    fn forget(&mut self) {
        let _ = call("store.clear", json!({}));
    }

    fn bind(&mut self, key: &str, about: &str) -> Result<(), String> {
        call("keymap.bind", json!({"key": key, "description": about})).map(|_| ())
    }

    fn say(&mut self, text: &str) {
        let _ = call("ui.message", json!({"text": text}));
    }

    fn warn(&mut self, text: &str) {
        let _ = call("log", json!({"level": "warn", "message": text}));
    }
}

fn read_status(player: &Value) -> Option<Status> {
    match player["status"].as_str()? {
        "playing" => Some(Status::Playing),
        "paused" => Some(Status::Paused),
        "stopped" => Some(Status::Stopped),
        _ => None,
    }
}

// After a frame that took too long cliamp closes the instance and starts a
// new one with the next event, without vis.init. So whichever event comes
// first reads the config and the store.
fn start() -> Jellyfish {
    let config = call("config", json!({})).unwrap_or(Value::Null);
    let mut jelly = Jellyfish::new(&mut Cliamp, Config::from(config));
    let player = call("player.get", json!({})).ok();
    if let Some(status) = player.as_ref().and_then(read_status) {
        jelly.status = status;
    }
    jelly
}

fn handle(method: &str, params: &Value) -> Reply {
    ACTIVE.with_borrow_mut(|active| {
        let jelly = active.get_or_insert_with(start);
        match method {
            "vis.init" => jelly.init(),
            "vis.destroy" => jelly.leave(),
            "playback.state" => {
                if let Some(status) = read_status(params) {
                    jelly.status = status;
                }
            }
            // cliamp delivers no key but the one the plugin bound.
            "key" => jelly.next_theme(&mut Cliamp),
            "command.theme" => {
                let args: Vec<&str> = params
                    .as_array()
                    .map(|args| args.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                return Ok(json!(jelly.theme_command(&mut Cliamp, &args)));
            }
            // app.start has nothing to do but start the plugin, which binds
            // the key.
            _ => {}
        }
        Ok(Value::Null)
    })
}

fn draw(frame: &Frame) -> Vec<u8> {
    LAST_FRAME.set(frame.number);
    let mut bands = [0.0; BANDS];
    // play takes out what is not a number.
    for (band, level) in bands.iter_mut().zip(&frame.bands) {
        *band = *level as f64;
    }
    ACTIVE.with_borrow_mut(|active| {
        active
            .get_or_insert_with(start)
            .render(&mut Cliamp, &bands, frame.number, frame.rows, frame.cols)
            .as_bytes()
            .to_vec()
    })
}

plugin!(handle, draw);
