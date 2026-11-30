#![cfg(feature = "precision-f64")]

//! Check the approved reference set in `references/`, and check that the same
//! comparison catches a changed channel and a missing file.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use spektrafilm_refs::case;
use spektrafilm_refs::check_set::check_approved_set;
use spektrafilm_refs::manifest::Manifest;
use spektrafilm_refs::refs_file;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate is inside the repository")
        .to_path_buf()
}

#[test]
fn approved_references_match_the_small_cases() -> Result<()> {
    let reference_dir = repo_root().join("references");
    if !reference_dir.join("manifest.json").exists() {
        println!("no approved reference set committed; nothing to check");
        return Ok(());
    }
    let report = check_approved_set(
        &reference_dir,
        &repo_root().join("data"),
        &case::all_cases(),
    )?;
    report.print();
    ensure!(
        report.is_success(),
        "{} approved reference case(s) differ",
        report.failed
    );
    Ok(())
}

#[test]
fn comparison_catches_a_changed_channel_and_a_missing_file() -> Result<()> {
    let data_dir = repo_root().join("data");
    let dir = std::env::temp_dir().join(format!("spektrafilm-approved-{}", std::process::id()));
    let mut names: Vec<String> = ["flat_018", "bw_flat", "grain_flat_128_4p5"]
        .map(String::from)
        .to_vec();

    let mut render = Command::new(env!("CARGO_BIN_EXE_spektrafilm-refs"));
    render.arg("render").arg("--out").arg(&dir);
    render.arg("--data-dir").arg(&data_dir);
    for name in &names {
        render.arg("--case").arg(name);
    }
    let output = render.output().context("running render")?;
    ensure!(
        output.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let manifest_path = dir.join("manifest.json");
    let mut manifest = Manifest::read(&manifest_path)?;
    manifest.provisional = false;
    manifest.approved = true;
    // A photo-sized case is recorded in the manifest but has no file.
    let mut photo = manifest.case("flat_018").context("flat case")?.clone();
    photo.name = "photo_flat".to_string();
    photo.file = "photo_flat.f64".to_string();
    photo.width = case::PHOTO_WIDTH;
    photo.height = case::PHOTO_HEIGHT;
    manifest.cases.push(photo);
    manifest.write(&manifest_path)?;
    names.push("photo_flat".to_string());
    let expected = case::select_cases(&names)?;

    let report = check_approved_set(&dir, &data_dir, &expected)?;
    report.print();
    assert_eq!((report.passed, report.failed), (3, 0));

    // Raise green by one 8-bit step and record the new hash, so only the pixel
    // comparison can notice the change.
    let flat = manifest
        .cases
        .iter_mut()
        .find(|case| case.name == "flat_018")
        .context("flat case")?;
    let flat_path = dir.join(&flat.file);
    let mut values = refs_file::read(&flat_path, flat.width, flat.height)?;
    for green in values.iter_mut().skip(1).step_by(3) {
        *green += 1.0 / 255.0;
    }
    refs_file::write(&flat_path, &values)?;
    flat.blake3 = refs_file::hash_file(&flat_path)?;
    manifest.write(&manifest_path)?;

    let report = check_approved_set(&dir, &data_dir, &expected)?;
    report.print();
    assert_eq!((report.passed, report.failed), (2, 1));
    let flat = report
        .cases
        .iter()
        .find(|case| case.name == "flat_018")
        .context("flat report")?;
    assert_eq!(
        flat.reasons,
        [
            "8-bit step 1 at (0, 0, 1) exceeds allowed 0",
            "16-bit step 257 at (0, 0, 1) exceeds allowed 1",
        ]
    );

    // Photo-sized settings are checked even though the case is not rendered.
    let valid = manifest.clone();
    let grain = manifest.case("grain_flat_128_4p5").context("grain case")?;
    let grain_params = grain.params.clone();
    let photo = manifest.cases.last_mut().context("photo case")?;
    photo.params = grain_params;
    manifest.write(&manifest_path)?;
    let error = check_approved_set(&dir, &data_dir, &expected).expect_err("changed settings");
    assert_eq!(
        error.to_string(),
        "photo_flat: recorded runtime settings differ from current case settings"
    );
    valid.write(&manifest_path)?;

    std::fs::remove_file(dir.join("bw_flat.f64"))?;
    let error = check_approved_set(&dir, &data_dir, &expected).expect_err("missing file");
    assert!(error.to_string().contains("missing: [\"bw_flat.f64\"]"));

    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
