//! Play a track through the default output device.
//!
//! Usage: cargo run --release -p audio --features device --example play -- [track] [seconds]
//! Tracks: title, level1, level2, level3, level4, win, lose.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use audio::{start_output, Audio, Sfx, Track};

fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "title".into());
    let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(10);
    let track = Track::ALL.into_iter().find(|t| t.name() == name).expect("unknown track");
    let audio = Arc::new(Mutex::new(Audio::new(48_000)));
    audio.lock().unwrap().play_music(track);
    let handle = start_output(audio.clone()).expect("cannot open audio output");
    println!("Playing {} at {} Hz, {} channels", name, handle.sample_rate(), handle.channels());
    for i in 0..secs {
        std::thread::sleep(Duration::from_secs(1));
        audio.lock().unwrap().play_sfx(Sfx::ALL[i as usize % Sfx::ALL.len()]);
    }
}
