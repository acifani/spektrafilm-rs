use std::path::Path;

use spektrafilm_core::{neutral_filters::NeutralFilters, params::RuntimeParams, pipeline::Pipeline, profile, spike_vfs};
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_math::{image::ImageBuf, precision::from_f32};

pub fn params(config: &str) -> RuntimeParams {
    let mut p = RuntimeParams::default();
    p.film_render.grain.active = false;
    p.film_render.glare.active = false;
    p.print_render.glare.active = false;
    p.film_render.halation.active = ["spatial", "halation"].contains(&config);
    p.film_render.dir_couplers.active = ["spatial", "dir"].contains(&config);
    if ["bare", "halation", "dir"].contains(&config) {
        p.scanner.unsharp_mask = [0.0, 0.0];
    }
    assert!(["bare", "unsharp", "spatial", "halation", "dir"].contains(&config));
    p
}

pub fn build(film: &str, print: &str, config: &str) -> Result<Pipeline, String> {
    let d = Path::new("data");
    let f = profile::load_profile_by_name(d, film).map_err(|e| e.to_string())?;
    let pr = profile::load_profile_by_name(d, print).map_err(|e| e.to_string())?;
    Pipeline::new_with_spectral(f, pr, params(config), d)
}

pub fn image(input: &[f32], w: u32, h: u32) -> ImageBuf {
    ImageBuf::from_data(w, h, input.iter().map(|&v| from_f32(v)).collect())
}

pub fn render(p: &Pipeline, img: ImageBuf, b: &dyn ComputeBackend) -> Vec<f64> {
    p.process(img, b).data.iter().map(|&v| v as f64).collect()
}

pub fn probe_fs(film: &str, print: &str) -> String {
    let d = Path::new("data");
    let prof = profile::load_profile_by_name(d, film).map(|_| "ok").map_err(|e| e.to_string());
    let nf = NeutralFilters::load(d).lookup(print, &RuntimeParams::default().enlarger.illuminant, film);
    format!("profile={prof:?} neutral_filters={nf:?}")
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = "export function log_panic(s) { console.error('RUST PANIC: ' + s); }")]
    extern "C" {
        fn log_panic(s: &str);
    }

    #[wasm_bindgen(start)]
    pub fn start() {
        std::panic::set_hook(Box::new(|i| log_panic(&i.to_string())));
    }

    #[wasm_bindgen]
    pub fn register(path: &str, bytes: Vec<u8>) {
        super::spike_vfs::register(path, bytes);
    }

    #[wasm_bindgen]
    pub fn probe_fs(film: &str, print: &str) -> String {
        super::probe_fs(film, print)
    }

    #[wasm_bindgen]
    pub struct Sim(super::Pipeline);

    #[wasm_bindgen]
    impl Sim {
        #[wasm_bindgen(constructor)]
        pub fn new(film: &str, print: &str, config: &str) -> Result<Sim, String> {
            super::build(film, print, config).map(Sim)
        }

        pub fn render_cpu(&self, input: &[f32], w: u32, h: u32) -> Vec<f64> {
            super::render(&self.0, super::image(input, w, h), &spektrafilm_gpu::cpu_backend::CpuBackend)
        }

        #[cfg(feature = "wgpu")]
        pub fn render_wgpu_sync(&self, input: &[f32], w: u32, h: u32) -> Option<Vec<f64>> {
            let b = spektrafilm_gpu::wgpu_backend::WgpuBackend::new()?;
            Some(super::render(&self.0, super::image(input, w, h), &b))
        }
    }
}
