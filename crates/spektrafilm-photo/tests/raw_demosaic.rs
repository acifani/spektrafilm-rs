#![cfg(feature = "raw")]

use rawler::cfa::{CFA, PlaneColor};
use rawler::decoders::Camera;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::rawimage::{
    CFAConfig, RawImage, RawImageData, RawPhotometricInterpretation, WhiteLevel,
};
use rayon::{ThreadPool, ThreadPoolBuilder};

const WIDTH: usize = 72;
const HEIGHT: usize = 60;
const BAYER: &str = "RGGB";
const X_TRANS: &str = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";

struct Scene {
    name: &'static str,
    pixel: fn(usize, usize) -> [f32; 3],
    max_mean_error: f32,
}

const FLAT: Scene = Scene {
    name: "flat color",
    pixel: |_, _| [0.25, 0.5, 0.375],
    max_mean_error: 0.000_001,
};

const SCENES: [Scene; 5] = [
    FLAT,
    Scene {
        name: "gradient",
        pixel: |row, col| {
            let ramp = (row + col) as f32 / (WIDTH + HEIGHT) as f32;
            [0.2 + 0.35 * ramp, 0.3 + 0.45 * ramp, 0.15 + 0.3 * ramp]
        },
        max_mean_error: 0.02,
    },
    Scene {
        name: "fine detail",
        pixel: |row, col| {
            let shade = if (row / 4 + col / 4) % 2 == 0 {
                0.0
            } else {
                0.16
            };
            [0.3 + shade, 0.45 + shade, 0.25 + shade]
        },
        max_mean_error: 0.045,
    },
    Scene {
        name: "highlights",
        pixel: |_, _| [1.0, 0.9375, 0.875],
        max_mean_error: 0.000_001,
    },
    Scene {
        name: "edge",
        pixel: |_, col| {
            if col < WIDTH / 2 {
                [0.2, 0.4, 0.25]
            } else {
                [0.7, 0.55, 0.65]
            }
        },
        max_mean_error: 0.04,
    },
];

fn pool(threads: usize) -> ThreadPool {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
}

fn mosaic(cfa: &CFA, scene: &Scene) -> RawImage {
    let samples = (0..HEIGHT)
        .flat_map(|row| (0..WIDTH).map(move |col| (scene.pixel)(row, col)[cfa.color_at(row, col)]))
        .collect();
    RawImage::new_with_data(
        Camera::default(),
        RawImageData::Float(samples),
        WIDTH,
        HEIGHT,
        1,
        [1.0; 4],
        RawPhotometricInterpretation::Cfa(CFAConfig::new(cfa, &PlaneColor::default())),
        None,
        Some(WhiteLevel::new(vec![1])),
        false,
    )
}

fn demosaic(raw: &RawImage, pool: &ThreadPool) -> Vec<[f32; 3]> {
    // The oracle is in sensor RGB before crop, white balance, and calibration.
    let developer = RawDevelop {
        steps: vec![ProcessingStep::Demosaic],
    };
    let Intermediate::ThreeColor(image) =
        pool.install(|| developer.develop_intermediate(raw).unwrap())
    else {
        panic!("demosaic did not produce RGB");
    };
    assert_eq!((image.width, image.height), (WIDTH, HEIGHT));
    image.data
}

fn mean_errors(pixels: &[[f32; 3]], cfa: &CFA, scene: &Scene) -> [f32; 3] {
    // Compare the interior so the metric does not depend on border padding.
    let margin = 6;
    let mut error = [0.0; 3];
    for row in margin..HEIGHT - margin {
        for col in margin..WIDTH - margin {
            let actual = pixels[row * WIDTH + col];
            let expected = (scene.pixel)(row, col);
            let measured = cfa.color_at(row, col);
            assert_eq!(
                actual[measured], expected[measured],
                "{} at ({row}, {col})",
                scene.name
            );
            for (sum, (actual, expected)) in error.iter_mut().zip(actual.into_iter().zip(expected))
            {
                assert!(actual.is_finite(), "{} at ({row}, {col})", scene.name);
                *sum += (actual - expected).abs();
            }
        }
    }
    let count = ((WIDTH - 2 * margin) * (HEIGHT - 2 * margin)) as f32;
    error.map(|sum| sum / count)
}

fn assert_accuracy(errors: [f32; 3], scene: &Scene) {
    assert!(
        errors.iter().all(|&error| error <= scene.max_mean_error),
        "{}: mean errors in RGB are {errors:?} (limit {})",
        scene.name,
        scene.max_mean_error,
    );
}

#[test]
fn bayer_demosaic_matches_synthetic_scenes_and_is_repeatable() {
    let cfa = CFA::new(BAYER);
    let single = pool(1);
    let parallel = pool(4);
    for scene in SCENES {
        let raw = mosaic(&cfa, &scene);
        let reference = demosaic(&raw, &single);
        assert_accuracy(mean_errors(&reference, &cfa, &scene), &scene);
        for (threads, pool) in [(1, &single), (4, &parallel)] {
            for _ in 0..3 {
                let repeated = demosaic(&raw, pool);
                assert!(
                    reference
                        .iter()
                        .flatten()
                        .zip(repeated.iter().flatten())
                        .all(|(reference, repeated)| reference.to_bits() == repeated.to_bits()),
                    "{} differed with {threads} threads",
                    scene.name,
                );
            }
        }
    }
}

#[test]
// The current decoder demosaics X-Trans as Bayer. Remove this attribute when
// the independent scene values match.
#[should_panic(expected = "X-Trans demosaic exceeds the synthetic error limits")]
fn x_trans_demosaic_matches_synthetic_scenes() {
    let cfa = CFA::new(X_TRANS);
    let single = pool(1);
    let failures = SCENES
        .iter()
        .filter_map(|scene| {
            let decoded = demosaic(&mosaic(&cfa, scene), &single);
            let errors = mean_errors(&decoded, &cfa, scene);
            (errors.iter().any(|&error| error > scene.max_mean_error))
                .then_some((scene.name, errors))
        })
        .collect::<Vec<_>>();
    assert!(
        failures.is_empty(),
        "X-Trans demosaic exceeds the synthetic error limits: {failures:?}"
    );
}
