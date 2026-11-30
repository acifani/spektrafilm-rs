use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use spektrafilm_math::precision::to_f64;
use spektrafilm_refs::case;
use spektrafilm_refs::check_set::{self, CheckOptions};
use spektrafilm_refs::compare;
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
    /// Compare the hash of each rendered file with the manifest in this
    /// directory, and fail if one differs.
    #[arg(long, value_name = "DIR")]
    verify: Option<PathBuf>,
    /// Write into a non-empty output directory.
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
struct CheckArgs {
    /// Directory that holds a manifest and the `.f64` reference files.
    #[arg(long, value_name = "DIR")]
    reference: PathBuf,
    /// Directory that holds generated photo-sized files. Without it, a
    /// photo-sized case that has no file in the reference directory is rendered
    /// and compared by hash.
    #[arg(long, value_name = "DIR")]
    photo_dir: Option<PathBuf>,
    /// Data directory that holds profiles and LUTs.
    #[arg(long, default_value = "data", value_name = "DIR")]
    data_dir: PathBuf,
    /// Check only this case. Repeat to select several.
    #[arg(long = "case", value_name = "NAME")]
    cases: Vec<String>,
    /// Largest allowed 8-bit step in pixel comparisons.
    #[arg(long, default_value_t = 0)]
    max_8bit_step: u8,
    /// Largest allowed 16-bit step in pixel comparisons.
    #[arg(long, default_value_t = compare::MAX_16BIT_STEP)]
    max_16bit_step: u16,
    /// Override the per-case mean/std limits for every case.
    #[arg(long, value_name = "DELTA")]
    stat_tolerance: Option<f64>,
    /// Extra 8-bit steps allowed in pixel comparisons when the reference was
    /// made on a different platform. Starts at 0 (byte-exact). Raise it only
    /// after the cause of a cross-platform difference is understood. It never
    /// relaxes the statistical limits.
    #[arg(long, default_value_t = 0, value_name = "N")]
    platform_step_allowance: u8,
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
    let recorded = match &args.verify {
        Some(dir) => {
            let manifest = Manifest::read(&dir.join("manifest.json"))?;
            manifest.validate()?;
            Some(manifest)
        }
        None => None,
    };
    let repository = repo::repository_root()?;
    repo::ensure_outside_repository(&args.out, &repository)?;
    prepare_output_directory(&args.out, args.force)?;
    let provenance = Provenance::collect(&repository)?;

    let mut mismatches = Vec::new();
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
        if let Some(recorded) = &recorded {
            let mismatch = match recorded.case(spec.name) {
                Some(entry) => recorded.hash_mismatch(entry, &hash),
                None => Some("no recorded hash".to_string()),
            };
            mismatches.extend(mismatch.map(|reason| format!("{}: FAIL {reason}", spec.name)));
        }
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
    if recorded.is_some() {
        for mismatch in &mismatches {
            println!("{mismatch}");
        }
        println!(
            "verified: {} matched, {} failed",
            cases.len() - mismatches.len(),
            mismatches.len()
        );
    }
    if mismatches.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}

fn check(args: CheckArgs) -> Result<ExitCode> {
    let selected = case::select_cases(&args.cases)?;
    let options = CheckOptions {
        max_8bit_step: args.max_8bit_step,
        max_16bit_step: args.max_16bit_step,
        stat_tolerance: args.stat_tolerance,
        platform_step_allowance: args.platform_step_allowance,
    };
    let report = check_set::check_reference_set(
        &args.reference,
        args.photo_dir.as_deref(),
        &args.data_dir,
        &selected,
        options,
    )?;
    report.print();
    if report.is_success() {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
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
