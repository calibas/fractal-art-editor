//! Signal generator: procedural waveforms that produce Signal data
//!
//! Generators create time-series signals from mathematical waveforms.
//! Output range is 0.0 to 1.0 — amplitude mapping to parameter ranges
//! is handled by animation tracks (TrackSource::Signal).

use serde::{Deserialize, Serialize};

use super::{Signal, SignalType};

/// Waveform type for signal generators
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaveformType {
    Sine,
    Triangle,
    Sawtooth,
    Square,
    Noise,
}

impl WaveformType {
    /// All available waveform types
    pub const ALL: &'static [WaveformType] = &[
        WaveformType::Sine,
        WaveformType::Triangle,
        WaveformType::Sawtooth,
        WaveformType::Square,
        WaveformType::Noise,
    ];

    /// Display name for UI
    pub fn display_name(&self) -> &'static str {
        match self {
            WaveformType::Sine => "Sine",
            WaveformType::Triangle => "Triangle",
            WaveformType::Sawtooth => "Sawtooth",
            WaveformType::Square => "Square",
            WaveformType::Noise => "Noise",
        }
    }
}

impl std::fmt::Display for WaveformType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display_name())
    }
}

/// The rate generators render at. 100 Hz is plenty for a control
/// signal, and every caller that renders one into samples (a `.signal`
/// file, an export of an animation never adopted) must use the same one.
/// A waveform track reads `GeneratorConfig::value_at` directly.
pub const SAMPLE_RATE: f64 = 100.0;

/// Configuration for a procedural signal generator
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorConfig {
    /// Signal name (e.g., "sine_1hz")
    pub name: String,
    /// Waveform shape
    pub waveform: WaveformType,
    /// Frequency in Hz
    pub frequency: f64,
    /// Phase offset (0.0 to 1.0)
    #[serde(default)]
    pub phase: f64,
}

impl GeneratorConfig {
    /// Create a new generator with default parameters
    pub fn new(name: String) -> Self {
        Self {
            name,
            waveform: WaveformType::Sine,
            frequency: 1.0,
            phase: 0.0,
        }
    }

    /// The noise generator's starting state, from the name.
    fn noise_seed(&self) -> u32 {
        self.name.bytes().fold(0x12345678u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32))
    }

    /// **Sample `i`** at `sample_rate`, alone: what `generate_signal`
    /// stores there. Noise jumps its generator ahead `i + 1` steps
    /// (`lcg_advance`), so a sample costs no more than its index's bits.
    pub fn sample(&self, i: u64, sample_rate: f64) -> f32 {
        let t = i as f64 / sample_rate;
        let phase = t * self.frequency + self.phase;
        let wave = match self.waveform {
            // Sine: -1..1 -> 0..1
            WaveformType::Sine => ((phase * std::f64::consts::TAU).sin() + 1.0) * 0.5,
            WaveformType::Triangle => {
                let t_mod = phase - phase.floor();
                if t_mod < 0.5 {
                    t_mod * 2.0
                } else {
                    2.0 - t_mod * 2.0
                }
            }
            WaveformType::Sawtooth => phase - phase.floor(),
            WaveformType::Square => {
                if phase.fract() < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            WaveformType::Noise => {
                // A PCG-like generator, one step a sample.
                let state = lcg_advance(self.noise_seed(), i + 1, NOISE_MULT, NOISE_INC);
                let word = ((state >> ((state >> 28).wrapping_add(4))) ^ state).wrapping_mul(277803737);
                let result = (word >> 22) ^ word;
                (result as f64) / (u32::MAX as f64)
            }
        };
        wave as f32
    }

    /// Generate a Signal from this config.
    ///
    /// Pre-computes the entire waveform at the given sample rate and duration.
    /// Output range: 0.0 to 1.0
    pub fn generate_signal(&self, duration: f64, sample_rate: f64) -> Signal {
        let num_samples = (duration * sample_rate).ceil() as u64;
        let data = (0..num_samples).map(|i| self.sample(i, sample_rate)).collect();
        Signal::new(self.name.clone(), sample_rate, SignalType::Continuous, data)
    }

    /// **The value at `time`** of an animation `duration` long, as
    /// `generate_signal(duration, SAMPLE_RATE).value_at(time)` reads it --
    /// computed from the two samples about `time`, nothing rendered. What a
    /// waveform track plays (docs/archive/projects/signals-in-tracks.md). None
    /// where the animation is too short to have a sample.
    pub fn value_at(&self, time: f64, duration: f64) -> Option<f32> {
        let n = (duration * SAMPLE_RATE).ceil() as u64;
        if n == 0 {
            return None;
        }
        // As `Signal::value_at` reads a continuous signal.
        let pos = time * SAMPLE_RATE;
        let i0 = pos.floor() as u64;
        if i0 >= n {
            return Some(self.sample(n - 1, SAMPLE_RATE));
        }
        if i0 + 1 >= n {
            return Some(self.sample(i0, SAMPLE_RATE));
        }
        let t = pos.fract() as f32;
        let (v0, v1) = (self.sample(i0, SAMPLE_RATE), self.sample(i0 + 1, SAMPLE_RATE));
        Some(v0 + (v1 - v0) * t)
    }
}

const NOISE_MULT: u32 = 747796405;
const NOISE_INC: u32 = 2891336453;

/// A 32-bit LCG `x -> x * mult + inc` advanced `delta` steps, in steps of
/// powers of two (Brown, "Random number generation with arbitrary
/// strides", 1994; PCG's `advance`).
fn lcg_advance(state: u32, mut delta: u64, mult: u32, inc: u32) -> u32 {
    let (mut acc_mult, mut acc_plus) = (1u32, 0u32);
    let (mut cur_mult, mut cur_plus) = (mult, inc);
    while delta > 0 {
        if delta & 1 == 1 {
            acc_mult = acc_mult.wrapping_mul(cur_mult);
            acc_plus = acc_plus.wrapping_mul(cur_mult).wrapping_add(cur_plus);
        }
        cur_plus = cur_mult.wrapping_add(1).wrapping_mul(cur_plus);
        cur_mult = cur_mult.wrapping_mul(cur_mult);
        delta >>= 1;
    }
    acc_mult.wrapping_mul(state).wrapping_add(acc_plus)
}

impl Default for GeneratorConfig {
    fn default() -> Self {
        Self::new("generator_1".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sine_generator() {
        let config = GeneratorConfig {
            name: "test_sine".to_string(),
            waveform: WaveformType::Sine,
            frequency: 1.0,
            phase: 0.0,
        };
        let signal = config.generate_signal(1.0, 100.0);
        assert_eq!(signal.data.len(), 100);
        // At t=0 phase=0: sin(0)=0, mapped to 0.5
        assert!((signal.data[0] - 0.5).abs() < 0.01);
        // All values in 0..1 range
        for &v in &signal.data {
            assert!(v >= 0.0 && v <= 1.0, "Value {} out of range", v);
        }
    }

    #[test]
    fn test_sawtooth_generator() {
        let config = GeneratorConfig {
            name: "test_saw".to_string(),
            waveform: WaveformType::Sawtooth,
            frequency: 1.0,
            phase: 0.0,
        };
        let signal = config.generate_signal(1.0, 100.0);
        assert_eq!(signal.data.len(), 100);
        // At t=0: 0.0
        assert!((signal.data[0] - 0.0).abs() < 0.02);
        // Values should ramp up
        assert!(signal.data[50] > signal.data[10]);
    }

    /// **A waveform read directly is the waveform rendered**: every kind,
    /// at sample instants, between them, past the end and before the
    /// start, as `generate_signal(..).value_at(..)` reads it.
    #[test]
    fn a_waveform_read_directly_is_the_rendered_one() {
        for waveform in WaveformType::ALL {
            let g = GeneratorConfig { name: "gen_1".to_string(), waveform: *waveform, frequency: 1.7, phase: 0.3 };
            for duration in [2.0, 3.333] {
                let rendered = g.generate_signal(duration, SAMPLE_RATE);
                for k in -3..800 {
                    let t = k as f64 * 0.00737;
                    assert_eq!(g.value_at(t, duration), rendered.value_at(t), "{waveform:?} at {t} of {duration}");
                }
            }
        }
        let g = GeneratorConfig::new("x".into());
        assert_eq!(g.value_at(0.5, 0.0), None, "no samples, no value");
    }

    #[test]
    fn test_noise_generator() {
        let config = GeneratorConfig {
            name: "test_noise".to_string(),
            waveform: WaveformType::Noise,
            frequency: 1.0,
            phase: 0.0,
        };
        let signal = config.generate_signal(1.0, 100.0);
        assert_eq!(signal.data.len(), 100);
        // All values in 0..1 range
        for &v in &signal.data {
            assert!(v >= 0.0 && v <= 1.0, "Noise value {} out of range", v);
        }
        // Noise should have variation (not all same value)
        let min = signal.data.iter().cloned().fold(f32::INFINITY, f32::min);
        let max = signal.data.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        assert!(max - min > 0.1, "Noise should have variation");
    }
}
