//! Audio output through cpal (feature `device`).
//!
//! Backends: WASAPI (Windows), CoreAudio (macOS, iOS), ALSA (Linux),
//! AAudio (Android) and WebAudio (wasm32, through cpal's `wasm-bindgen`
//! feature, which this crate enables on wasm32 only).
//!
//! Web: browsers keep audio suspended until a user gesture. Call
//! `start_output` from a click, tap or key handler, or call
//! `OutputHandle::resume` from such a handler after an earlier start.
//!
//! Android: cpal needs the JVM and activity context from `ndk-context`. The
//! usual Android glue (`android-activity`, used by winit) sets it up.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::Audio;

/// A running output stream. Dropping it stops the audio.
pub struct OutputHandle {
    stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
}

impl OutputHandle {
    /// Start or restart playback. On the web, call this from a user gesture.
    pub fn resume(&self) -> Result<(), String> {
        self.stream.play().map_err(|e| e.to_string())
    }

    /// Pause playback (for example when the app goes to the background).
    pub fn pause(&self) -> Result<(), String> {
        self.stream.pause().map_err(|e| e.to_string())
    }

    /// The device sample rate. `start_output` already set the `Audio` to it.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
}

/// Open the default output device and play `audio` through it.
///
/// The device's default configuration is used. The `Audio` sample rate is
/// changed to the device rate. Any channel count and the common sample
/// formats are supported.
pub fn start_output(audio: Arc<Mutex<Audio>>) -> Result<OutputHandle, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| "no default output device".to_string())?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    {
        let mut a = audio.lock().unwrap_or_else(|p| p.into_inner());
        a.set_sample_rate(config.sample_rate);
    }
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, audio),
        SampleFormat::F64 => build::<f64>(&device, &config, audio),
        SampleFormat::I16 => build::<i16>(&device, &config, audio),
        SampleFormat::I32 => build::<i32>(&device, &config, audio),
        SampleFormat::U16 => build::<u16>(&device, &config, audio),
        SampleFormat::I8 => build::<i8>(&device, &config, audio),
        SampleFormat::U8 => build::<u8>(&device, &config, audio),
        other => Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(OutputHandle { stream, sample_rate: config.sample_rate, channels: config.channels })
}

fn build<T>(device: &cpal::Device, config: &StreamConfig, audio: Arc<Mutex<Audio>>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    // Scratch buffer, grown only when the device asks for a larger block.
    let mut scratch: Vec<f32> = Vec::with_capacity(8192);
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                if scratch.len() < data.len() {
                    scratch.resize(data.len(), 0.0);
                }
                let buf = &mut scratch[..data.len()];
                match audio.lock() {
                    Ok(mut a) => a.render(buf, channels),
                    Err(p) => p.into_inner().render(buf, channels),
                }
                for (d, s) in data.iter_mut().zip(buf.iter()) {
                    *d = T::from_sample(*s);
                }
            },
            |err| {
                #[cfg(not(target_arch = "wasm32"))]
                eprintln!("audio stream error: {err}");
                #[cfg(target_arch = "wasm32")]
                let _ = err;
            },
            None,
        )
        .map_err(|e| e.to_string())
}
