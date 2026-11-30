//! Checks the GPU, then starts the editor on one WebGPU device.

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
use eframe::wgpu;
use wasm_bindgen::prelude::*;

use crate::app::App;

#[wasm_bindgen(module = "/web/gpu.js")]
extern "C" {
    #[wasm_bindgen(js_name = checkGpu, catch)]
    async fn check_gpu() -> Result<JsValue, JsValue>;
}

const STOPPED: &str = "The editor stopped because of an unexpected error. Reload the page. \
    If it happens again with the same photo, the editor cannot open that photo.";

pub fn start() {
    std::panic::set_hook(Box::new(|_| show_message(STOPPED)));
    wasm_bindgen_futures::spawn_local(async {
        match run().await {
            Ok(()) => element("message").set_attribute("hidden", "").unwrap(),
            Err(message) => show_message(&message),
        }
    });
}

async fn run() -> Result<(), String> {
    let gpu = check_gpu()
        .await
        .map_err(|error| format!("The browser could not check the GPU: {error:?}"))?;
    match gpu.as_string().as_deref() {
        Some("ok") => {}
        Some("fallback") if cfg!(feature = "software-gpu") => {}
        Some("fallback") => {
            return Err(
                "The browser is using a slow software GPU, so the editor cannot run. \
                Turn on hardware acceleration in the browser's settings, or use a computer \
                with a supported GPU."
                    .into(),
            );
        }
        Some("no-adapter") => {
            return Err(
                "The browser supports WebGPU but found no GPU that it can use, so the \
                editor cannot run. Turn on hardware acceleration in the browser's settings, \
                or update your graphics driver."
                    .into(),
            );
        }
        _ => {
            return Err(
                "This page needs WebGPU, which is not available here. Use a current \
                version of Chrome or Edge, or Safari 26. The page's address must start with \
                https:// or be on localhost."
                    .into(),
            );
        }
    }

    let canvas: web_sys::HtmlCanvasElement = element("editor").unchecked_into();
    // This is the only GPU device that the page creates. The adapter request
    // uses the same power preference as the check above.
    let mut gpu = WgpuSetupCreateNew::default();
    gpu.instance_descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
    gpu.power_preference = wgpu::PowerPreference::HighPerformance;
    let options = eframe::WebOptions {
        wgpu_options: WgpuConfiguration {
            wgpu_setup: gpu.into(),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::WebRunner::new()
        .start(canvas, options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
        .await
        .map_err(|error| format!("The editor could not start on this GPU: {error:?}"))
}

/// Show a message in place of the editor.
fn show_message(text: &str) {
    let message = element("message");
    message.set_text_content(Some(text));
    let _ = message.remove_attribute("hidden");
}

/// An element that index.html always has.
pub fn element(id: &str) -> web_sys::Element {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .expect("the page has this element")
}
