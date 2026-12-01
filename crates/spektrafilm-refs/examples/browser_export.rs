#[cfg(not(target_family = "wasm"))]
use std::path::Path;

use spektrafilm_core::params::{GlareParams, GrainParams};
use spektrafilm_refs::case::{CaseSpec, find_case};

fn export_case(full_size: bool) -> CaseSpec {
    let mut case = find_case("all_effects_128_4p5").expect("repeatable effects case");
    case.params.camera.film_format_mm = 35.0;
    if full_size {
        case.width = 7728;
        case.height = 5152;
        case.params.film_render.grain = GrainParams::default();
        case.params.print_render.glare = GlareParams::default();
    }
    case
}

#[cfg(not(target_family = "wasm"))]
fn main() -> anyhow::Result<()> {
    let output = std::env::args_os().nth(1).expect("reference output path");
    let case = export_case(false);
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let rendered = spektrafilm_refs::engine::render_case(&case, &data)?;
    spektrafilm_refs::refs_file::write(Path::new(&output), &rendered.image.data)
}

#[cfg(target_family = "wasm")]
fn main() {}

#[cfg(all(target_family = "wasm", feature = "browser-export-threads"))]
pub use wasm_bindgen_rayon::init_thread_pool;

#[cfg(target_family = "wasm")]
mod browser {
    use std::collections::HashMap;

    use js_sys::{Array, Function, Uint8Array};
    use spektrafilm_core::neutral_filters;
    use spektrafilm_core::spectral_service::HANATOS2025_FILE;
    use spektrafilm_gpu::cpu_backend::CpuBackend;
    use spektrafilm_refs::{case, compare, engine, refs_file};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = console, js_name = error)]
        fn report_panic(message: &str);
    }

    #[wasm_bindgen]
    pub struct Export {
        data: HashMap<String, Vec<u8>>,
    }

    #[wasm_bindgen]
    impl Export {
        #[wasm_bindgen(constructor)]
        pub fn new(files: Array) -> Result<Self, JsValue> {
            std::panic::set_hook(Box::new(|panic| report_panic(&panic.to_string())));
            let case = super::export_case(false);
            let names = [
                format!("profiles/{}.json", case.film),
                format!("profiles/{}.json", case.print),
                neutral_filters::FILE.into(),
                HANATOS2025_FILE.into(),
            ];
            if files.length() != names.len() as u32 {
                return Err("wrong number of film data files".into());
            }
            let data = names
                .into_iter()
                .zip(files.iter().map(|bytes| Uint8Array::new(&bytes).to_vec()))
                .collect();
            Ok(Self { data })
        }

        pub fn threads(&self) -> usize {
            rayon::current_num_threads()
        }

        pub fn render(
            &self,
            reference: Option<Vec<u8>>,
            progress: &Function,
        ) -> Result<String, JsValue> {
            let observe = |stage: &str| {
                progress
                    .call2(&JsValue::UNDEFINED, &stage.into(), &wasm_bindgen::memory())
                    .expect("record export progress");
            };
            let case = super::export_case(reference.is_none());
            observe("prepare");
            let pipeline =
                engine::build_pipeline(&case, &self.data).map_err(|error| error.to_string())?;
            observe("decoded_input");
            let input = case::input_image(&case);
            let image = pipeline.process_with_stage_observer(input, &CpuBackend, observe);
            observe("verify_output");
            if (image.width, image.height) != (case.width, case.height)
                || image.data.len() != case.width as usize * case.height as usize * 3
            {
                return Err("wrong output dimensions".into());
            }

            if let Some(reference) = reference {
                let reference = refs_file::decode_image(
                    "native f64 reference",
                    &reference,
                    case.width,
                    case.height,
                )
                .map_err(|error| error.to_string())?;
                let views = [reference.as_slice(), image.data.as_slice()]
                    .map(|data| compare::ImageView::new(case.width, case.height, data));
                let [reference, candidate] = views.map(|view| view.expect("image dimensions"));
                let report = compare::compare_pixels(reference, candidate, 1, u16::MAX)
                    .map_err(|error| error.to_string())?;
                let failures = report.failure_reasons();
                if !failures.is_empty() {
                    return Err(failures.join(", ").into());
                }
            }

            // Consume the whole output without transferring a full f64 image.
            let mut checksum = 0u64;
            for value in image.data {
                if !value.is_finite() {
                    return Err("non-finite output".into());
                }
                checksum = checksum.rotate_left(5) ^ value.to_bits();
            }
            observe("complete");
            Ok(format!("{checksum:016x}"))
        }
    }
}
