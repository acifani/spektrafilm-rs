//! Difference metrics between a reference image and a candidate image.
//!
//! Two comparison modes exist:
//!
//! * [`CompareMode::Pixel`] compares repeatable effects channel by channel. It
//!   reports the largest f64 difference, the mean absolute difference, the
//!   largest 8-bit and 16-bit steps, the share of matching 8-bit values, and
//!   where the largest differences are.
//! * [`CompareMode::Statistical`] compares the distribution of random effects.
//!   It reports the mean, standard deviation, and p01/p50/p99 of every channel
//!   in 8-bit units. The pass/fail limit uses only the mean and standard
//!   deviation deltas; quantiles are reported as diagnostics because their
//!   sampling error at these sizes is larger than the effects being checked.
//!
//! The limits are not derived from an iid standard error. Grain is blurred by
//! 0.65 px, so neighboring pixels are correlated and the iid standard error
//! understates the mean variation: at 16384 samples per channel and sigma 20
//! 8-bit units the iid error would be about 0.16, while the measured
//! seed-to-seed mean variation is about 0.39. The per-case limits in `case.rs`
//! are therefore measured from real engine renders over independent seeds
//! (reported by `tests/seed_limits.rs`). Quantiles are reported as diagnostics
//! because their sampling error is larger than the effects being checked.
//!
//! Non-finite values always fail in both modes. Images of different sizes
//! return an error instead of panicking.

use serde::{Deserialize, Serialize};

/// Largest difference, in 16-bit levels, between a 16-bit export and its f64
/// reference.
pub const MAX_16BIT_STEP: u16 = 1;

/// How a case is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareMode {
    Pixel,
    Statistical,
}

impl CompareMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pixel => "pixel",
            Self::Statistical => "statistical",
        }
    }
}

/// A location in an RGB image. `channel` is 0 for red, 1 for green, 2 for blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PixelLocation {
    pub x: u32,
    pub y: u32,
    pub channel: usize,
}

impl std::fmt::Display for PixelLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.channel)
    }
}

/// A borrowed, validated RGB image.
#[derive(Debug, Clone, Copy)]
pub struct ImageView<'a> {
    width: u32,
    height: u32,
    data: &'a [f64],
}

impl<'a> ImageView<'a> {
    pub fn new(width: u32, height: u32, data: &'a [f64]) -> Result<Self, CompareError> {
        let expected = (width as usize) * (height as usize) * 3;
        if data.len() != expected {
            return Err(CompareError::InvalidBuffer {
                role: "image",
                width,
                height,
                found: data.len(),
                expected,
            });
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    pub fn width(self) -> u32 {
        self.width
    }

    pub fn height(self) -> u32 {
        self.height
    }

    pub fn data(self) -> &'a [f64] {
        self.data
    }
}

/// Errors that stop a comparison before metrics can be produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareError {
    SizeMismatch {
        reference_width: u32,
        reference_height: u32,
        candidate_width: u32,
        candidate_height: u32,
    },
    InvalidBuffer {
        role: &'static str,
        width: u32,
        height: u32,
        found: usize,
        expected: usize,
    },
}

impl std::fmt::Display for CompareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SizeMismatch {
                reference_width,
                reference_height,
                candidate_width,
                candidate_height,
            } => write!(
                f,
                "image sizes differ: reference {reference_width}x{reference_height}, \
                 candidate {candidate_width}x{candidate_height}"
            ),
            Self::InvalidBuffer {
                role,
                width,
                height,
                found,
                expected,
            } => write!(
                f,
                "{role} buffer has {found} f64 values, expected {expected} for {width}x{height} RGB"
            ),
        }
    }
}

impl std::error::Error for CompareError {}

/// Number and first location of non-finite values.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NonFiniteSummary {
    pub count: usize,
    pub first: Option<PixelLocation>,
}

impl NonFiniteSummary {
    fn empty() -> Self {
        Self {
            count: 0,
            first: None,
        }
    }
}

/// Pixel-mode metrics.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PixelMetrics {
    /// Largest absolute difference between finite f64 channel values.
    pub max_abs_diff: f64,
    /// Mean absolute difference over finite channel pairs.
    pub mean_abs_diff: f64,
    /// Largest difference between 8-bit quantized channel values.
    pub max_8bit_step: u8,
    /// Largest difference between 16-bit quantized channel values.
    pub max_16bit_step: u16,
    /// Share of finite channel pairs with equal 8-bit values.
    pub matching_share: f64,
}

/// Result of a pixel comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PixelReport {
    pub width: u32,
    pub height: u32,
    pub metrics: PixelMetrics,
    /// Location of `metrics.max_abs_diff`. Ties keep the first row-major value.
    pub max_location: Option<PixelLocation>,
    /// Location of `metrics.max_8bit_step`. Ties keep the first row-major value.
    pub max_8bit_step_location: Option<PixelLocation>,
    /// Location of `metrics.max_16bit_step`. Ties keep the first row-major value.
    pub max_16bit_step_location: Option<PixelLocation>,
    pub reference_non_finite: NonFiniteSummary,
    pub candidate_non_finite: NonFiniteSummary,
    pub max_8bit_step_allowed: u8,
    pub max_16bit_step_allowed: u16,
    pub passed: bool,
}

impl PixelReport {
    /// Human-readable reasons for a failed comparison. Empty when it passed.
    pub fn failure_reasons(&self) -> Vec<String> {
        let mut reasons = Vec::new();
        if self.reference_non_finite.count > 0 {
            reasons.push(match self.reference_non_finite.first {
                Some(location) => format!(
                    "reference has {} non-finite value(s), first at {location}",
                    self.reference_non_finite.count
                ),
                None => format!(
                    "reference has {} non-finite value(s)",
                    self.reference_non_finite.count
                ),
            });
        }
        if self.candidate_non_finite.count > 0 {
            reasons.push(match self.candidate_non_finite.first {
                Some(location) => format!(
                    "candidate has {} non-finite value(s), first at {location}",
                    self.candidate_non_finite.count
                ),
                None => format!(
                    "candidate has {} non-finite value(s)",
                    self.candidate_non_finite.count
                ),
            });
        }
        if self.metrics.max_8bit_step > self.max_8bit_step_allowed {
            let location = self
                .max_8bit_step_location
                .map(|l| format!(" at {l}"))
                .unwrap_or_default();
            reasons.push(format!(
                "8-bit step {}{location} exceeds allowed {}",
                self.metrics.max_8bit_step, self.max_8bit_step_allowed
            ));
        }
        if self.metrics.max_16bit_step > self.max_16bit_step_allowed {
            let location = self
                .max_16bit_step_location
                .map(|l| format!(" at {l}"))
                .unwrap_or_default();
            reasons.push(format!(
                "16-bit step {}{location} exceeds allowed {}",
                self.metrics.max_16bit_step, self.max_16bit_step_allowed
            ));
        }
        reasons
    }
}

/// Per-channel statistics in 8-bit units.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChannelStats {
    pub mean: f64,
    pub std: f64,
    pub p01: f64,
    pub p50: f64,
    pub p99: f64,
}

impl ChannelStats {
    fn zero() -> Self {
        Self {
            mean: 0.0,
            std: 0.0,
            p01: 0.0,
            p50: 0.0,
            p99: 0.0,
        }
    }
}

/// Candidate minus reference for one channel, in 8-bit units.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChannelStatsDelta {
    pub mean: f64,
    pub std: f64,
    pub p01: f64,
    pub p50: f64,
    pub p99: f64,
}

impl ChannelStatsDelta {
    fn between(reference: ChannelStats, candidate: ChannelStats) -> Self {
        Self {
            mean: candidate.mean - reference.mean,
            std: candidate.std - reference.std,
            p01: candidate.p01 - reference.p01,
            p50: candidate.p50 - reference.p50,
            p99: candidate.p99 - reference.p99,
        }
    }
}

/// The statistic that produced the largest difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatMetric {
    Mean,
    Std,
    P01,
    P50,
    P99,
}

impl StatMetric {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mean => "mean",
            Self::Std => "std",
            Self::P01 => "p01",
            Self::P50 => "p50",
            Self::P99 => "p99",
        }
    }
}

/// Location of the largest statistical difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StatLocation {
    pub channel: usize,
    pub metric: StatMetric,
}

/// Result of a statistical comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatisticalReport {
    pub width: u32,
    pub height: u32,
    pub reference: [ChannelStats; 3],
    pub candidate: [ChannelStats; 3],
    pub delta: [ChannelStatsDelta; 3],
    /// Largest absolute mean delta across channels.
    pub max_mean_delta: f64,
    /// Largest absolute standard-deviation delta across channels.
    pub max_std_delta: f64,
    /// Larger of `max_mean_delta` and `max_std_delta`.
    pub max_abs_delta: f64,
    /// Channel and limiting metric that produced `max_abs_delta`.
    pub worst: Option<StatLocation>,
    pub mean_tolerance: f64,
    pub std_tolerance: f64,
    pub reference_non_finite: NonFiniteSummary,
    pub candidate_non_finite: NonFiniteSummary,
    pub passed: bool,
}

impl StatisticalReport {
    /// Human-readable reasons for a failed comparison. Empty when it passed.
    pub fn failure_reasons(&self) -> Vec<String> {
        let mut reasons = Vec::new();
        if self.reference_non_finite.count > 0 {
            reasons.push(match self.reference_non_finite.first {
                Some(location) => format!(
                    "reference has {} non-finite value(s), first at {location}",
                    self.reference_non_finite.count
                ),
                None => format!(
                    "reference has {} non-finite value(s)",
                    self.reference_non_finite.count
                ),
            });
        }
        if self.candidate_non_finite.count > 0 {
            reasons.push(match self.candidate_non_finite.first {
                Some(location) => format!(
                    "candidate has {} non-finite value(s), first at {location}",
                    self.candidate_non_finite.count
                ),
                None => format!(
                    "candidate has {} non-finite value(s)",
                    self.candidate_non_finite.count
                ),
            });
        }
        for (channel, delta) in self.delta.iter().enumerate() {
            if delta.mean.abs() > self.mean_tolerance {
                reasons.push(format!(
                    "channel {channel} mean delta {:+.6} exceeds mean tolerance {:.6}",
                    delta.mean, self.mean_tolerance
                ));
            }
            if delta.std.abs() > self.std_tolerance {
                reasons.push(format!(
                    "channel {channel} std delta {:+.6} exceeds std tolerance {:.6}",
                    delta.std, self.std_tolerance
                ));
            }
        }
        reasons
    }
}

/// Compare two images channel by channel.
///
/// Passes when there are no non-finite values and the largest 8-bit and 16-bit
/// steps are within their limits.
pub fn compare_pixels(
    reference: ImageView<'_>,
    candidate: ImageView<'_>,
    max_8bit_step_allowed: u8,
    max_16bit_step_allowed: u16,
) -> Result<PixelReport, CompareError> {
    check_same_size(reference, candidate)?;

    let width = reference.width;
    let height = reference.height;
    let mut reference_non_finite = NonFiniteSummary::empty();
    let mut candidate_non_finite = NonFiniteSummary::empty();
    let mut finite_pairs = 0usize;
    let mut matching = 0usize;
    let mut sum_abs_diff = 0.0f64;
    let mut max_abs_diff = 0.0f64;
    let mut max_location = None;
    let mut max_8bit_step = 0u8;
    let mut max_8bit_step_location = None;
    let mut max_16bit_step = 0u16;
    let mut max_16bit_step_location = None;

    for index in 0..reference.data.len() {
        let reference_value = reference.data[index];
        let candidate_value = candidate.data[index];
        let location = location_for(index, width);

        if !reference_value.is_finite() {
            reference_non_finite.count += 1;
            if reference_non_finite.first.is_none() {
                reference_non_finite.first = Some(location);
            }
        }
        if !candidate_value.is_finite() {
            candidate_non_finite.count += 1;
            if candidate_non_finite.first.is_none() {
                candidate_non_finite.first = Some(location);
            }
        }
        if !reference_value.is_finite() || !candidate_value.is_finite() {
            continue;
        }

        finite_pairs += 1;
        let abs_diff = (candidate_value - reference_value).abs();
        sum_abs_diff += abs_diff;
        if abs_diff > max_abs_diff {
            max_abs_diff = abs_diff;
            max_location = Some(location);
        }

        let reference_8bit = quantize_8bit(reference_value);
        let candidate_8bit = quantize_8bit(candidate_value);
        let step = reference_8bit.abs_diff(candidate_8bit);
        if step > max_8bit_step {
            max_8bit_step = step;
            max_8bit_step_location = Some(location);
        }
        if step == 0 {
            matching += 1;
        }

        let step = quantize_16bit(reference_value).abs_diff(quantize_16bit(candidate_value));
        if step > max_16bit_step {
            max_16bit_step = step;
            max_16bit_step_location = Some(location);
        }
    }

    let metrics = PixelMetrics {
        max_abs_diff,
        mean_abs_diff: if finite_pairs == 0 {
            0.0
        } else {
            sum_abs_diff / finite_pairs as f64
        },
        max_8bit_step,
        max_16bit_step,
        matching_share: if finite_pairs == 0 {
            0.0
        } else {
            matching as f64 / finite_pairs as f64
        },
    };
    let passed = reference_non_finite.count == 0
        && candidate_non_finite.count == 0
        && metrics.max_8bit_step <= max_8bit_step_allowed
        && metrics.max_16bit_step <= max_16bit_step_allowed;

    Ok(PixelReport {
        width,
        height,
        metrics,
        max_location,
        max_8bit_step_location,
        max_16bit_step_location,
        reference_non_finite,
        candidate_non_finite,
        max_8bit_step_allowed,
        max_16bit_step_allowed,
        passed,
    })
}

/// Compare the distribution of two images channel by channel.
///
/// Values are scaled to 8-bit units (`value * 255`), then mean, population
/// standard deviation, and p01/p50/p99 are computed per channel.
///
/// The pass/fail limits apply separately to the mean and standard-deviation
/// deltas. They are per-case values measured from real engine renders with
/// independent seeds, not iid standard errors: grain is blurred by 0.65 px, so
/// pixels are correlated and the iid error understates the measured mean
/// variation (about 0.39 units at 16384 samples per channel and sigma 20).
/// Quantiles are reported but are not part of the limits; their sampling error
/// is larger than the effects being checked.
pub fn compare_statistics(
    reference: ImageView<'_>,
    candidate: ImageView<'_>,
    mean_tolerance: f64,
    std_tolerance: f64,
) -> Result<StatisticalReport, CompareError> {
    check_same_size(reference, candidate)?;

    let width = reference.width;
    let height = reference.height;
    let mut reference_values: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut candidate_values: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut reference_non_finite = NonFiniteSummary::empty();
    let mut candidate_non_finite = NonFiniteSummary::empty();

    for index in 0..reference.data.len() {
        let reference_value = reference.data[index];
        let candidate_value = candidate.data[index];
        let location = location_for(index, width);

        if !reference_value.is_finite() {
            reference_non_finite.count += 1;
            if reference_non_finite.first.is_none() {
                reference_non_finite.first = Some(location);
            }
        } else {
            reference_values[location.channel].push(reference_value * 255.0);
        }
        if !candidate_value.is_finite() {
            candidate_non_finite.count += 1;
            if candidate_non_finite.first.is_none() {
                candidate_non_finite.first = Some(location);
            }
        } else {
            candidate_values[location.channel].push(candidate_value * 255.0);
        }
    }

    let reference_stats = [
        channel_stats(&mut reference_values[0]),
        channel_stats(&mut reference_values[1]),
        channel_stats(&mut reference_values[2]),
    ];
    let candidate_stats = [
        channel_stats(&mut candidate_values[0]),
        channel_stats(&mut candidate_values[1]),
        channel_stats(&mut candidate_values[2]),
    ];
    let delta = [
        ChannelStatsDelta::between(reference_stats[0], candidate_stats[0]),
        ChannelStatsDelta::between(reference_stats[1], candidate_stats[1]),
        ChannelStatsDelta::between(reference_stats[2], candidate_stats[2]),
    ];

    let mut max_mean_delta = 0.0f64;
    let mut max_std_delta = 0.0f64;
    let mut max_abs_delta = 0.0f64;
    let mut worst = None;
    for (channel, channel_delta) in delta.iter().enumerate() {
        for (metric, abs_delta) in [
            (StatMetric::Mean, channel_delta.mean.abs()),
            (StatMetric::Std, channel_delta.std.abs()),
        ] {
            if metric == StatMetric::Mean {
                max_mean_delta = max_mean_delta.max(abs_delta);
            } else {
                max_std_delta = max_std_delta.max(abs_delta);
            }
            if abs_delta > max_abs_delta {
                max_abs_delta = abs_delta;
                worst = Some(StatLocation { channel, metric });
            }
        }
    }

    let passed = reference_non_finite.count == 0
        && candidate_non_finite.count == 0
        && max_mean_delta <= mean_tolerance
        && max_std_delta <= std_tolerance;

    Ok(StatisticalReport {
        width,
        height,
        reference: reference_stats,
        candidate: candidate_stats,
        delta,
        max_mean_delta,
        max_std_delta,
        max_abs_delta,
        worst,
        mean_tolerance,
        std_tolerance,
        reference_non_finite,
        candidate_non_finite,
        passed,
    })
}

fn check_same_size(reference: ImageView<'_>, candidate: ImageView<'_>) -> Result<(), CompareError> {
    if reference.width != candidate.width || reference.height != candidate.height {
        return Err(CompareError::SizeMismatch {
            reference_width: reference.width,
            reference_height: reference.height,
            candidate_width: candidate.width,
            candidate_height: candidate.height,
        });
    }
    Ok(())
}

fn location_for(index: usize, width: u32) -> PixelLocation {
    let pixel = index / 3;
    PixelLocation {
        x: (pixel % width as usize) as u32,
        y: (pixel / width as usize) as u32,
        channel: index % 3,
    }
}

fn quantize_8bit(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8
}

/// The rounding of the native 16-bit TIFF export.
fn quantize_16bit(value: f64) -> u16 {
    (value.clamp(0.0, 1.0) * 65535.0).round_ties_even() as u16
}

fn channel_stats(values: &mut [f64]) -> ChannelStats {
    if values.is_empty() {
        return ChannelStats::zero();
    }
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| {
            let diff = value - mean;
            diff * diff
        })
        .sum::<f64>()
        / count;
    values.sort_by(f64::total_cmp);
    ChannelStats {
        mean,
        std: variance.sqrt(),
        p01: percentile(values, 0.01),
        p50: percentile(values, 0.50),
        p99: percentile(values, 0.99),
    }
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = fraction * (sorted.len() - 1) as f64;
    let low = rank.floor() as usize;
    let high = rank.ceil() as usize;
    if low == high {
        return sorted[low];
    }
    let weight = rank - low as f64;
    sorted[low] * (1.0 - weight) + sorted[high] * weight
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, value: f64) -> Vec<f64> {
        vec![value; (width as usize) * (height as usize) * 3]
    }

    fn view<'a>(width: u32, height: u32, data: &'a [f64]) -> ImageView<'a> {
        ImageView::new(width, height, data).expect("valid image buffer")
    }

    struct Lcg(u64);

    impl Lcg {
        fn new(seed: u64) -> Self {
            Self(seed)
        }

        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0
        }

        fn uniform(&mut self) -> f64 {
            ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        }

        fn normal(&mut self) -> f64 {
            let u1 = self.uniform();
            let u2 = self.uniform();
            (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
        }
    }

    /// 16384 values per channel with natural sample mean and standard
    /// deviation around the requested targets.
    fn natural_noise_image(seed: u64, mean: f64, std_dev: f64) -> Vec<f64> {
        const SIDE: usize = 128;
        const COUNT: usize = SIDE * SIDE;
        let mut data = vec![0.0; COUNT * 3];
        for channel in 0..3 {
            let mut rng =
                Lcg::new(seed ^ (0x9e37_79b9_7f4a_7c15u64.wrapping_mul(channel as u64 + 1)));
            for index in 0..COUNT {
                data[index * 3 + channel] = mean + std_dev * rng.normal();
            }
        }
        data
    }

    /// 16384 values per channel, standardized to an exact mean and standard
    /// deviation so only sampling differences remain.
    fn normalized_noise_image(seed: u64, mean: f64, std_dev: f64) -> Vec<f64> {
        const SIDE: usize = 128;
        const COUNT: usize = SIDE * SIDE;
        let mut data = vec![0.0; COUNT * 3];
        for channel in 0..3 {
            let mut rng =
                Lcg::new(seed ^ (0x9e37_79b9_7f4a_7c15u64.wrapping_mul(channel as u64 + 1)));
            let mut values = Vec::with_capacity(COUNT);
            for _ in 0..COUNT {
                values.push(rng.normal());
            }
            let sample_mean = values.iter().sum::<f64>() / COUNT as f64;
            let variance = values
                .iter()
                .map(|value| {
                    let diff = value - sample_mean;
                    diff * diff
                })
                .sum::<f64>()
                / COUNT as f64;
            let sample_std = variance.sqrt();
            for (index, value) in values.iter().enumerate() {
                data[index * 3 + channel] = mean + (value - sample_mean) / sample_std * std_dev;
            }
        }
        data
    }

    #[test]
    fn independent_noise_samples_pass_when_quantiles_move() {
        let reference = natural_noise_image(11, 0.5, 20.0 / 255.0);
        let candidate = natural_noise_image(29, 0.5, 20.0 / 255.0);
        let report = compare_statistics(
            view(128, 128, &reference),
            view(128, 128, &candidate),
            1.0,
            1.0,
        )
        .expect("same size");

        let max_mean_delta = report
            .delta
            .iter()
            .map(|delta| delta.mean.abs())
            .fold(0.0, f64::max);
        let max_std_delta = report
            .delta
            .iter()
            .map(|delta| delta.std.abs())
            .fold(0.0, f64::max);
        let max_quantile_delta = report
            .delta
            .iter()
            .flat_map(|delta| [delta.p01.abs(), delta.p50.abs(), delta.p99.abs()])
            .fold(0.0, f64::max);
        println!(
            "independent samples: max mean delta={max_mean_delta:.6}, max std delta={max_std_delta:.6}, max quantile delta={max_quantile_delta:.6}, max_abs_delta={:.6}",
            report.max_abs_delta
        );

        assert!(report.passed);
        assert!(report.max_abs_delta > 0.0);
        assert!(report.max_abs_delta <= 1.0);
        assert!(
            max_quantile_delta > 1.0,
            "expected diagnostic quantile movement, got {max_quantile_delta}"
        );
        assert!(report.failure_reasons().is_empty());
    }

    #[test]
    fn two_unit_spread_change_fails_while_the_mean_stays_within_tolerance() {
        // Same underlying normals, scaled to different standard deviations.
        let reference = natural_noise_image(41, 0.5, 20.0 / 255.0);
        let candidate = natural_noise_image(41, 0.5, 22.0 / 255.0);
        let report = compare_statistics(
            view(128, 128, &reference),
            view(128, 128, &candidate),
            1.0,
            1.0,
        )
        .expect("same size");

        let max_mean_delta = report
            .delta
            .iter()
            .map(|delta| delta.mean.abs())
            .fold(0.0, f64::max);
        let max_std_delta = report
            .delta
            .iter()
            .map(|delta| delta.std.abs())
            .fold(0.0, f64::max);
        println!(
            "spread change: max mean delta={max_mean_delta:.6}, max std delta={max_std_delta:.6}"
        );

        assert!(!report.passed);
        assert!(max_mean_delta <= 1.0);
        assert!(
            (1.8..=2.2).contains(&max_std_delta),
            "expected about 2 units of std change, got {max_std_delta}"
        );
        assert_eq!(
            report.worst.map(|worst| worst.metric),
            Some(StatMetric::Std)
        );
    }

    #[test]
    fn constant_and_noisy_images_with_the_same_mean_fail_on_std() {
        let reference = image(128, 128, 0.5);
        let candidate = normalized_noise_image(37, 0.5, 20.0 / 255.0);
        let report = compare_statistics(
            view(128, 128, &reference),
            view(128, 128, &candidate),
            1.0,
            1.0,
        )
        .expect("same size");

        assert!(!report.passed);
        assert!(report.delta[0].mean.abs() < 1e-12);
        assert!((report.delta[0].std - 20.0).abs() < 1e-9);
        assert_eq!(
            report.worst,
            Some(StatLocation {
                channel: 0,
                metric: StatMetric::Std
            })
        );
    }

    #[test]
    fn exact_match_passes_with_zero_metrics() {
        let reference = image(4, 3, 0.42);
        let candidate = reference.clone();
        let report = compare_pixels(view(4, 3, &reference), view(4, 3, &candidate), 0, u16::MAX)
            .expect("same size");

        assert!(report.passed);
        assert_eq!(report.metrics.max_abs_diff, 0.0);
        assert_eq!(report.metrics.mean_abs_diff, 0.0);
        assert_eq!(report.metrics.max_8bit_step, 0);
        assert_eq!(report.metrics.matching_share, 1.0);
        assert!(report.max_location.is_none());
        assert!(report.max_8bit_step_location.is_none());
        assert!(report.failure_reasons().is_empty());
    }

    #[test]
    fn one_channel_change_fails_with_its_location() {
        let reference = image(4, 2, 0.25);
        let mut candidate = reference.clone();
        let index = (4 + 2) * 3; // x = 2, y = 1, channel = 0
        candidate[index] = 0.26;
        let report = compare_pixels(view(4, 2, &reference), view(4, 2, &candidate), 0, u16::MAX)
            .expect("same size");

        assert!(!report.passed);
        assert_eq!(
            report.max_location,
            Some(PixelLocation {
                x: 2,
                y: 1,
                channel: 0
            })
        );
        assert!((report.metrics.max_abs_diff - 0.01).abs() < 1e-12);
        assert_eq!(report.metrics.max_8bit_step, 2);
        assert_eq!(report.metrics.matching_share, 23.0 / 24.0);
        let reasons = report.failure_reasons();
        assert!(reasons.iter().any(|reason| reason.contains("(2, 1, 0)")));
        assert!(
            reasons
                .iter()
                .any(|reason| reason.contains("exceeds allowed 0"))
        );
    }

    #[test]
    fn known_metrics_are_reported() {
        let reference = vec![0.0, 0.5, 1.0, 0.25, 0.75, 0.125];
        let candidate = vec![0.0, 0.5, 1.0, 0.25, 0.75, 0.375];
        let report = compare_pixels(view(2, 1, &reference), view(2, 1, &candidate), 0, u16::MAX)
            .expect("same size");

        assert_eq!(
            report.max_location,
            Some(PixelLocation {
                x: 1,
                y: 0,
                channel: 2
            })
        );
        assert!((report.metrics.max_abs_diff - 0.25).abs() < 1e-12);
        assert!((report.metrics.mean_abs_diff - 0.25 / 6.0).abs() < 1e-12);
        assert_eq!(report.metrics.max_8bit_step, 64); // 255 - 191
        assert!((report.metrics.matching_share - 5.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn sub_step_difference_keeps_every_value_matching() {
        let reference = image(1, 1, 0.5);
        let candidate = image(1, 1, 0.5 + 0.0005);
        let report = compare_pixels(view(1, 1, &reference), view(1, 1, &candidate), 0, u16::MAX)
            .expect("same size");

        assert!(report.passed);
        assert!(report.metrics.max_abs_diff > 0.0);
        assert_eq!(report.metrics.max_8bit_step, 0);
        assert_eq!(report.metrics.matching_share, 1.0);
    }

    #[test]
    fn two_16bit_levels_fail_when_8bit_values_match() {
        let reference = image(1, 1, 1000.0 / 65535.0);
        let compare = |level: f64| {
            let candidate = image(1, 1, level / 65535.0);
            compare_pixels(
                view(1, 1, &reference),
                view(1, 1, &candidate),
                0,
                MAX_16BIT_STEP,
            )
            .expect("same size")
        };

        let one = compare(1001.0);
        assert_eq!(one.metrics.max_16bit_step, 1);
        assert!(one.passed);

        let two = compare(1002.0);
        assert_eq!(two.metrics.max_8bit_step, 0);
        assert_eq!(two.metrics.max_16bit_step, 2);
        assert!(!two.passed);
        assert_eq!(
            two.failure_reasons(),
            ["16-bit step 2 at (0, 0, 0) exceeds allowed 1"]
        );
    }

    #[test]
    fn sixteen_bit_quantization_matches_the_tiff_export() {
        assert_eq!(quantize_16bit(0.5), 32768); // 32767.5 rounds to even
        assert_eq!(quantize_16bit(32766.5 / 65535.0), 32766);
        assert_eq!(quantize_16bit(-1.0), 0);
        assert_eq!(quantize_16bit(2.0), 65535);
    }

    #[test]
    fn allowed_step_is_inclusive() {
        let reference = image(1, 1, 0.25);
        let candidate = image(1, 1, 0.26); // two 8-bit steps
        let failing = compare_pixels(view(1, 1, &reference), view(1, 1, &candidate), 1, u16::MAX)
            .expect("same size");
        assert!(!failing.passed);

        let passing = compare_pixels(view(1, 1, &reference), view(1, 1, &candidate), 2, u16::MAX)
            .expect("same size");
        assert!(passing.passed);
    }

    #[test]
    fn non_finite_reference_value_fails_and_reports_location() {
        let mut reference = image(2, 1, 0.5);
        reference[1] = f64::NAN;
        let candidate = image(2, 1, 0.5);
        let report = compare_pixels(
            view(2, 1, &reference),
            view(2, 1, &candidate),
            255,
            u16::MAX,
        )
        .expect("same size");

        assert!(!report.passed);
        assert_eq!(report.reference_non_finite.count, 1);
        assert_eq!(
            report.reference_non_finite.first,
            Some(PixelLocation {
                x: 0,
                y: 0,
                channel: 1
            })
        );
        assert!(report.failure_reasons()[0].contains("non-finite"));
    }

    #[test]
    fn non_finite_candidate_value_fails_even_when_step_is_allowed() {
        let reference = image(2, 1, 0.5);
        let mut candidate = reference.clone();
        candidate[5] = f64::INFINITY;
        let report = compare_pixels(
            view(2, 1, &reference),
            view(2, 1, &candidate),
            255,
            u16::MAX,
        )
        .expect("same size");

        assert!(!report.passed);
        assert_eq!(report.candidate_non_finite.count, 1);
        assert_eq!(
            report.candidate_non_finite.first,
            Some(PixelLocation {
                x: 1,
                y: 0,
                channel: 2
            })
        );
    }

    #[test]
    fn different_sizes_return_an_error() {
        let reference = image(2, 1, 0.5);
        let candidate = image(1, 2, 0.5);
        let error = compare_pixels(view(2, 1, &reference), view(1, 2, &candidate), 0, u16::MAX)
            .expect_err("size mismatch");

        assert_eq!(
            error,
            CompareError::SizeMismatch {
                reference_width: 2,
                reference_height: 1,
                candidate_width: 1,
                candidate_height: 2,
            }
        );
        assert!(error.to_string().contains("2x1"));
        assert!(error.to_string().contains("1x2"));
    }

    #[test]
    fn invalid_buffer_is_rejected() {
        let data = vec![0.0; 5];
        let error = ImageView::new(2, 1, &data).expect_err("short buffer");
        assert!(matches!(
            error,
            CompareError::InvalidBuffer { found: 5, .. }
        ));
    }

    #[test]
    fn step_location_can_differ_from_max_difference_location() {
        let reference = vec![0.4, 0.5, 0.5, 127.1 / 255.0, 0.5, 0.5];
        let mut candidate = reference.clone();
        candidate[0] += 0.0019; // larger f64 difference, no 8-bit step
        candidate[3] += 0.0018; // smaller f64 difference, crosses an 8-bit boundary
        let report = compare_pixels(view(2, 1, &reference), view(2, 1, &candidate), 0, u16::MAX)
            .expect("same size");

        assert_eq!(report.metrics.max_8bit_step, 1);
        assert_eq!(
            report.max_8bit_step_location,
            Some(PixelLocation {
                x: 1,
                y: 0,
                channel: 0
            })
        );
        assert_eq!(
            report.max_location,
            Some(PixelLocation {
                x: 0,
                y: 0,
                channel: 0
            })
        );
        assert!(report.failure_reasons()[0].contains("(1, 0, 0)"));
    }

    #[test]
    fn quantization_rounds_ties_to_even() {
        assert_eq!(quantize_8bit(127.5 / 255.0), 128);
        assert_eq!(quantize_8bit(126.5 / 255.0), 126);
        assert_eq!(quantize_8bit(-1.0), 0);
        assert_eq!(quantize_8bit(2.0), 255);
    }

    #[test]
    fn identical_statistics_pass() {
        let reference = image(3, 2, 0.3);
        let candidate = reference.clone();
        let report = compare_statistics(view(3, 2, &reference), view(3, 2, &candidate), 1.0, 1.0)
            .expect("same size");

        assert!(report.passed);
        assert_eq!(report.max_abs_delta, 0.0);
        assert!(report.worst.is_none());
        assert!(report.failure_reasons().is_empty());
    }

    #[test]
    fn mean_shift_fails() {
        let reference = image(2, 1, 0.25);
        let candidate = image(2, 1, 0.25 + 2.0 / 255.0);
        let report = compare_statistics(view(2, 1, &reference), view(2, 1, &candidate), 1.0, 1.0)
            .expect("same size");

        assert!(!report.passed);
        let mean_delta = report.delta[0].mean;
        assert!((mean_delta - 2.0).abs() < 1e-12);
        assert_eq!(
            report.worst,
            Some(StatLocation {
                channel: 0,
                metric: StatMetric::Mean
            })
        );
        assert!(
            report
                .failure_reasons()
                .iter()
                .any(|reason| reason.contains("mean delta") && reason.contains("channel 0"))
        );
    }

    #[test]
    fn spread_shift_fails_on_std_without_a_mean_shift() {
        let mut reference = image(2, 1, 0.5);
        reference[0] = 0.25;
        reference[3] = 0.75;
        // Symmetric change keeps the mean at 0.5 but widens the spread.
        reference[0] = 0.1;
        reference[3] = 0.9;
        let candidate = image(2, 1, 0.5);
        let report = compare_statistics(view(2, 1, &reference), view(2, 1, &candidate), 1.0, 1.0)
            .expect("same size");

        assert!(!report.passed);
        assert!((report.delta[0].mean).abs() < 1e-12);
        assert!(report.delta[0].std.abs() > 1.0);
        assert_eq!(
            report.worst,
            Some(StatLocation {
                channel: 0,
                metric: StatMetric::Std
            })
        );
    }

    #[test]
    fn non_finite_statistics_fail() {
        let reference = image(2, 1, 0.5);
        let mut candidate = reference.clone();
        candidate[4] = f64::NAN;
        let report = compare_statistics(view(2, 1, &reference), view(2, 1, &candidate), 1.0, 1.0)
            .expect("same size");

        assert!(!report.passed);
        assert_eq!(report.candidate_non_finite.count, 1);
        assert_eq!(
            report.candidate_non_finite.first,
            Some(PixelLocation {
                x: 1,
                y: 0,
                channel: 1
            })
        );
        assert!(
            report
                .failure_reasons()
                .iter()
                .any(|reason| reason.contains("non-finite"))
        );
    }

    #[test]
    fn statistics_report_percentiles_in_8bit_units() {
        let mut values = vec![0.0, 25.5, 51.0, 76.5, 102.0];
        let stats = channel_stats(&mut values);
        assert!((stats.mean - 51.0).abs() < 1e-12);
        assert!((stats.p01 - 1.02).abs() < 1e-12);
        assert!((stats.p50 - 51.0).abs() < 1e-12);
        assert!((stats.p99 - 100.98).abs() < 1e-12);
    }

    #[test]
    fn statistical_sizes_must_match() {
        let reference = image(2, 1, 0.5);
        let candidate = image(1, 1, 0.5);
        let error = compare_statistics(view(2, 1, &reference), view(1, 1, &candidate), 1.0, 1.0)
            .expect_err("size mismatch");
        assert!(matches!(error, CompareError::SizeMismatch { .. }));
    }
}
