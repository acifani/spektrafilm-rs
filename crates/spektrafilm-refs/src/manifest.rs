//! The reference manifest.
//!
//! The manifest records what produced the reference files: the commit, the
//! platform, the build profile, the full runtime params for every case, and the
//! hash of every file. It also states whether the references are approved.
//! Generated reference sets start provisional.
//!
//! `GrainParams` and `GlareParams` omit their seed from the runtime params when
//! it has the default value (grain 0, glare 42). The manifest records the
//! effective seeds in `grain_seed` and `glare_seed`, so a saved reference names
//! them even when they do not appear in `params`.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::compare::CompareMode;
use crate::provenance;

pub const SCHEMA: &str = "spektrafilm-refs/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: String,
    pub provisional: bool,
    pub approved: bool,
    pub generated_at_utc: String,
    pub git_commit: String,
    pub git_dirty: bool,
    pub rustc: String,
    pub platform: String,
    pub build_profile: String,
    pub thread_count: usize,
    pub cases: Vec<ManifestCase>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestCase {
    pub name: String,
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub mode: CompareMode,
    pub film: String,
    pub print: String,
    pub scan_film: bool,
    pub blake3: String,
    #[serde(default)]
    pub stat_mean_limit: Option<f64>,
    #[serde(default)]
    pub stat_std_limit: Option<f64>,
    /// Effective grain RNG seed base. Recorded even when the params omit the
    /// default 0, so a saved reference names it. `None` only in manifests
    /// written before the field existed.
    #[serde(default)]
    pub grain_seed: Option<u32>,
    /// Effective glare RNG seed. Recorded even when the params omit the default
    /// 42, so a saved reference names it. `None` only in manifests written
    /// before the field existed.
    #[serde(default)]
    pub glare_seed: Option<u32>,
    /// Full `RuntimeParams` after pipeline calibration, kept as raw JSON so the
    /// manifest stores the exact values that made the reference.
    pub params: Box<serde_json::value::RawValue>,
}

impl PartialEq for ManifestCase {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.file == other.file
            && self.width == other.width
            && self.height == other.height
            && self.mode == other.mode
            && self.film == other.film
            && self.print == other.print
            && self.scan_film == other.scan_film
            && self.blake3 == other.blake3
            && self.stat_mean_limit == other.stat_mean_limit
            && self.stat_std_limit == other.stat_std_limit
            && self.grain_seed == other.grain_seed
            && self.glare_seed == other.glare_seed
            && self.params.get() == other.params.get()
    }
}

impl Manifest {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        generated_at_utc: String,
        git_commit: String,
        git_dirty: bool,
        rustc: String,
        platform: String,
        build_profile: String,
        thread_count: usize,
        cases: Vec<ManifestCase>,
    ) -> Self {
        Self {
            schema: SCHEMA.to_string(),
            provisional: true,
            approved: false,
            generated_at_utc,
            git_commit,
            git_dirty,
            rustc,
            platform,
            build_profile,
            thread_count,
            cases,
        }
    }

    pub fn case(&self, name: &str) -> Option<&ManifestCase> {
        self.cases.iter().find(|case| case.name == name)
    }

    /// Why `hash` differs from the hash recorded for `case`, or `None` when
    /// they match. The platforms are named because f64 bytes can differ between
    /// them.
    pub fn hash_mismatch(&self, case: &ManifestCase, hash: &str) -> Option<String> {
        (hash != case.blake3).then(|| {
            format!(
                "reference hash mismatch: found {hash}, manifest records {} \
                 (manifest platform {}, this platform {})",
                case.blake3,
                self.platform,
                provenance::platform()
            )
        })
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        let mut text = serde_json::to_string_pretty(self).context("serializing manifest")?;
        text.push('\n');
        Ok(text)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let text = self.to_json_pretty()?;
        std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let manifest: Self = serde_json::from_str(text).context("parsing manifest")?;
        if manifest.schema != SCHEMA {
            bail!(
                "unsupported manifest schema {:?}, expected {SCHEMA:?}",
                manifest.schema
            );
        }
        Ok(manifest)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("reading {}", path.display()))
    }

    /// Check for duplicate case names before writing.
    pub fn validate(&self) -> Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for case in &self.cases {
            if !seen.insert(case.name.as_str()) {
                bail!("manifest lists case {:?} more than once", case.name);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        Manifest::new(
            "2026-11-29T12:00:00Z".to_string(),
            "a626222".to_string(),
            false,
            "rustc 1.100.1".to_string(),
            "linux-x86_64".to_string(),
            "release".to_string(),
            8,
            vec![ManifestCase {
                name: "flat_018".to_string(),
                file: "flat_018.f64".to_string(),
                width: 16,
                height: 16,
                mode: CompareMode::Pixel,
                film: "kodak_gold_200".to_string(),
                print: "kodak_portra_endura".to_string(),
                scan_film: false,
                blake3: "0123456789abcdef".to_string(),
                stat_mean_limit: Some(0.05),
                stat_std_limit: Some(0.05),
                grain_seed: Some(0),
                glare_seed: Some(42),
                params: serde_json::value::to_raw_value(&serde_json::json!({
                    "camera": {"auto_exposure": false},
                    "io": {"input_color_space": "sRGB"}
                }))
                .expect("raw params"),
            }],
        )
    }

    #[test]
    fn provisional_and_approved_flags_are_recorded() {
        let manifest = sample();
        assert!(manifest.provisional);
        assert!(!manifest.approved);
        let text = manifest.to_json_pretty().expect("serialize");
        let value: serde_json::Value = serde_json::from_str(&text).expect("parse json");
        assert_eq!(value["provisional"], true);
        assert_eq!(value["approved"], false);
        assert_eq!(value["schema"], SCHEMA);
        assert_eq!(value["thread_count"], 8);
        assert_eq!(value["cases"][0]["blake3"], "0123456789abcdef");
        assert_eq!(value["cases"][0]["stat_mean_limit"], 0.05);
        assert_eq!(value["cases"][0]["stat_std_limit"], 0.05);
        assert_eq!(value["cases"][0]["grain_seed"], 0);
        assert_eq!(value["cases"][0]["glare_seed"], 42);
        assert_eq!(value["cases"][0]["mode"], "pixel");
    }

    #[test]
    fn raw_params_keep_exact_numbers() {
        let params = serde_json::value::to_raw_value(&serde_json::json!({
            "x": 0.029999999329447746_f64,
            "y": 0.9800000190734863_f64
        }))
        .expect("raw params");
        let mut manifest = sample();
        manifest.cases[0].params = params.clone();
        let text = manifest.to_json_pretty().expect("serialize");
        let parsed = Manifest::parse(&text).expect("parse");
        assert_eq!(parsed.cases[0].params.get(), params.get());
    }

    #[test]
    fn round_trip_preserves_every_field() {
        let manifest = sample();
        let text = manifest.to_json_pretty().expect("serialize");
        let parsed = Manifest::parse(&text).expect("parse");
        assert_eq!(parsed, manifest);
        assert_eq!(parsed.case("flat_018"), manifest.cases.first());
        assert_eq!(parsed.case("missing"), None);
    }

    #[test]
    fn wrong_schema_is_rejected() {
        let mut manifest = sample();
        manifest.schema = "spektrafilm-refs/0".to_string();
        let text = serde_json::to_string(&manifest).expect("serialize");
        let error = Manifest::parse(&text).expect_err("wrong schema");
        assert!(error.to_string().contains("unsupported manifest schema"));
    }

    #[test]
    fn missing_seed_fields_remain_compatible() {
        let manifest = sample();
        let mut value = serde_json::to_value(&manifest).expect("serialize");
        let case = value["cases"][0].as_object_mut().expect("case object");
        case.remove("grain_seed");
        case.remove("glare_seed");
        let parsed: Manifest = serde_json::from_value(value).expect("parse old manifest");
        assert_eq!(parsed.cases[0].grain_seed, None);
        assert_eq!(parsed.cases[0].glare_seed, None);
    }

    #[test]
    fn duplicate_case_names_are_rejected() {
        let mut manifest = sample();
        manifest.cases.push(manifest.cases[0].clone());
        let error = manifest.validate().expect_err("duplicate case");
        assert!(error.to_string().contains("more than once"));
    }

    #[test]
    fn params_are_kept_as_full_json() {
        let manifest = sample();
        let text = manifest.to_json_pretty().expect("serialize");
        let value: serde_json::Value = serde_json::from_str(&text).expect("parse json");
        assert_eq!(
            value["cases"][0]["params"]["camera"]["auto_exposure"],
            false
        );
        assert_eq!(
            value["cases"][0]["params"]["io"]["input_color_space"],
            "sRGB"
        );
    }
}
