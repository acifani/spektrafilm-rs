//! Compare rendered cases with a saved reference set.
//!
//! A check reads and validates the manifest, verifies the blake3 hash of every
//! compared reference file, re-renders the selected cases with the native f64
//! CPU engine, and compares them in the mode each case declares. A photo-sized
//! case without a saved file is compared by the hash of its render. Every case in
//! the manifest must be known to this build: an unknown name means the
//! reference set is stale and the check fails.
//!
//! The report carries the pass/fail counts and the human-readable lines.
//! Printing lives with the report so the command stays a thin wrapper.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result, bail};
use spektrafilm_core::data_source::DataSource;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_math::precision::to_f64;

use crate::case::{self, CaseSpec};
use crate::compare::{self, ChannelStats, CompareMode, ImageView, PixelReport, StatisticalReport};
use crate::engine;
use crate::manifest::{Manifest, ManifestCase};
use crate::provenance;
use crate::refs_file;

/// Settings for one reference check.
#[derive(Debug, Clone, Copy)]
pub struct CheckOptions {
    /// Largest allowed 8-bit step in pixel comparisons.
    pub max_8bit_step: u8,
    /// Largest allowed 16-bit step in pixel comparisons. The platform allowance
    /// does not change it.
    pub max_16bit_step: u16,
    /// Override the per-case mean/std limits for every case.
    pub stat_tolerance: Option<f64>,
    /// Extra 8-bit steps allowed in pixel comparisons when the reference was
    /// generated on another platform.
    ///
    /// Floating-point results can differ between operating systems and CPU
    /// architectures, so a reference generated on one platform may differ by a
    /// few 8-bit steps on another. The allowance starts at 0 (byte-exact) and
    /// is raised only after the cause of a cross-platform difference is
    /// understood. It never relaxes the statistical limits: random effects vary
    /// by seed, not by platform, and the per-case limits already include that
    /// variation.
    pub platform_step_allowance: u8,
}

/// Provenance of the reference set, copied from its manifest for the report.
#[derive(Debug, Clone)]
pub struct ReferenceInfo {
    pub git_commit: String,
    pub git_dirty: bool,
    pub rustc: String,
    pub platform: String,
    pub build_profile: String,
    pub thread_count: usize,
    pub generated_at_utc: String,
}

/// Outcome for one case.
#[derive(Debug, Clone)]
pub struct CaseReport {
    pub name: String,
    pub mode: CompareMode,
    pub passed: bool,
    /// Comparison reasons shown after the metrics line.
    pub reasons: Vec<String>,
    pub pixel: Option<PixelReport>,
    pub statistical: Option<StatisticalReport>,
    /// A failure that stopped the case before metrics existed, such as a render
    /// error or a missing manifest entry.
    pub error: Option<String>,
    /// The manifest lists a case that this build does not know.
    pub unknown: bool,
}

impl CaseReport {
    fn error(name: String, mode: CompareMode, error: String) -> Self {
        Self {
            name,
            mode,
            passed: false,
            reasons: Vec::new(),
            pixel: None,
            statistical: None,
            error: Some(error),
            unknown: false,
        }
    }

    fn line(&self) -> String {
        if self.unknown {
            return format!("{}: FAIL reference case is not in this build", self.name);
        }
        if let Some(error) = &self.error {
            return format!("{}: FAIL {error}", self.name);
        }
        match self.mode {
            CompareMode::Pixel => match &self.pixel {
                Some(report) => self.pixel_line(report),
                None => self.plain_line(),
            },
            CompareMode::Statistical => match &self.statistical {
                Some(report) => self.statistical_line(report),
                None => self.plain_line(),
            },
        }
    }

    fn pixel_line(&self, report: &PixelReport) -> String {
        let metrics = &report.metrics;
        let location = report
            .max_location
            .map(|location| location.to_string())
            .unwrap_or_else(|| "none".to_string());
        let step_location = report
            .max_8bit_step_location
            .map(|location| location.to_string())
            .unwrap_or_else(|| "none".to_string());
        format!(
            "{}: {} pixel max_abs={:.9e} mean_abs={:.9e} max_8bit_step={} max_16bit_step={} matching={:.6} at={} step_at={}{}",
            self.name,
            status(self.passed),
            metrics.max_abs_diff,
            metrics.mean_abs_diff,
            metrics.max_8bit_step,
            metrics.max_16bit_step,
            metrics.matching_share,
            location,
            step_location,
            suffix(&self.reasons)
        )
    }

    fn statistical_line(&self, report: &StatisticalReport) -> String {
        let worst = report
            .worst
            .map(|worst| format!("channel {} {}", worst.channel, worst.metric.as_str()))
            .unwrap_or_else(|| "none".to_string());
        format!(
            "{}: {} statistical ref_mean={} cand_mean={} ref_std={} cand_std={} ref_p01={} cand_p01={} ref_p50={} cand_p50={} ref_p99={} cand_p99={} max_mean_delta={:.6} max_std_delta={:.6} mean_limit={:.6} std_limit={:.6} worst={}{}",
            self.name,
            status(self.passed),
            stats_values(report.reference, |stats| stats.mean),
            stats_values(report.candidate, |stats| stats.mean),
            stats_values(report.reference, |stats| stats.std),
            stats_values(report.candidate, |stats| stats.std),
            stats_values(report.reference, |stats| stats.p01),
            stats_values(report.candidate, |stats| stats.p01),
            stats_values(report.reference, |stats| stats.p50),
            stats_values(report.candidate, |stats| stats.p50),
            stats_values(report.reference, |stats| stats.p99),
            stats_values(report.candidate, |stats| stats.p99),
            report.max_mean_delta,
            report.max_std_delta,
            report.mean_tolerance,
            report.std_tolerance,
            worst,
            suffix(&self.reasons)
        )
    }

    /// A case without metrics passes only when its render was compared by hash.
    fn plain_line(&self) -> String {
        format!(
            "{}: {} {} {}{}",
            self.name,
            status(self.passed),
            self.mode.as_str(),
            if self.passed {
                "render matches the recorded hash"
            } else {
                "no comparison produced"
            },
            suffix(&self.reasons)
        )
    }
}

/// Result of a reference check.
#[derive(Debug, Clone)]
pub struct CheckReport {
    pub reference: ReferenceInfo,
    pub cases: Vec<CaseReport>,
    pub passed: usize,
    pub failed: usize,
    pub max_8bit_step: u8,
    pub max_16bit_step: u16,
    pub stat_limit_text: String,
}

impl CheckReport {
    /// True when every compared case passed.
    pub fn is_success(&self) -> bool {
        self.failed == 0
    }

    /// Summary line in the same form the command prints.
    pub fn summary(&self) -> String {
        format!(
            "summary: {} passed, {} failed (max 8-bit step {}, max 16-bit step {}, {})",
            self.passed, self.failed, self.max_8bit_step, self.max_16bit_step, self.stat_limit_text
        )
    }

    /// Print the reference provenance, every case line, and the summary.
    pub fn print(&self) {
        println!("{self}");
    }
}

impl std::fmt::Display for CheckReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "reference: commit {} (dirty: {}), rustc {}, platform {}, build {}, threads {}, generated {}",
            self.reference.git_commit,
            self.reference.git_dirty,
            self.reference.rustc,
            self.reference.platform,
            self.reference.build_profile,
            self.reference.thread_count,
            self.reference.generated_at_utc
        )?;
        for case in &self.cases {
            writeln!(f, "{}", case.line())?;
        }
        write!(f, "{}", self.summary())
    }
}

/// Compare `selected` cases against the reference set in `references`.
///
/// The manifest is read and validated first. A manifest case that this build
/// does not know fails the check, because the reference set has to be
/// regenerated. Pixel cases use `options.max_8bit_step`; when the manifest
/// platform differs from the current one, the larger of that and
/// `options.platform_step_allowance` applies.
///
/// Photo-sized files are read from `photo_dir` when it is given. Without it, a
/// photo-sized case that has no file in `references` is rendered and its
/// hash is compared with the recorded one.
pub fn check_reference_set<R: DataSource + ?Sized, D: DataSource + ?Sized>(
    references: &R,
    photo_dir: Option<&Path>,
    data: &D,
    selected: &[CaseSpec],
    options: CheckOptions,
) -> Result<CheckReport> {
    if let Some(tolerance) = options.stat_tolerance
        && (!tolerance.is_finite() || tolerance < 0.0)
    {
        bail!("--stat-tolerance must be a finite non-negative number, got {tolerance}");
    }
    let manifest = read_manifest(references)?;
    manifest.validate()?;

    let reference = ReferenceInfo {
        git_commit: manifest.git_commit.clone(),
        git_dirty: manifest.git_dirty,
        rustc: manifest.rustc.clone(),
        platform: manifest.platform.clone(),
        build_profile: manifest.build_profile.clone(),
        thread_count: manifest.thread_count,
        generated_at_utc: manifest.generated_at_utc.clone(),
    };
    let allowed_step = pixel_step_limit(&manifest.platform, options);

    let known: BTreeSet<&str> = case::all_cases().iter().map(|case| case.name).collect();
    let mut cases = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;

    for manifest_case in &manifest.cases {
        if !known.contains(manifest_case.name.as_str()) {
            failed += 1;
            cases.push(CaseReport {
                name: manifest_case.name.clone(),
                mode: manifest_case.mode,
                passed: false,
                reasons: Vec::new(),
                pixel: None,
                statistical: None,
                error: None,
                unknown: true,
            });
        }
    }

    for spec in selected {
        let case_report = check_one_case(
            spec,
            &manifest,
            references,
            photo_dir,
            data,
            &options,
            allowed_step,
        );
        if case_report.passed {
            passed += 1;
        } else {
            failed += 1;
        }
        cases.push(case_report);
    }

    let stat_limit_text = match options.stat_tolerance {
        Some(tolerance) => format!("mean/std override {tolerance}"),
        None => "per-case mean/std limits".to_string(),
    };
    Ok(CheckReport {
        reference,
        cases,
        passed,
        failed,
        max_8bit_step: options.max_8bit_step,
        max_16bit_step: options.max_16bit_step,
        stat_limit_text,
    })
}

/// Check an approved set that holds files for its small cases only.
///
/// The `.f64` files must be exactly those of the small cases. The rest is
/// checked by [`check_approved_cases`], with no 8-bit difference allowed.
pub fn check_approved_set(
    reference_dir: &Path,
    data_dir: &Path,
    expected: &[CaseSpec],
) -> Result<CheckReport> {
    let expected_files: BTreeSet<String> = expected
        .iter()
        .filter(|spec| spec.is_small())
        .map(CaseSpec::file_name)
        .collect();
    let mut files = BTreeSet::new();
    for entry in std::fs::read_dir(reference_dir)
        .with_context(|| format!("reading {}", reference_dir.display()))?
    {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.ends_with(".f64") {
            files.insert(name);
        }
    }
    if files != expected_files {
        bail!(
            "the approved set must hold exactly the small-case files; missing: {:?}, unexpected: {:?}",
            expected_files.difference(&files).collect::<Vec<_>>(),
            files.difference(&expected_files).collect::<Vec<_>>()
        );
    }

    check_approved_cases(reference_dir, data_dir, expected, 0)
}

/// Check the small cases of an approved set. This needs no file system, so it
/// also runs in WebAssembly.
///
/// The manifest must be approved and list every case in `expected`. The
/// recorded settings of every case must match. Only the small cases are
/// rendered and compared. Pixel cases may differ by `max_8bit_step` at 8 bits
/// and by [`compare::MAX_16BIT_STEP`] at 16 bits.
pub fn check_approved_cases<R: DataSource + ?Sized, D: DataSource + ?Sized>(
    references: &R,
    data: &D,
    expected: &[CaseSpec],
    max_8bit_step: u8,
) -> Result<CheckReport> {
    let manifest = read_manifest(references)?;
    if manifest.provisional || !manifest.approved {
        bail!(
            "the reference set is not approved: provisional: {}, approved: {}",
            manifest.provisional,
            manifest.approved
        );
    }
    for spec in expected {
        let Some(entry) = manifest.case(spec.name) else {
            bail!("the approved manifest has no case {:?}", spec.name);
        };
        // The comparison below checks the settings of the small cases.
        if !spec.is_small() {
            let pipeline = engine::build_pipeline(spec, data)?;
            let mismatches = settings_mismatches(spec, entry, &pipeline.params)?;
            if !mismatches.is_empty() {
                bail!("{}: {}", spec.name, mismatches.join(" | "));
            }
        }
    }

    let small: Vec<CaseSpec> = expected
        .iter()
        .filter(|spec| spec.is_small())
        .cloned()
        .collect();
    check_reference_set(
        references,
        None,
        data,
        &small,
        CheckOptions {
            max_8bit_step,
            max_16bit_step: compare::MAX_16BIT_STEP,
            stat_tolerance: None,
            platform_step_allowance: 0,
        },
    )
}

fn read_manifest<R: DataSource + ?Sized>(references: &R) -> Result<Manifest> {
    let bytes = references
        .read("manifest.json")
        .context("reading manifest.json")?;
    let text = std::str::from_utf8(&bytes).context("reading manifest.json")?;
    Manifest::parse(text).context("reading manifest.json")
}

#[allow(clippy::too_many_arguments)]
fn check_one_case<R: DataSource + ?Sized, D: DataSource + ?Sized>(
    spec: &CaseSpec,
    manifest: &Manifest,
    references: &R,
    photo_dir: Option<&Path>,
    data: &D,
    options: &CheckOptions,
    allowed_step: u8,
) -> CaseReport {
    let name = spec.name.to_string();
    let Some(entry) = manifest.case(spec.name) else {
        return CaseReport::error(name, spec.mode, "missing reference in manifest".to_string());
    };

    let rendered = match engine::render_case(spec, data) {
        Ok(rendered) => rendered,
        Err(error) => return CaseReport::error(name, spec.mode, format!("{error:#}")),
    };
    let candidate_values: Vec<f64> = rendered
        .image
        .data
        .iter()
        .map(|&value| to_f64(value))
        .collect();
    let candidate = match ImageView::new(spec.width, spec.height, &candidate_values) {
        Ok(candidate) => candidate,
        Err(error) => return CaseReport::error(name, spec.mode, error.to_string()),
    };

    let mut reasons = match settings_mismatches(spec, entry, &rendered.params) {
        Ok(reasons) => reasons,
        Err(error) => return CaseReport::error(name, spec.mode, format!("{error:#}")),
    };

    let reference_bytes = match photo_dir {
        Some(photo_dir) if !spec.is_small() => photo_dir.read(&entry.file),
        _ => references.read(&entry.file),
    };
    if !spec.is_small()
        && photo_dir.is_none()
        && matches!(&reference_bytes, Err(error) if error.kind() == ErrorKind::NotFound)
    {
        let hash = refs_file::hash_bytes(&refs_file::encode(&candidate_values));
        reasons.extend(manifest.hash_mismatch(entry, &hash));
        return CaseReport {
            name,
            mode: spec.mode,
            passed: reasons.is_empty(),
            reasons,
            pixel: None,
            statistical: None,
            error: None,
            unknown: false,
        };
    }
    let reference_values = match reference_bytes {
        Ok(bytes) => {
            reasons.extend(manifest.hash_mismatch(entry, &refs_file::hash_bytes(&bytes)));
            match refs_file::decode_image(&entry.file, &bytes, entry.width, entry.height) {
                Ok(values) => Some(values),
                Err(error) => {
                    reasons.push(format!("{error:#}"));
                    None
                }
            }
        }
        Err(error) => {
            reasons.push(format!("reading {}: {error}", entry.file));
            None
        }
    };

    let mut pixel_report = None;
    let mut statistical_report = None;
    if let Some(reference_values) = &reference_values {
        let reference = match ImageView::new(entry.width, entry.height, reference_values) {
            Ok(view) => Some(view),
            Err(error) => {
                reasons.push(error.to_string());
                None
            }
        };
        if let Some(reference) = reference {
            match spec.mode {
                CompareMode::Pixel => {
                    match compare::compare_pixels(
                        reference,
                        candidate,
                        allowed_step,
                        options.max_16bit_step,
                    ) {
                        Ok(report) => {
                            reasons.extend(report.failure_reasons());
                            pixel_report = Some(report);
                        }
                        Err(error) => reasons.push(error.to_string()),
                    }
                }
                CompareMode::Statistical => {
                    if let Some(limits) = spec.stat_limits {
                        let mean_tolerance = options.stat_tolerance.unwrap_or(limits.mean);
                        let std_tolerance = options.stat_tolerance.unwrap_or(limits.std);
                        match compare::compare_statistics(
                            reference,
                            candidate,
                            mean_tolerance,
                            std_tolerance,
                        ) {
                            Ok(report) => {
                                reasons.extend(report.failure_reasons());
                                statistical_report = Some(report);
                            }
                            Err(error) => reasons.push(error.to_string()),
                        }
                    } else {
                        reasons.push("statistical case has no limits".to_string());
                    }
                }
            }
        }
    }

    CaseReport {
        name,
        mode: spec.mode,
        passed: reasons.is_empty(),
        reasons,
        pixel: pixel_report,
        statistical: statistical_report,
        error: None,
        unknown: false,
    }
}

/// Differences between a manifest entry and the current case. `params` are the
/// runtime params after pipeline calibration.
fn settings_mismatches(
    spec: &CaseSpec,
    entry: &ManifestCase,
    params: &RuntimeParams,
) -> Result<Vec<String>> {
    let current_params =
        serde_json::value::to_raw_value(params).context("serializing runtime params")?;
    let mut reasons = Vec::new();
    if entry.file != spec.file_name() {
        reasons.push(format!(
            "manifest file {:?} does not match {:?}",
            entry.file,
            spec.file_name()
        ));
    }
    if entry.width != spec.width || entry.height != spec.height {
        reasons.push(format!(
            "manifest size {}x{} does not match current {}x{}",
            entry.width, entry.height, spec.width, spec.height
        ));
    }
    if entry.mode != spec.mode {
        reasons.push(format!(
            "manifest mode {} does not match current {}",
            entry.mode.as_str(),
            spec.mode.as_str()
        ));
    }
    if entry.film != spec.film {
        reasons.push(format!(
            "manifest film {:?} does not match current {:?}",
            entry.film, spec.film
        ));
    }
    if entry.print != spec.print {
        reasons.push(format!(
            "manifest print {:?} does not match current {:?}",
            entry.print, spec.print
        ));
    }
    if entry.scan_film != spec.scan_film {
        reasons.push(format!(
            "manifest scan_film {} does not match current {}",
            entry.scan_film, spec.scan_film
        ));
    }
    if let Some(seed) = entry.grain_seed
        && seed != spec.grain_seed()
    {
        reasons.push(format!(
            "manifest grain seed {seed} does not match current {}",
            spec.grain_seed()
        ));
    }
    if let Some(seed) = entry.glare_seed
        && seed != spec.glare_seed()
    {
        reasons.push(format!(
            "manifest glare seed {seed} does not match current {}",
            spec.glare_seed()
        ));
    }
    if entry.params.get() != current_params.get() {
        reasons.push("recorded runtime settings differ from current case settings".to_string());
    }
    Ok(reasons)
}

/// Allowed pixel step for a reference generated on `manifest_platform`.
///
/// The platform allowance exists only for cross-platform floating-point
/// differences. On the generating platform the check stays byte-exact at
/// `max_8bit_step`.
fn pixel_step_limit(manifest_platform: &str, options: CheckOptions) -> u8 {
    if manifest_platform == provenance::platform() {
        options.max_8bit_step
    } else {
        options.max_8bit_step.max(options.platform_step_allowance)
    }
}

fn stats_values(stats: [ChannelStats; 3], pick: fn(ChannelStats) -> f64) -> String {
    format!(
        "[{:.6}, {:.6}, {:.6}]",
        pick(stats[0]),
        pick(stats[1]),
        pick(stats[2])
    )
}

fn status(passed: bool) -> &'static str {
    if passed { "PASS" } else { "FAIL" }
}

fn suffix(reasons: &[String]) -> String {
    if reasons.is_empty() {
        String::new()
    } else {
        format!(" | {}", reasons.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(max_8bit_step: u8, platform_step_allowance: u8) -> CheckOptions {
        CheckOptions {
            max_8bit_step,
            max_16bit_step: compare::MAX_16BIT_STEP,
            stat_tolerance: None,
            platform_step_allowance,
        }
    }

    #[test]
    fn platform_allowance_applies_only_on_a_different_platform() {
        let current = provenance::platform();
        assert_eq!(pixel_step_limit(&current, options(0, 2)), 0);
        assert_eq!(pixel_step_limit("other-arch", options(0, 2)), 2);
    }

    #[test]
    fn explicit_step_limit_wins_when_it_is_larger() {
        assert_eq!(pixel_step_limit("other-arch", options(1, 0)), 1);
        assert_eq!(pixel_step_limit(&provenance::platform(), options(1, 4)), 1);
    }
}
