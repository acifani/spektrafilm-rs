#![cfg(feature = "precision-f64")]

//! Check the approved reference set committed under `references/`.
//!
//! Every case file is verified by hash. Only the small cases are rendered and
//! compared; a photo-sized f64 render is too slow for every change. A manifest
//! that lists a case this build does not know, or that leaves out a small case,
//! fails so the set is regenerated instead of silently shrinking.
//!
//! Until an approved set is committed the test reports that and passes.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail};
use spektrafilm_refs::case;
use spektrafilm_refs::check_set::{self, CheckOptions};
use spektrafilm_refs::manifest::Manifest;
use spektrafilm_refs::refs_file;
use spektrafilm_refs::repo;

#[test]
fn approved_references_match_the_small_cases() -> Result<()> {
    let repository = repo::repository_root().context("finding the repository root")?;
    let reference_dir = repository.join("references");
    let manifest_path = reference_dir.join("manifest.json");
    if !manifest_path.exists() {
        println!("no approved reference set committed; skipping");
        return Ok(());
    }

    let manifest = Manifest::read(&manifest_path)?;
    manifest.validate()?;
    if manifest.provisional || !manifest.approved {
        bail!(
            "an unapproved reference set must not be committed: \
             references/manifest.json has provisional: {}, approved: {}",
            manifest.provisional,
            manifest.approved
        );
    }

    for entry in &manifest.cases {
        let path = reference_dir.join(&entry.file);
        let hash =
            refs_file::hash_file(&path).with_context(|| format!("hashing {}", path.display()))?;
        if hash != entry.blake3 {
            bail!(
                "{}: reference hash mismatch: file {} != manifest {}",
                entry.name,
                hash,
                entry.blake3
            );
        }
    }

    let known: BTreeSet<&str> = case::all_cases().iter().map(|case| case.name).collect();
    for entry in &manifest.cases {
        if !known.contains(entry.name.as_str()) {
            bail!(
                "{}: reference case is not in this build; regenerate the approved set",
                entry.name
            );
        }
    }

    let small: Vec<case::CaseSpec> = case::all_cases()
        .into_iter()
        .filter(|case| case.is_small())
        .collect();
    let missing: Vec<&str> = small
        .iter()
        .filter(|case| manifest.case(case.name).is_none())
        .map(|case| case.name)
        .collect();
    if !missing.is_empty() {
        bail!(
            "the approved reference set is missing small cases: {}",
            missing.join(", ")
        );
    }

    let photo_count = manifest
        .cases
        .iter()
        .filter(|entry| entry.width > case::LARGE_WIDTH || entry.height > case::LARGE_HEIGHT)
        .count();
    println!("{photo_count} photo-sized case(s) hash-verified, not rendered");

    let data_dir = repository.join("data");
    let report = check_set::check_reference_set(
        &reference_dir,
        &data_dir,
        &small,
        CheckOptions {
            max_8bit_step: 0,
            stat_tolerance: None,
            platform_step_allowance: 0,
        },
    )?;
    if !report.is_success() {
        report.print();
        bail!(
            "approved reference comparison failed: {} case(s) differ",
            report.failed
        );
    }
    println!(
        "approved references: {} small case(s) passed",
        report.passed
    );
    Ok(())
}
