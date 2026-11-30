//! The film engine renders the same image from files in memory as from a
//! directory, and names any data file that is missing or damaged.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use spektrafilm_core::data_source::DataSource;
use spektrafilm_core::neutral_filters;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_core::spectral_service::{ARCTIC2026ALPHA02_FILE, HANATOS2025_FILE};
use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

type Files = HashMap<String, Vec<u8>>;

const HANATOS: &str = "hanatos2025";
const ARCTIC: &str = "arctic2026alpha02";
const COLOR: (&str, &str) = ("kodak_gold_200", "kodak_portra_endura");
const BLACK_AND_WHITE: (&str, &str) = ("kodak_doublex", "kodak_2302");

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// The files that one film, paper, and upsampling method need.
fn required_files((film, print): (&str, &str), method: &str) -> Files {
    let lut = if method == ARCTIC {
        ARCTIC2026ALPHA02_FILE
    } else {
        HANATOS2025_FILE
    };
    [
        format!("profiles/{film}.json"),
        format!("profiles/{print}.json"),
        neutral_filters::FILE.to_string(),
        lut.to_string(),
    ]
    .into_iter()
    .map(|name| {
        let bytes = data_dir().read(&name).unwrap().into_owned();
        (name, bytes)
    })
    .collect()
}

fn build<D: DataSource>(
    data: &D,
    (film, print): (&str, &str),
    method: &str,
) -> Result<Pipeline, String> {
    let film = load_profile_by_name(data, film).map_err(|e| e.to_string())?;
    let print = load_profile_by_name(data, print).map_err(|e| e.to_string())?;
    let mut params = RuntimeParams::default();
    params.settings.rgb_to_raw_method = method.into();
    params.film_render.grain.active = false;
    Pipeline::new_with_spectral(film, print, params, data)
}

#[track_caller]
fn assert_error_names(files: &Files, stocks: (&str, &str), method: &str, name: &str, case: &str) {
    match build(files, stocks, method) {
        Ok(_) => panic!("{name} ({case}) was accepted"),
        Err(error) => assert!(error.contains(name), "{name} ({case}): {error}"),
    }
}

#[test]
fn files_in_memory_render_the_same_image_as_a_directory() {
    let input = [0.02, 0.18, 0.9, 0.5, 0.1, 0.3].map(from_f64).to_vec();
    for (stocks, method) in [
        (COLOR, HANATOS),
        (COLOR, ARCTIC),
        (BLACK_AND_WHITE, HANATOS),
    ] {
        let render = |pipeline: Pipeline| {
            pipeline
                .process(ImageBuf::from_data(2, 1, input.clone()), &CpuBackend)
                .data
        };
        let from_memory = build(&required_files(stocks, method), stocks, method).unwrap();
        let from_directory = build(&data_dir(), stocks, method).unwrap();
        assert_eq!(render(from_memory), render(from_directory));
    }
}

#[test]
fn every_missing_or_damaged_file_is_named() {
    for (stocks, method) in [
        (COLOR, HANATOS),
        (COLOR, ARCTIC),
        (BLACK_AND_WHITE, HANATOS),
    ] {
        let files = required_files(stocks, method);
        for (name, bytes) in &files {
            let mut broken = files.clone();
            broken.remove(name);
            assert_error_names(&broken, stocks, method, name, "missing");

            for (case, damaged) in [
                ("empty", Vec::new()),
                ("cut short", bytes[..bytes.len() / 2].to_vec()),
                ("not the right format", b"<!doctype html>".to_vec()),
                ("extra data", [bytes.as_slice(), b"x"].concat()),
            ] {
                broken.insert(name.clone(), damaged);
                assert_error_names(&broken, stocks, method, name, case);
            }
        }
    }
}

#[test]
fn every_film_profile_is_accepted_and_named_when_cut_short() {
    let mut count = 0;
    for entry in std::fs::read_dir(data_dir().join("profiles")).unwrap() {
        let path = entry.unwrap().path();
        let stock = path.file_stem().unwrap().to_str().unwrap();
        load_profile_by_name(&data_dir(), stock).unwrap();

        let name = format!("profiles/{stock}.json");
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.truncate(bytes.len() / 2);
        let error = load_profile_by_name(&Files::from([(name.clone(), bytes)]), stock)
            .expect_err("cut short");
        assert!(error.to_string().contains(&name), "{error}");
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn files_with_missing_values_are_named() {
    let files = required_files(COLOR, HANATOS);

    let mut broken = files.clone();
    broken.insert(neutral_filters::FILE.into(), b"{}".to_vec());
    assert_error_names(&broken, COLOR, HANATOS, neutral_filters::FILE, "no values");

    for stock in [COLOR.0, COLOR.1] {
        let name = format!("profiles/{stock}.json");
        for field in [
            "log_sensitivity",
            "channel_density",
            "base_density",
            "log_exposure",
            "density_curves",
        ] {
            let mut profile: serde_json::Value = serde_json::from_slice(&files[&name]).unwrap();
            profile["data"].as_object_mut().unwrap().remove(field);
            let mut broken = files.clone();
            broken.insert(name.clone(), serde_json::to_vec(&profile).unwrap());
            assert_error_names(&broken, COLOR, HANATOS, &name, field);
        }
    }

    // A damaged header can claim any shape. None may cause a huge allocation.
    let lut = &files[HANATOS2025_FILE];
    for shape in ["(192, 192, 80)", "(999999999, 999999999, 81)"] {
        let header = format!("{{'descr': '<f2', 'fortran_order': False, 'shape': {shape}, }}");
        let mut damaged = b"\x93NUMPY\x01\x00".to_vec();
        damaged.extend((header.len() as u16).to_le_bytes());
        damaged.extend(header.as_bytes());
        damaged.extend(&lut[lut.len() - 192 * 192 * 81 * 2..]);
        let mut broken = files.clone();
        broken.insert(HANATOS2025_FILE.into(), damaged);
        assert_error_names(&broken, COLOR, HANATOS, HANATOS2025_FILE, shape);
    }
}
