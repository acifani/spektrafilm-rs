#![cfg(feature = "raw")]

use rawler::decoders::Camera;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::imgop::matrix::multiply;
use rawler::imgop::xyz::{Illuminant, XYZ_TO_SRGB_D65};
use rawler::rawimage::{RawImage, RawImageData, RawPhotometricInterpretation, WhiteLevel};

fn calibrated_pixel(camera_rgb: [f32; 3]) -> [f32; 3] {
    // Red in this camera includes one quarter green. The inverse gives
    // red = (4 * camera_red - camera_green) / 3.
    let srgb_to_camera = [[0.75, 0.25, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let xyz_to_camera = multiply(&srgb_to_camera, &XYZ_TO_SRGB_D65);
    let mut camera = Camera::default();
    camera.color_matrix.insert(
        Illuminant::D65,
        xyz_to_camera.into_iter().flatten().collect(),
    );
    let raw = RawImage::new_with_data(
        camera,
        RawImageData::Float(camera_rgb.to_vec()),
        3,
        1,
        3,
        [1.0; 4],
        RawPhotometricInterpretation::LinearRaw,
        None,
        Some(WhiteLevel::new(vec![1; 3])),
        false,
    );
    let developer = RawDevelop {
        steps: vec![ProcessingStep::Calibrate],
    };
    let Intermediate::ThreeColor(image) = developer.develop_intermediate(&raw).unwrap() else {
        panic!("calibration did not produce RGB");
    };
    image.data[0]
}

#[test]
fn raw_color_conversion_preserves_in_gamut_samples() {
    let output = calibrated_pixel([0.375, 0.75, 0.5]);
    assert!(close(output, [0.25, 0.75, 0.5]), "{output:?}");
}

#[test]
#[should_panic(expected = "RAW color conversion changed a negative channel")]
fn raw_color_conversion_preserves_negative_samples() {
    let output = calibrated_pixel([0.09375, 0.75, 0.5]);
    assert!(
        close(output, [-0.125, 0.75, 0.5]),
        "RAW color conversion changed a negative channel: {output:?}"
    );
}

#[test]
#[should_panic(expected = "RAW color conversion changed a highlight")]
fn raw_color_conversion_preserves_highlights() {
    let output = calibrated_pixel([0.875, 0.125, 0.5]);
    assert!(
        close(output, [1.125, 0.125, 0.5]),
        "RAW color conversion changed a highlight: {output:?}"
    );
}

fn close(actual: [f32; 3], expected: [f32; 3]) -> bool {
    assert!(actual.iter().all(|sample| sample.is_finite()));
    actual
        .into_iter()
        .zip(expected)
        .all(|(a, b)| (a - b).abs() <= 0.000_1)
}
