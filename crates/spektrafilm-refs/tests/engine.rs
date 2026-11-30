#![cfg(feature = "precision-f64")]

//! End-to-end proof for the `spektrafilm-refs` command.
//!
//! The test renders a subset of the real engine cases, checks that the saved
//! references pass, changes one channel in one saved file, and proves that the
//! check fails with the right case and location.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use spektrafilm_refs::manifest::Manifest;
use spektrafilm_refs::refs_file;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "spektrafilm-refs-it-{}-{}-{tag}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).expect("create temp directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate is inside the repository")
        .to_path_buf()
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spektrafilm-refs"))
        .args(args)
        .output()
        .expect("run spektrafilm-refs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn render_passes_then_one_channel_change_fails_the_check() {
    let temp = TempDir::new("roundtrip");
    let data_dir = repo_root().join("data");
    let reference = temp.path().join("refs");
    let reference_text = reference.to_string_lossy().to_string();
    let data_text = data_dir.to_string_lossy().to_string();

    let render = run(&[
        "render",
        "--out",
        &reference_text,
        "--data-dir",
        &data_text,
        "--case",
        "flat_018",
        "--case",
        "bw_flat",
        "--case",
        "grain_flat_128_4p5",
    ]);
    assert!(
        render.status.success(),
        "render failed:\nstdout:\n{}\nstderr:\n{}",
        stdout(&render),
        stderr(&render)
    );

    let manifest_path = reference.join("manifest.json");
    let manifest = Manifest::read(&manifest_path).expect("read manifest");
    assert!(manifest.provisional);
    assert!(!manifest.approved);
    assert_eq!(manifest.cases.len(), 3);
    for case in &manifest.cases {
        let path = reference.join(&case.file);
        assert!(path.is_file(), "missing reference file {}", path.display());
        assert_eq!(
            refs_file::hash_file(&path).expect("hash reference"),
            case.blake3
        );
    }

    let check = run(&[
        "check",
        "--reference",
        &reference_text,
        "--data-dir",
        &data_text,
        "--case",
        "flat_018",
        "--case",
        "bw_flat",
        "--case",
        "grain_flat_128_4p5",
    ]);
    let check_stdout = stdout(&check);
    assert!(
        check.status.success(),
        "check failed:\nstdout:\n{check_stdout}\nstderr:\n{}",
        stderr(&check)
    );
    assert!(check_stdout.contains("flat_018: PASS"));
    assert!(check_stdout.contains("bw_flat: PASS"));
    assert!(check_stdout.contains("grain_flat_128_4p5: PASS"));
    assert!(check_stdout.contains("summary: 3 passed, 0 failed"));

    let flat_case = manifest.case("flat_018").expect("flat case");
    let flat_path = reference.join(&flat_case.file);
    let mut values =
        refs_file::read(&flat_path, flat_case.width, flat_case.height).expect("read flat case");
    let index = (4 * flat_case.width as usize + 3) * 3 + 1; // x = 3, y = 4, channel = 1
    values[index] += 16.0 / 255.0;
    refs_file::write(&flat_path, &values).expect("mutate flat case");

    let failing = run(&[
        "check",
        "--reference",
        &reference_text,
        "--data-dir",
        &data_text,
        "--case",
        "flat_018",
        "--case",
        "bw_flat",
        "--case",
        "grain_flat_128_4p5",
    ]);
    let failing_stdout = stdout(&failing);
    assert_eq!(
        failing.status.code(),
        Some(1),
        "check should exit non-zero:\nstdout:\n{failing_stdout}\nstderr:\n{}",
        stderr(&failing)
    );
    assert!(failing_stdout.contains("flat_018: FAIL"));
    assert!(failing_stdout.contains("max_8bit_step=16"));
    assert!(failing_stdout.contains("(3, 4, 1)"));
    assert!(failing_stdout.contains("exceeds allowed 0"));
    assert!(failing_stdout.contains("reference hash mismatch"));
    assert!(failing_stdout.contains("bw_flat: PASS"));
    assert!(failing_stdout.contains("grain_flat_128_4p5: PASS"));
    assert!(failing_stdout.contains("summary: 2 passed, 1 failed"));
}

#[test]
fn edited_manifest_settings_fail_the_check() {
    let temp = TempDir::new("settings");
    let data_dir = repo_root().join("data");
    let reference = temp.path().join("refs");
    let reference_text = reference.to_string_lossy().to_string();
    let data_text = data_dir.to_string_lossy().to_string();

    let render = run(&[
        "render",
        "--out",
        &reference_text,
        "--data-dir",
        &data_text,
        "--case",
        "flat_018",
    ]);
    assert!(
        render.status.success(),
        "render failed:\nstdout:\n{}\nstderr:\n{}",
        stdout(&render),
        stderr(&render)
    );

    let manifest_path = reference.join("manifest.json");
    let text = std::fs::read_to_string(&manifest_path).expect("read manifest");
    let mut manifest: serde_json::Value = serde_json::from_str(&text).expect("parse manifest");
    assert_eq!(
        manifest["cases"][0]["params"]["camera"]["auto_exposure"],
        serde_json::json!(false)
    );
    manifest["cases"][0]["params"]["camera"]["auto_exposure"] = serde_json::json!(true);
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).expect("serialize manifest") + "\n",
    )
    .expect("write edited manifest");

    let check = run(&[
        "check",
        "--reference",
        &reference_text,
        "--data-dir",
        &data_text,
        "--case",
        "flat_018",
    ]);
    let check_stdout = stdout(&check);
    assert_eq!(
        check.status.code(),
        Some(1),
        "check should exit non-zero:\nstdout:\n{check_stdout}\nstderr:\n{}",
        stderr(&check)
    );
    assert!(check_stdout.contains("flat_018: FAIL"));
    assert!(check_stdout.contains("max_8bit_step=0"));
    assert!(
        check_stdout.contains("recorded runtime settings differ from current case settings"),
        "missing settings mismatch: {check_stdout}"
    );
}

#[test]
fn output_inside_the_repository_is_refused() {
    let data_dir = repo_root().join("data");
    let inside = repo_root()
        .join("target")
        .join(format!("refs-inside-{}", std::process::id()));
    assert!(!inside.exists());

    let output = run(&[
        "render",
        "--out",
        &inside.to_string_lossy(),
        "--data-dir",
        &data_dir.to_string_lossy(),
        "--case",
        "flat_018",
    ]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("inside the repository"));
    assert!(!inside.exists());
}

#[test]
fn non_empty_output_is_refused_without_force() {
    let temp = TempDir::new("nonempty");
    let data_dir = repo_root().join("data");
    std::fs::write(temp.path().join("occupied"), b"keep me").expect("write marker");

    let output = run(&[
        "render",
        "--out",
        &temp.path().to_string_lossy(),
        "--data-dir",
        &data_dir.to_string_lossy(),
        "--case",
        "flat_018",
    ]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("not empty"));
    assert!(temp.path().join("occupied").is_file());
}
