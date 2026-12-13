//! Render every track and every sound effect to 16-bit PCM WAV files.
//!
//! Usage: cargo run --release -p audio --example render_wav -- <output folder>
//!
//! Prints peak and RMS per file, a stress mix (music plus many effects) and
//! the real-time factor of the renderer.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use audio::{Audio, Sfx, Track};

const RATE: u32 = 44_100;

fn write_wav(path: &Path, samples: &[f32], rate: u32) -> std::io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVE");
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    b.extend_from_slice(&2u16.to_le_bytes()); // block align
    b.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    fs::File::create(path)?.write_all(&b)
}

fn stats(s: &[f32]) -> (f32, f32) {
    let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let rms = (s.iter().map(|x| (*x as f64) * (*x as f64)).sum::<f64>() / s.len().max(1) as f64).sqrt() as f32;
    (peak, rms)
}

fn db(x: f32) -> f32 {
    if x <= 0.0 { -999.0 } else { 20.0 * x.log10() }
}

fn report(name: &str, s: &[f32]) {
    let (peak, rms) = stats(s);
    let clipped = s.iter().filter(|x| x.abs() >= 0.9999).count();
    println!(
        "{:<22} {:>7.2} s  peak {:.3} ({:>6.1} dBFS)  rms {:.3} ({:>6.1} dBFS)  clipped {}",
        name,
        s.len() as f32 / RATE as f32,
        peak,
        db(peak),
        rms,
        db(rms),
        clipped
    );
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: render_wav <output folder>"));
    fs::create_dir_all(&dir).expect("cannot create output folder");

    let mut total_audio = 0.0f64;
    let mut total_wall = 0.0f64;

    println!("Tracks:");
    for t in Track::ALL {
        let mut a = Audio::new(RATE);
        a.play_music(t);
        let secs = if t.loops() {
            a.track_seconds(t)
        } else {
            a.track_seconds(t) + 2.0
        };
        let mut buf = vec![0.0f32; (secs * RATE as f64) as usize];
        let start = Instant::now();
        a.render(&mut buf, 1);
        total_wall += start.elapsed().as_secs_f64();
        total_audio += secs;
        write_wav(&dir.join(format!("music_{}.wav", t.name())), &buf, RATE).expect("write failed");
        report(t.name(), &buf);
    }

    println!("Sound effects:");
    for s in Sfx::ALL {
        let mut a = Audio::new(RATE);
        a.play_sfx(s);
        let mut out = Vec::new();
        let mut block = vec![0.0f32; RATE as usize / 100];
        let mut tail = 0;
        while tail < 30 && out.len() < RATE as usize * 5 {
            a.render(&mut block, 1);
            out.extend_from_slice(&block);
            if !a.is_sfx_active() && block.iter().all(|x| x.abs() < 1e-4) {
                tail += 1;
            }
        }
        write_wav(&dir.join(format!("sfx_{}.wav", s.name())), &out, RATE).expect("write failed");
        report(s.name(), &out);
    }

    // Stress mix: the busiest track with many effects fired together.
    let mut a = Audio::new(RATE);
    a.play_music(Track::Level3);
    let mut mix = Vec::new();
    let mut block = vec![0.0f32; RATE as usize / 50];
    for i in 0..(RATE as usize * 10 / block.len()) {
        if i % 5 == 0 {
            a.play_sfx(Sfx::ALL[(i / 5) % Sfx::ALL.len()]);
            a.play_sfx(Sfx::Explode);
            a.play_sfx(Sfx::Nuke);
        }
        a.render(&mut block, 1);
        mix.extend_from_slice(&block);
    }
    write_wav(&dir.join("stress_mix.wav"), &mix, RATE).expect("write failed");
    println!("Stress mix:");
    report("level3+sfx", &mix);

    // Benchmark: both SIDs busy, stereo 48 kHz.
    let mut a = Audio::new(48_000);
    a.play_music(Track::Title);
    let mut buf = vec![0.0f32; 1024 * 2];
    let seconds = 30.0;
    let blocks = (seconds * 48_000.0 / 1024.0) as usize;
    let start = Instant::now();
    for i in 0..blocks {
        if i % 8 == 0 {
            a.play_sfx(Sfx::Tunnel);
        }
        a.render(&mut buf, 2);
    }
    let wall = start.elapsed().as_secs_f64();
    let audio_s = blocks as f64 * 1024.0 / 48_000.0;
    println!();
    println!("Real-time factor, music only, 44.1 kHz mono: {:.0}x", total_audio / total_wall);
    println!("Real-time factor, music + sfx, 48 kHz stereo: {:.0}x ({:.2} ms per second of audio)", audio_s / wall, wall * 1000.0 / audio_s);
}
