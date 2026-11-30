#![cfg(all(target_family = "wasm", feature = "precision-f64"))]

//! Run the approved small cases in WebAssembly, under Node. The comparison is
//! the one that the native check uses.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Error;

use spektrafilm_core::data_source::DataSource;
use spektrafilm_core::neutral_filters;
use spektrafilm_core::spectral_service::HANATOS2025_FILE;
use spektrafilm_refs::case::{self, CaseSpec};
use spektrafilm_refs::check_set::check_approved_cases;
use spektrafilm_refs::engine;
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::{console_log, wasm_bindgen_test};

/// Largest allowed difference from the native f64 reference, in 8-bit steps.
const MAX_8BIT_STEP: u8 = 1;

#[wasm_bindgen(module = "fs")]
extern "C" {
    #[wasm_bindgen(js_name = readFileSync, catch)]
    fn read_file(path: &str) -> Result<Vec<u8>, JsValue>;
}

/// A directory in the repository, read through Node.
struct NodeDir(&'static str);

impl DataSource for NodeDir {
    fn read(&self, name: &str) -> std::io::Result<Cow<'_, [u8]>> {
        let path = format!("{}/../../{}/{name}", env!("CARGO_MANIFEST_DIR"), self.0);
        read_file(&path)
            .map(Cow::Owned)
            .map_err(|error| Error::other(format!("{path}: {error:?}")))
    }
}

#[wasm_bindgen_test]
fn approved_references_match_the_small_cases() {
    let cases = case::all_cases();
    let report = check_approved_cases(
        &NodeDir("references"),
        &NodeDir("data"),
        &cases,
        MAX_8BIT_STEP,
    )
    .expect("reference check");
    console_log!("{report}");
    assert!(report.is_success(), "{}", report.summary());
    let small = cases.iter().filter(|case| case.is_small()).count();
    assert_eq!(report.passed, small);
}

fn flat_case_and_files() -> (CaseSpec, HashMap<String, Vec<u8>>) {
    let case = case::select_cases(&["flat_018".to_string()])
        .expect("flat case")
        .remove(0);
    let files: HashMap<_, _> = [
        format!("profiles/{}.json", case.film),
        format!("profiles/{}.json", case.print),
        neutral_filters::FILE.to_string(),
        HANATOS2025_FILE.to_string(),
    ]
    .into_iter()
    .map(|name| {
        let bytes = NodeDir("data").read(&name).expect("data file").into_owned();
        (name, bytes)
    })
    .collect();
    engine::render_case(&case, &files).expect("render from complete files");
    (case, files)
}

#[wasm_bindgen_test]
fn missing_file_is_named() {
    let (case, mut files) = flat_case_and_files();
    files.remove(neutral_filters::FILE);
    let error = engine::build_pipeline(&case, &files).err().expect("error");
    assert!(
        error.to_string().contains(neutral_filters::FILE),
        "{error:#}"
    );
}

#[wasm_bindgen_test]
fn damaged_file_is_named() {
    let (case, mut files) = flat_case_and_files();
    let lut = files.get_mut(HANATOS2025_FILE).expect("spectral LUT");
    lut.truncate(lut.len() / 2);
    let error = engine::build_pipeline(&case, &files).err().expect("error");
    assert!(error.to_string().contains(HANATOS2025_FILE), "{error:#}");
}
