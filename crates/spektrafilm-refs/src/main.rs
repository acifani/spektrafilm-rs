use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case::{self, CaseSpec};
use spektrafilm_refs::compare::{
    self, ChannelStats, CompareMode, ImageView, PixelReport, StatisticalReport,
};
use spektrafilm_refs::engine;
use spektrafilm_refs::manifest::{Manifest, ManifestCase};
use spektrafilm_refs::provenance::Provenance;
use spektrafilm_refs::refs_file;
use spektrafilm_refs::repo;

#[derive(Parser)]
#[command(
    name = "spektrafilm-refs",
    about = "Generate and check native f64 film-engine references"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render the engine cases and write provisional references.
    Render(RenderArgs),
    /// Re-render the engine cases and compare them with saved references.
    Check(CheckArgs),
}

#[derive(Args)]
struct RenderArgs {
    /// Output directory. Must be outside the repository.
    #[arg(long, value_name = "DIR")]
    out: PathBuf,
    /// Data directory that holds profiles and LUTs.
    #[arg(long, default_value = "data", value_name = "DIR")]
    data_dir: PathBuf,
    /// Render only this case. Repeat to select several.
    #[arg(long = "case", value_name = "NAME")]
    cases: Vec<String>,
    /// Write into a non-empty output directory.
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
struct CheckArgs {
    /// Directory that holds a manifest and the `.f64` reference files.
    #[arg(long, value_name = "DIR")]
    reference: PathBuf,
    /// Data directory that holds profiles and LUTs.
    #[arg(long, default_value = "data", value_name = "DIR")]
    data_dir: PathBuf,
    /// Check only this case. Repeat to select several.
    #[arg(long = "case", value_name = "NAME")]
    cases: Vec<String>,
    /// Largest allowed 8-bit step in pixel comparisons.
    #[arg(long, default_value_t = 0)]
    max_8bit_step: u8,
    /// Override the per-case mean/std limits for every case.
    #[arg(long, value_name = "DELTA")]
    stat_tolerance: Option<f64>,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    assert_eq!(
        std::mem::size_of::<spektrafilm_math::precision::Scalar>(),
        8,
        "spektrafilm-refs must be built with f64 scalars; use --features precision-f64"
    );
    match Cli::parse().command {
        Command::Render(args) => render(args),
        Command::Check(args) => check(args),
    }
}

fn render(args: RenderArgs) -> Result<ExitCode> {
    let cases = case::select_cases(&args.cases)?;
    let repository = repo::repository_root()?;
    repo::ensure_outside_repository(&args.out, &repository)?;
    prepare_output_directory(&args.out, args.force)?;
    let provenance = Provenance::collect(&repository)?;

    let mut manifest_cases = Vec::with_capacity(cases.len());
    for spec in &cases {
        let rendered = engine::render_case(spec, &args.data_dir)?;
        let values: Vec<f64> = rendered
            .image
            .data
            .iter()
            .map(|&value| to_f64(value))
            .collect();
        let file_name = spec.file_name();
        let path = args.out.join(&file_name);
        refs_file::write(&path, &values)?;
        let hash = refs_file::hash_file(&path)?;
        let params = serde_json::value::to_raw_value(&rendered.params)
            .context("serializing runtime params")?;

        manifest_cases.push(ManifestCase {
            name: spec.name.to_string(),
            file: file_name,
            width: spec.width,
            height: spec.height,
            mode: spec.mode,
            film: spec.film.to_string(),
            print: spec.print.to_string(),
            scan_film: spec.scan_film,
            blake3: hash,
            stat_mean_limit: spec.stat_limits.map(|limits| limits.mean),
            stat_std_limit: spec.stat_limits.map(|limits| limits.std),
            grain_seed: Some(spec.grain_seed()),
            glare_seed: Some(spec.glare_seed()),
            params,
        });
        println!(
            "{}: rendered {}x{} {} ({})",
            spec.name,
            spec.width,
            spec.height,
            spec.mode.as_str(),
            path.display()
        );
    }

    let manifest = Manifest::new(
        provenance.generated_at_utc,
        provenance.git_commit,
        provenance.git_dirty,
        provenance.rustc,
        provenance.platform,
        provenance.build_profile,
        provenance.thread_count,
        manifest_cases,
    );
    manifest.validate()?;
    let manifest_path = args.out.join("manifest.json");
    manifest.write(&manifest_path)?;

    println!(
        "provisional: true, approved: false, {} case(s)",
        manifest.cases.len()
    );
    println!("manifest: {}", manifest_path.display());
    Ok(ExitCode::SUCCESS)
}

fn check(args: CheckArgs) -> Result<ExitCode> {
    if let Some(tolerance) = args.stat_tolerance
        && (!tolerance.is_finite() || tolerance < 0.0)
    {
        bail!("--stat-tolerance must be a finite non-negative number, got {tolerance}");
    }
    let selected = case::select_cases(&args.cases)?;
    let manifest_path = args.reference.join("manifest.json");
    let manifest = Manifest::read(&manifest_path)?;
    manifest.validate()?;

    println!(
        "reference: commit {} (dirty: {}), rustc {}, platform {}, build {}, threads {}, generated {}",
        manifest.git_commit,
        manifest.git_dirty,
        manifest.rustc,
        manifest.platform,
        manifest.build_profile,
        manifest.thread_count,
        manifest.generated_at_utc
    );

    let mut passed = 0usize;
    let mut failed = 0usize;

    if args.cases.is_empty() {
        let current: BTreeSet<&str> = case::all_cases().iter().map(|case| case.name).collect();
        for manifest_case in &manifest.cases {
            if !current.contains(manifest_case.name.as_str()) {
                println!(
                    "{}: FAIL reference case is not in this build",
                    manifest_case.name
                );
                failed += 1;
            }
        }
    }

    for spec in &selected {
        match check_one_case(spec, &manifest, &args) {
            Ok(true) => passed += 1,
            Ok(false) => failed += 1,
            Err(error) => {
                println!("{}: FAIL {error:#}", spec.name);
                failed += 1;
            }
        }
    }

    let stat_limit_text = match args.stat_tolerance {
        Some(tolerance) => format!("mean/std override {tolerance}"),
        None => "per-case mean/std limits".to_string(),
    };
    println!(
        "summary: {passed} passed, {failed} failed (max 8-bit step {}, {stat_limit_text})",
        args.max_8bit_step
    );

    if failed == 0 {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}

fn check_one_case(spec: &CaseSpec, manifest: &Manifest, args: &CheckArgs) -> Result<bool> {
    let Some(entry) = manifest.case(spec.name) else {
        println!("{}: FAIL missing reference in manifest", spec.name);
        return Ok(false);
    };

    let rendered = engine::render_case(spec, &args.data_dir)?;
    let current_params =
        serde_json::value::to_raw_value(&rendered.params).context("serializing runtime params")?;
    let candidate_values: Vec<f64> = rendered
        .image
        .data
        .iter()
        .map(|&value| to_f64(value))
        .collect();
    let candidate = ImageView::new(spec.width, spec.height, &candidate_values)?;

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

    let reference_path = args.reference.join(&entry.file);
    match refs_file::hash_file(&reference_path) {
        Ok(hash) => {
            if hash != entry.blake3 {
                reasons.push(format!(
                    "reference hash mismatch: file {} != manifest {}",
                    hash, entry.blake3
                ));
            }
        }
        Err(error) => reasons.push(format!("{error:#}")),
    }

    let reference_values = match refs_file::read(&reference_path, entry.width, entry.height) {
        Ok(values) => Some(values),
        Err(error) => {
            reasons.push(format!("{error:#}"));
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
                    match compare::compare_pixels(reference, candidate, args.max_8bit_step) {
                        Ok(report) => {
                            reasons.extend(report.failure_reasons());
                            pixel_report = Some(report);
                        }
                        Err(error) => reasons.push(error.to_string()),
                    }
                }
                CompareMode::Statistical => {
                    if let Some(limits) = spec.stat_limits {
                        let mean_tolerance = args.stat_tolerance.unwrap_or(limits.mean);
                        let std_tolerance = args.stat_tolerance.unwrap_or(limits.std);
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

    let passed = reasons.is_empty();
    match spec.mode {
        CompareMode::Pixel => {
            if let Some(report) = &pixel_report {
                print_pixel_line(spec.name, passed, report, &reasons);
            } else {
                print_plain_line(spec.name, passed, spec.mode, &reasons);
            }
        }
        CompareMode::Statistical => {
            if let Some(report) = &statistical_report {
                print_statistical_line(spec.name, passed, report, &reasons);
            } else {
                print_plain_line(spec.name, passed, spec.mode, &reasons);
            }
        }
    }
    Ok(passed)
}

fn print_pixel_line(name: &str, passed: bool, report: &PixelReport, reasons: &[String]) {
    let metrics = &report.metrics;
    let location = report
        .max_location
        .map(|location| location.to_string())
        .unwrap_or_else(|| "none".to_string());
    let step_location = report
        .max_8bit_step_location
        .map(|location| location.to_string())
        .unwrap_or_else(|| "none".to_string());
    println!(
        "{name}: {} pixel max_abs={:.9e} mean_abs={:.9e} max_8bit_step={} matching={:.6} at={} step_at={}{}",
        status(passed),
        metrics.max_abs_diff,
        metrics.mean_abs_diff,
        metrics.max_8bit_step,
        metrics.matching_share,
        location,
        step_location,
        suffix(reasons)
    );
}

fn print_statistical_line(
    name: &str,
    passed: bool,
    report: &StatisticalReport,
    reasons: &[String],
) {
    let worst = report
        .worst
        .map(|worst| format!("channel {} {}", worst.channel, worst.metric.as_str()))
        .unwrap_or_else(|| "none".to_string());
    println!(
        "{name}: {} statistical ref_mean={} cand_mean={} ref_std={} cand_std={} ref_p01={} cand_p01={} ref_p50={} cand_p50={} ref_p99={} cand_p99={} max_mean_delta={:.6} max_std_delta={:.6} mean_limit={:.6} std_limit={:.6} worst={}{}",
        status(passed),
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
        suffix(reasons)
    );
}

fn print_plain_line(name: &str, passed: bool, mode: CompareMode, reasons: &[String]) {
    println!(
        "{name}: {} {} no comparison produced{}",
        status(passed),
        mode.as_str(),
        suffix(reasons)
    );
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

fn prepare_output_directory(path: &Path, force: bool) -> Result<()> {
    if path.exists() {
        if !path.is_dir() {
            bail!("output path {} is not a directory", path.display());
        }
        let mut entries = std::fs::read_dir(path)
            .with_context(|| format!("reading output directory {}", path.display()))?;
        if entries.next().is_some() && !force {
            bail!(
                "output directory {} is not empty; use --force to overwrite",
                path.display()
            );
        }
    } else {
        std::fs::create_dir_all(path)
            .with_context(|| format!("creating output directory {}", path.display()))?;
    }
    Ok(())
}
