// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M404F FIR (Finite Impulse Response) Filter: any finite impulse response up to 16384 taps on a flow (1 … 64 channels; DSP (Digital Signal Processing) audit
//! 2026-12-13, issue #143).
//!
//!   SOURCE   DESIGN: a linear-phase high or low pass, a windowed sinc (Kaiser window, β 0 … 14), 15 … 16383 taps;
//!            or IMPORT: coefficients as text (numbers apart by spaces, commas or lines; `#` starts a comment) or a
//!            WAV (Waveform Audio File Format) file (PCM (Pulse-Code Modulation) 16 / 24 / 32 bit or float 32 / 64; its first channel), at most 16384
//!   GAIN     −24 … +24 decibels on the coefficients
//!
//! The convolution: uniformly partitioned overlap-save (the AEC-1's, Plugin-Core inserts/src/aec.rs): blocks of
//! 256 samples, a 512-point FFT (Fast Fourier Transform; rustfft, f64), the response in partitions of 256 and a delay line of the input's
//! spectra. Latency: one block (256 samples) more than the filter's own delay; `meters` reports both (a designed
//! filter's own delay: (taps − 1) / 2, the linear phase).
//!
//! Why: a measured loudspeaker or room correction is an impulse response; a linear-phase split has no phase error.

mod wav;

use rustfft::num_complex::Complex64;
use rustfft::{Fft, FftPlanner};
use serde_json::{json, Map, Value};
use std::f64::consts::PI;
use std::sync::Arc;

pub use wav::{parse_text, parse_wav};

/// The most taps.
pub const MAXIMUM_TAPS: usize = 16384;
/// The block: the samples between two FFTs, and the latency of the convolution.
pub const BLOCK: usize = 256;
/// The FFT size: two blocks.
const TRANSFORM_LENGTH: usize = 2 * BLOCK;
/// The most channels. Why: the Tap's flows are 1 … 64 channels.
const MAXIMUM_CHANNELS: usize = 64;

/// What the coefficients come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The designer's low pass.
    LowPass,
    /// The designer's high pass.
    HighPass,
    /// The imported coefficients.
    Import,
}

impl Kind {
    /// The settings word: lp, hp, import.
    pub fn word(self) -> &'static str {
        match self {
            Kind::LowPass => "lp",
            Kind::HighPass => "hp",
            Kind::Import => "import",
        }
    }
}

/// Gives I0(x), the modified Bessel function of order 0 (its series). Why: the Kaiser window.
fn bessel_zeroth_order(argument: f64) -> f64 {
    let (mut sum, mut term, mut step) = (1.0, 1.0, 1.0);
    while term > 1e-17 * sum {
        term *= (argument / (2.0 * step)).powi(2);
        sum += term;
        step += 1.0;
    }
    sum
}

/// Gives a linear-phase windowed-sinc low or high pass: `taps` (odd) coefficients, cut-off `corner_frequency` (−6 decibels) at `rate`,
/// Kaiser window `beta`. A high pass is the low pass taken from a unit impulse at the centre (spectral inversion).
/// The low pass is scaled to 0 decibels at DC.
///
/// Why: the designer of issue #143 ("linear-phase HP/LP designer (windowed sinc)").
pub fn design(kind: Kind, corner_frequency: f64, taps: usize, beta: f64, rate: f64) -> Vec<f64> {
    let length = (taps.clamp(3, MAXIMUM_TAPS - 1)) | 1;
    let middle = (length - 1) as f64 / 2.0;
    let normalised_corner = (corner_frequency / rate).clamp(1e-6, 0.4999);
    let window_normaliser = bessel_zeroth_order(beta);
    let mut impulse_response: Vec<f64> = (0..length)
        .map(|tap| {
            let offset = tap as f64 - middle;
            let sinc = if offset == 0.0 { 2.0 * normalised_corner } else { (2.0 * PI * normalised_corner * offset).sin() / (PI * offset) };
            let position = offset / middle;
            sinc * bessel_zeroth_order(beta * (1.0 - position * position).max(0.0).sqrt()) / window_normaliser
        })
        .collect();
    let direct_current_gain: f64 = impulse_response.iter().sum();
    impulse_response.iter_mut().for_each(|tap| *tap /= direct_current_gain);
    if kind == Kind::HighPass {
        impulse_response.iter_mut().for_each(|tap| *tap = -*tap);
        impulse_response[length / 2] += 1.0;
    }
    impulse_response
}

/// The response, in partitions: each the FFT of BLOCK taps padded to N.
struct Response {
    parts: Vec<Vec<Complex64>>,
}

/// One channel's state: the last two blocks of input, the ring of input spectra, the output block, the fill.
struct ChannelState {
    input: Vec<f64>,
    frequency_delay_line: Vec<Vec<Complex64>>,
    position: usize,
    output: Vec<f64>,
}

/// The M404F FIR Filter.
pub struct M404F {
    /// IN: false is straight through, with no latency.
    pub on: bool,
    /// What the coefficients come from.
    pub kind: Kind,
    /// The designer's cut-off (−6 decibels), hertz.
    pub corner_frequency: f64,
    /// The designer's length, taps (odd).
    pub taps: usize,
    /// The designer's Kaiser window, β 0 … 14.
    pub beta: f64,
    /// The gain on the coefficients, −24 … +24 decibels.
    pub gain_decibels: f64,
    /// the imported coefficients (kept as given; `kind` Import runs them)
    imported: Vec<f64>,
    /// The text of `imported`, made at the import. Why: `settings` runs under the lock of the audio thread, and the text of
    /// 16384 coefficients takes milliseconds to make.
    imported_text: String,
    /// the name of the import (a file name), for the screen
    pub name: String,
    rate: u32,
    /// the coefficients running (gain applied)
    impulse_response: Vec<f64>,
    response: Response,
    channels: Vec<ChannelState>,
    fill: usize,
    forward: Arc<dyn Fft<f64>>,
    inverse: Arc<dyn Fft<f64>>,
    /// FFT work space
    buffer: Vec<Complex64>,
    accumulator: Vec<Complex64>,
    scratch: Vec<Complex64>,
}

impl Default for M404F {
    fn default() -> Self {
        M404F::new()
    }
}

/// Gives the number in `value` if it is in `lowest` … `highest`. Why: every control is checked.
fn number(key: &str, value: &Value, lowest: f64, highest: f64) -> Result<f64, String> {
    let number = value.as_f64().ok_or_else(|| format!("{key} must be a number"))?;
    if (lowest..=highest).contains(&number) {
        Ok(number)
    } else {
        Err(format!("{key} must be {lowest} … {highest}"))
    }
}

/// Gives the text of `coefficients`, one space between two. Each number reads back as the same one.
fn text_of(coefficients: &[f64]) -> String {
    coefficients.iter().map(|coefficient| format!("{coefficient:e}")).collect::<Vec<_>>().join(" ")
}

impl M404F {
    /// Makes a linear-phase low pass at 20 kilohertz, 255 taps, Kaiser β 8, IN. Why: put on a flow it changes only the
    /// top of the band (and adds its latency, reported).
    pub fn new() -> M404F {
        let mut planner = FftPlanner::new();
        let (forward, inverse) = (planner.plan_fft_forward(TRANSFORM_LENGTH), planner.plan_fft_inverse(TRANSFORM_LENGTH));
        let scratch_length = forward.get_inplace_scratch_len().max(inverse.get_inplace_scratch_len());
        M404F {
            on: true, kind: Kind::LowPass, corner_frequency: 20000.0, taps: 255, beta: 8.0, gain_decibels: 0.0, imported: Vec::new(), imported_text: String::new(), name: String::new(),
            rate: 0, impulse_response: Vec::new(), response: Response { parts: Vec::new() }, channels: Vec::new(), fill: 0,
            forward, inverse, buffer: vec![Complex64::default(); TRANSFORM_LENGTH], accumulator: vec![Complex64::default(); TRANSFORM_LENGTH], scratch: vec![Complex64::default(); scratch_length],
        }
    }

    /// Gives the coefficients that run now (gain applied). Why: the tests and the face's curve.
    pub fn coefficients(&self) -> &[f64] {
        &self.impulse_response
    }

    /// Makes the coefficients from the source at the known rate, and their partitions. The input history is kept
    /// when the number of partitions stays. Why: after a change or a new rate.
    fn design(&mut self) {
        if self.rate == 0 {
            return;
        }
        let gain = 10f64.powf(self.gain_decibels / 20.0);
        let mut impulse_response = match self.kind {
            Kind::Import if !self.imported.is_empty() => self.imported.clone(),
            Kind::Import => vec![1.0],
            kind => design(kind, self.corner_frequency, self.taps, self.beta, self.rate as f64),
        };
        impulse_response.iter_mut().for_each(|tap| *tap *= gain);
        let part_count = impulse_response.len().div_ceil(BLOCK).max(1);
        let mut parts = Vec::with_capacity(part_count);
        for chunk in impulse_response.chunks(BLOCK) {
            let mut part = vec![Complex64::default(); TRANSFORM_LENGTH];
            for (destination, source) in part.iter_mut().zip(chunk) {
                destination.re = *source;
            }
            self.forward.process_with_scratch(&mut part, &mut self.scratch);
            parts.push(part);
        }
        if parts.is_empty() {
            parts.push(vec![Complex64::default(); TRANSFORM_LENGTH]);
        }
        let keep = self.response.parts.len() == parts.len();
        self.response = Response { parts };
        self.impulse_response = impulse_response;
        if !keep {
            for channel in &mut self.channels {
                channel.frequency_delay_line = vec![vec![Complex64::default(); TRANSFORM_LENGTH]; part_count];
                channel.position = 0;
            }
        }
    }

    /// Fits the channel states to `channel_count` channels. Why: a flow of a new width starts from rest.
    fn fit(&mut self, channel_count: usize) {
        if self.channels.len() != channel_count {
            let part_count = self.response.parts.len().max(1);
            self.channels = (0..channel_count.min(MAXIMUM_CHANNELS)).map(|_| ChannelState { input: vec![0.0; TRANSFORM_LENGTH], frequency_delay_line: vec![vec![Complex64::default(); TRANSFORM_LENGTH]; part_count], position: 0, output: vec![0.0; BLOCK] }).collect();
            self.fill = 0;
        }
    }

    /// Runs one block of channel `channel_index`: the newest BLOCK inputs (at the end of `input`) in, BLOCK outputs to `output`.
    /// Why: overlap-save, partitioned: Y = Σ_p H_p · X_(now − p), the last BLOCK of its inverse are valid.
    fn block(&mut self, channel_index: usize) {
        let channel = &mut self.channels[channel_index];
        for (bin, sample) in self.buffer.iter_mut().zip(&channel.input) {
            *bin = Complex64::new(*sample, 0.0);
        }
        self.forward.process_with_scratch(&mut self.buffer, &mut self.scratch);
        let part_count = self.response.parts.len();
        channel.position = (channel.position + 1) % part_count;
        channel.frequency_delay_line[channel.position].copy_from_slice(&self.buffer);
        self.accumulator.iter_mut().for_each(|bin| *bin = Complex64::default());
        for (part_index, part) in self.response.parts.iter().enumerate() {
            let past_input = &channel.frequency_delay_line[(channel.position + part_count - part_index) % part_count];
            for ((sum, response_bin), input_bin) in self.accumulator.iter_mut().zip(part).zip(past_input) {
                *sum += response_bin * input_bin;
            }
        }
        self.inverse.process_with_scratch(&mut self.accumulator, &mut self.scratch);
        for (output, sum) in channel.output.iter_mut().zip(&self.accumulator[BLOCK..]) {
            *output = sum.re / TRANSFORM_LENGTH as f64;
        }
        channel.input.copy_within(BLOCK.., 0);
    }

    /// Runs planar audio in place, BLOCK samples late (nothing while out: straight through, no latency).
    /// Why: the Dsp trait's process.
    pub fn process(&mut self, rate: u32, channels: &mut [&mut [f32]]) {
        if rate != self.rate && rate > 0 {
            self.rate = rate;
            self.channels.clear();
            self.response.parts.clear();
            self.design();
        }
        if !self.on || channels.is_empty() || self.rate == 0 {
            return;
        }
        self.fit(channels.len());
        let frames = channels[0].len();
        let channel_count = self.channels.len();
        for frame in 0..frames {
            for channel_index in 0..channel_count {
                let sample = channels[channel_index][frame] as f64;
                let channel = &mut self.channels[channel_index];
                channel.input[BLOCK + self.fill] = sample;
                channels[channel_index][frame] = channel.output[self.fill] as f32;
            }
            self.fill += 1;
            if self.fill == BLOCK {
                self.fill = 0;
                for channel_index in 0..channel_count {
                    self.block(channel_index);
                }
            }
        }
    }

    /// Gives the latency the convolution adds, samples (one block). Why: issue #143: "latency is reported".
    pub fn latency(&self) -> usize {
        if self.on { BLOCK } else { 0 }
    }

    /// Gives the filter's own delay, samples: (taps − 1) / 2 for a designed (linear-phase) one, the peak of an
    /// imported one. Why: what lines up with the picture is the latency and this.
    pub fn group_delay(&self) -> usize {
        match self.kind {
            Kind::Import => self.impulse_response.iter().enumerate().max_by(|first, second| first.1.abs().total_cmp(&second.1.abs())).map_or(0, |(tap, _)| tap),
            _ => self.impulse_response.len().saturating_sub(1) / 2,
        }
    }

    /// Gives the settings: insert, type (lp / hp / import), `hz` (the corner in hertz), taps, beta, gain_db, name, the imported coefficients
    /// as `coefs` (text, only when the source is import), and read only: `running` (taps running), `latency_ms`,
    /// `delay_ms` (the filter's own). Why: racks.json keeps them and gives them back; the face's screen.
    pub fn settings(&self) -> Value {
        let milliseconds_of = |samples: usize| if self.rate > 0 { (samples as f64 * 1000.0 / self.rate as f64 * 100.0).round() / 100.0 } else { 0.0 };
        let mut settings = json!({"insert": self.on, "type": self.kind.word(), "hz": self.corner_frequency, "taps": self.taps, "beta": self.beta, "gain_db": self.gain_decibels, "name": self.name,
            "running": self.impulse_response.len(), "latency_ms": milliseconds_of(self.latency()), "delay_ms": milliseconds_of(self.group_delay())});
        if self.kind == Kind::Import {
            settings["coefs"] = json!(self.imported_text);
        }
        settings
    }

    /// Changes controls; nothing changes when one is wrong. `coefs`: coefficients as text; `wav`: a WAV file in
    /// base64 (either makes the source import). Why: the face imports a file, the store gives back `coefs`.
    pub fn set(&mut self, changes: &Map<String, Value>) -> Result<(), String> {
        let (mut on, mut kind, mut corner_frequency, mut taps, mut beta, mut gain, mut name) = (self.on, self.kind, self.corner_frequency, self.taps, self.beta, self.gain_decibels, self.name.clone());
        let mut imported: Option<Vec<f64>> = None;
        for (key, value) in changes {
            match key.as_str() {
                "insert" => on = value.as_bool().ok_or("insert must be true or false")?,
                "type" => {
                    kind = match value.as_str() {
                        Some("lp") => Kind::LowPass,
                        Some("hp") => Kind::HighPass,
                        Some("import") => Kind::Import,
                        _ => return Err("type must be lp, hp or import".into()),
                    }
                }
                "hz" => corner_frequency = number(key, value, 10.0, 22000.0)?,
                "taps" => taps = (number(key, value, 15.0, (MAXIMUM_TAPS - 1) as f64)?.round() as usize) | 1,
                "beta" => beta = number(key, value, 0.0, 14.0)?,
                "gain_db" => gain = number(key, value, -24.0, 24.0)?,
                "name" => name = value.as_str().ok_or("name must be text")?.chars().take(64).collect(),
                "running" | "latency_ms" | "delay_ms" => {} // read only
                "coefs" => imported = Some(parse_text(value.as_str().ok_or("coefs must be text")?)?),
                "wav" => imported = Some(parse_wav(&wav::base64(value.as_str().ok_or("wav must be base64 text")?)?)?),
                _ => return Err(format!("M404F has no control '{key}'")),
            }
        }
        if let Some(impulse_response) = imported {
            if impulse_response.is_empty() || impulse_response.len() > MAXIMUM_TAPS {
                return Err(format!("an import is 1 … {MAXIMUM_TAPS} coefficients (this one {})", impulse_response.len()));
            }
            // "NaN" (not a number) and "inf" read as numbers. One of them in the filter makes its output no audio at all.
            if impulse_response.iter().any(|coefficient| !coefficient.is_finite()) {
                return Err("an import with a coefficient that is not a number".into());
            }
            if changes.get("type").is_none() {
                kind = Kind::Import;
            }
            self.imported_text = text_of(&impulse_response);
            self.imported = impulse_response;
        }
        (self.on, self.kind, self.corner_frequency, self.taps, self.beta, self.gain_decibels, self.name) = (on, kind, corner_frequency, taps, beta, gain, name);
        self.design();
        Ok(())
    }

    /// Gives each meter of `meters` by name, as a number (a flag 0 or 1; no reading: NaN, not a number), without
    /// building JSON (JavaScript Object Notation).
    ///
    /// Why: a plugin reads the meters on its audio thread, which must not allocate (WBSps.ca-Site-building-tools#43).
    pub fn read_meters(&self, visit: &mut dyn FnMut(&'static str, f32)) {
        let milliseconds_of = |samples: usize| if self.rate > 0 { (samples as f64 * 1000.0 / self.rate as f64 * 100.0).round() / 100.0 } else { 0.0 };
        let (latency, delay) = (self.latency(), self.group_delay());
        visit("lamp", f32::from(u8::from(self.on)));
        visit("taps", self.impulse_response.len() as f32);
        visit("latency", latency as f32);
        visit("latency_ms", milliseconds_of(latency) as f32);
        visit("delay", delay as f32);
        visit("delay_ms", milliseconds_of(delay) as f32);
    }

    /// Gives the meters: lamp (IN), taps running, latency (samples, milliseconds), the filter's own delay (samples).
    /// Why: issue #143's "latency is reported"; the face's screen.
    pub fn meters(&self) -> Value {
        let milliseconds_of = |samples: usize| if self.rate > 0 { (samples as f64 * 1000.0 / self.rate as f64 * 100.0).round() / 100.0 } else { 0.0 };
        json!({"lamp": self.on, "taps": self.impulse_response.len(), "latency": self.latency(), "latency_ms": milliseconds_of(self.latency()), "delay": self.group_delay(), "delay_ms": milliseconds_of(self.group_delay())})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives `sample_count` samples of noise from a small generator. Why: repeatable without a dependency.
    fn noise(sample_count: usize, seed: u64) -> Vec<f32> {
        let mut state = seed;
        (0..sample_count)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((state >> 33) as f64 / (1u64 << 31) as f64 - 1.0) as f32 * 0.5
            })
            .collect()
    }

    /// Gives the direct convolution of `input` with `response`, f64. Why: the known answer.
    fn direct(input: &[f32], response: &[f64]) -> Vec<f64> {
        (0..input.len()).map(|sample_index| response.iter().enumerate().take(sample_index + 1).map(|(tap, coefficient)| coefficient * input[sample_index - tap] as f64).sum()).collect()
    }

    /// "NaN" (not a number) and "inf" are not coefficients: the filter keeps what it had.
    #[test]
    fn an_import_with_no_number_in_it_is_refused() {
        let mut filter = M404F::new();
        let set = |filter: &mut M404F, changes: Value| filter.set(changes.as_object().unwrap());
        set(&mut filter, json!({"coefs": "0.5 0.25"})).unwrap();
        for text in ["NaN", "0.5 inf", "1e999"] {
            assert!(set(&mut filter, json!({"coefs": text})).is_err(), "{text}");
        }
        assert_eq!(filter.imported, [0.5, 0.25]);
    }

    /// The settings of an import give the text that the import made, also after a refused import, and it reads back as the
    /// same coefficients.
    #[test]
    fn an_import_keeps_its_text() {
        let mut filter = M404F::new();
        assert!(filter.settings().get("coefs").is_none(), "a designed filter has no text");
        filter.set(json!({"coefs": "0.5\n-1.25e-3, 0.1"}).as_object().unwrap()).unwrap();
        assert_eq!(filter.settings()["coefs"], json!("5e-1 -1.25e-3 1e-1"));
        assert!(filter.set(json!({"coefs": "0.5 word"}).as_object().unwrap()).is_err());
        assert!(filter.set(json!({"coefs": "0.75", "hz": 1.0}).as_object().unwrap()).is_err());
        assert_eq!(filter.settings()["coefs"], json!("5e-1 -1.25e-3 1e-1"), "a refused change changes nothing");
        filter.set(json!({"type": "lp"}).as_object().unwrap()).unwrap();
        assert!(filter.settings().get("coefs").is_none());
        filter.set(json!({"type": "import"}).as_object().unwrap()).unwrap();
        assert_eq!(filter.settings()["coefs"], json!("5e-1 -1.25e-3 1e-1"), "it is kept while another source runs");
        let mut again = M404F::new();
        again.set(json!({"coefs": filter.settings()["coefs"]}).as_object().unwrap()).unwrap();
        assert_eq!(again.imported, filter.imported);
    }

    /// The issue's known answer: the output equals the direct convolution, BLOCK samples late, to −120 decibels of its
    /// peak, for 16384 imported taps (decaying noise, a room), in uneven blocks, two channels; the latency reported
    /// is BLOCK.
    #[test]
    fn equals_direct_convolution_to_minus_120_decibels() {
        for taps in [1, 255, 256, 257, 3000, MAXIMUM_TAPS] {
            let response: Vec<f64> = noise(taps, 7).iter().enumerate().map(|(tap, sample)| *sample as f64 * (-(tap as f64) / 3000.0).exp()).collect();
            let mut filter = M404F::new();
            let text = response.iter().map(|coefficient| format!("{coefficient:e}")).collect::<Vec<_>>().join("\n");
            filter.set(json!({"coefs": text}).as_object().unwrap()).unwrap();
            let inputs = [noise(20000, 1), noise(20000, 2)];
            let mut outputs = inputs.clone();
            let mut at = 0;
            for length in [1usize, 100, 511, 64, 3000].iter().cycle() {
                if at >= outputs[0].len() {
                    break;
                }
                let end = (at + length).min(outputs[0].len());
                let (first, second) = outputs.split_at_mut(1);
                filter.process(48000, &mut [&mut first[0][at..end], &mut second[0][at..end]]);
                at = end;
            }
            assert_eq!(filter.latency(), BLOCK);
            for channel in 0..2 {
                let want = direct(&inputs[channel], filter.coefficients());
                let peak = want.iter().fold(0.0f64, |peak, sample| peak.max(sample.abs()));
                let error = (BLOCK..inputs[channel].len()).map(|sample_index| (outputs[channel][sample_index] as f64 - want[sample_index - BLOCK]).abs()).fold(0.0f64, f64::max);
                let decibels = 20.0 * (error / peak).log10();
                assert!(decibels < -120.0, "{taps} taps ch {channel}: {decibels:.1} dB");
                assert!(outputs[channel][..BLOCK].iter().all(|sample| *sample == 0.0));
            }
        }
    }

    /// The designer: a linear-phase low pass is symmetric, −6.02 decibels at its cut-off, flat (± 0.01 decibels) below it and
    /// under −80 decibels above it, out of its transition band (Kaiser β 8: about 5.0 / taps of the rate each side);
    /// a high pass the mirror. 48 kilohertz, 1023 taps, 1 kilohertz.
    #[test]
    fn designer_is_linear_phase_and_meets_its_corner() {
        let rate = 48000.0;
        let response_decibels = |coefficients: &[f64], frequency: f64| {
            let angular_frequency = 2.0 * PI * frequency / rate;
            let (real, imaginary) = coefficients.iter().enumerate().fold((0.0, 0.0), |(real_sum, imaginary_sum), (tap, coefficient)| (real_sum + coefficient * (angular_frequency * tap as f64).cos(), imaginary_sum - coefficient * (angular_frequency * tap as f64).sin()));
            10.0 * (real * real + imaginary * imaginary).log10()
        };
        let transition_width = 5.0 / 1023.0 * rate;
        for kind in [Kind::LowPass, Kind::HighPass] {
            let coefficients = design(kind, 1000.0, 1023, 8.0, rate);
            assert_eq!(coefficients.len(), 1023);
            assert!(coefficients.iter().zip(coefficients.iter().rev()).all(|(first, second)| (first - second).abs() < 1e-15), "symmetric");
            assert!((response_decibels(&coefficients, 1000.0) + 6.02).abs() < 0.05, "{:?} at the corner {:.3}", kind, response_decibels(&coefficients, 1000.0));
            let (pass, stop) = if kind == Kind::LowPass { ((20.0, 1000.0 - transition_width), (1000.0 + transition_width, 23900.0)) } else { ((1000.0 + transition_width, 23900.0), (20.0, 1000.0 - transition_width)) };
            for step in 0..=200 {
                let fraction = step as f64 / 200.0;
                let pass_frequency = pass.0 * (pass.1 / pass.0).powf(fraction);
                let stop_frequency = stop.0 * (stop.1 / stop.0).powf(fraction);
                assert!(response_decibels(&coefficients, pass_frequency).abs() < 0.01, "{kind:?} pass {pass_frequency:.0} Hz: {:.4}", response_decibels(&coefficients, pass_frequency));
                assert!(response_decibels(&coefficients, stop_frequency) < -80.0, "{kind:?} stop {stop_frequency:.0} Hz: {:.1}", response_decibels(&coefficients, stop_frequency));
            }
        }
    }

    /// The meters report the latency (BLOCK, in milliseconds at the rate) and a designed filter's own delay ((taps − 1) / 2).
    #[test]
    fn latency_is_reported() {
        let mut filter = M404F::new();
        filter.set(json!({"type": "hp", "hz": 80.0, "taps": 4095}).as_object().unwrap()).unwrap();
        filter.process(48000, &mut [&mut [0f32; 10][..]]);
        let meters = filter.meters();
        assert_eq!(meters["latency"], json!(256));
        assert_eq!(meters["latency_ms"], json!(5.33));
        assert_eq!(meters["delay"], json!(2047));
        assert_eq!(meters["taps"], json!(4095));
    }

    /// A WAV import (24-bit PCM, two channels: the first is taken) gives its samples as coefficients.
    #[test]
    fn imports_a_wav() {
        let coefficients = [0.5f64, -0.25, 0.125, 0.0, -1.0 + 1.0 / 8388608.0];
        let mut data = Vec::new();
        for coefficient in coefficients {
            let sample = (coefficient * 8388608.0).round() as i32;
            data.extend_from_slice(&sample.to_le_bytes()[..3]);
            data.extend_from_slice(&[0x11, 0x22, 0x33]);
        }
        let wav = wav::tests_make(1, 2, 24, 48000, &data);
        let got = parse_wav(&wav).unwrap();
        assert_eq!(got.len(), coefficients.len());
        assert!(got.iter().zip(coefficients).all(|(first, second)| (first - second).abs() < 1e-9), "{got:?}");
        let mut filter = M404F::new();
        filter.set(json!({"wav": wav::tests_base64(&wav), "name": "ROOM.WAV"}).as_object().unwrap()).unwrap();
        assert_eq!(filter.kind, Kind::Import);
        assert_eq!(filter.settings()["name"], json!("ROOM.WAV"));
        // The same file in the two forms that can pass 4 gigabytes: the size of the data is in the `ds64` chunk.
        for form in [b"RF64", b"BW64"] {
            let mut long = form.to_vec();
            long.extend_from_slice(b"\xff\xff\xff\xffWAVEds64\x1c\0\0\0");
            for number in [(wav.len() + 28) as u64, data.len() as u64, 5] {
                long.extend_from_slice(&number.to_le_bytes());
            }
            long.extend_from_slice(&[0; 4]);
            long.extend_from_slice(&wav[12..40]);
            long.extend_from_slice(&[0xff; 4]);
            long.extend_from_slice(&data);
            long.extend_from_slice(b"LIST\x02\0\0\0ab");
            assert_eq!(parse_wav(&long).unwrap(), got);
        }
    }

    /// Settings round-trip (an import too, by its `coefs`); a wrong control or too many taps changes nothing.
    #[test]
    fn settings_round_trip_and_are_checked() {
        let mut filter = M404F::new();
        filter.set(json!({"coefs": "# a room\n1, 0.5 0.25\n-0.125", "gain_db": -3.0}).as_object().unwrap()).unwrap();
        let mut copy = M404F::new();
        copy.set(filter.settings().as_object().unwrap()).unwrap();
        assert_eq!(copy.settings(), filter.settings());
        let before = copy.settings();
        let big = vec!["0.1"; MAXIMUM_TAPS + 1].join(" ");
        for bad in [json!({"coefs": big}), json!({"type": "bp"}), json!({"taps": 20000}), json!({"q": 1}), json!({"coefs": "1 x 2"})] {
            assert!(copy.set(bad.as_object().unwrap()).is_err());
            assert_eq!(copy.settings(), before);
        }
    }

    /// OUT is straight through with no latency.
    #[test]
    fn out_is_straight_through() {
        let mut filter = M404F::new();
        filter.set(json!({"insert": false}).as_object().unwrap()).unwrap();
        let input = noise(1000, 3);
        let mut output = input.clone();
        filter.process(48000, &mut [&mut output[..]]);
        assert_eq!(input, output);
        assert_eq!(filter.latency(), 0);
    }

    /// `read_meters` gives the same names and values as `meters`, before any audio and after a second of it.
    #[test]
    fn read_meters_gives_what_meters_gives() {
        let mut module = M404F::new();
        for round in 0..2 {
            if round == 1 {
                let mut left: Vec<f32> = (0..48_000).map(|sample_index| (sample_index as f32 * 0.13).sin() * 0.5).collect();
                let mut right = left.clone();
                for (left_block, right_block) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
                    module.process(48_000, &mut [left_block, right_block]);
                }
            }
            let expected = module.meters();
            let mut count = 0;
            module.read_meters(&mut |name, value| {
                count += 1;
                let wanted = match &expected[name] {
                    serde_json::Value::Bool(flag) => f32::from(u8::from(*flag)),
                    serde_json::Value::Null => f32::NAN,
                    number => number.as_f64().expect("a meter is a number or a flag") as f32,
                };
                assert!(value == wanted || (value.is_nan() && wanted.is_nan()), "{name}: {value} is not {wanted}");
            });
            assert_eq!(Some(count), expected.as_object().map(|meters| meters.len()));
        }
    }
}
