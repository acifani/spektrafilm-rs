//! Checks the GPU, then starts the editor on one WebGPU device.

use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
use eframe::wgpu;
use spektrafilm_gpu::wgpu_backend::WgpuBackend;
use wasm_bindgen::prelude::*;

use crate::app::{App, MAX_PREVIEW_SIDE};
use crate::film_preview::FilmPreview;

#[wasm_bindgen(module = "/web/gpu.js")]
extern "C" {
    #[wasm_bindgen(js_name = checkGpu, catch)]
    async fn check_gpu() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = waitForLoss)]
    async fn wait_for_loss() -> JsValue;
}

/// The first limit of the GPU that is too low for the film engine.
static LOW_LIMIT: OnceLock<String> = OnceLock::new();

const STOPPED: &str = "The editor stopped because of an unexpected error. Reload the page. \
    If it happens again with the same photo, the editor cannot open that photo.";

pub fn start() {
    std::panic::set_hook(Box::new(|_| {
        // A lost device can cause a panic. Its own message says more.
        if !element("message").has_attribute("data-lost") {
            show_message(STOPPED);
        }
    }));
    wasm_bindgen_futures::spawn_local(async {
        match run().await {
            _ if element("message").has_attribute("data-lost") => {}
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
    gpu.device_descriptor = Arc::new(|adapter| {
        let needed = WgpuBackend::requirements(MAX_PREVIEW_SIDE, MAX_PREVIEW_SIDE);
        needed.limits.check_limits_with_fail_fn(
            &adapter.limits(),
            true,
            |name, needed, available| {
                let _ = LOW_LIMIT.set(format!(
                    "This computer's GPU is too limited, so the editor cannot run. The editor \
                    needs {name} to be {needed}, but the GPU allows {available}."
                ));
            },
        );
        wgpu::DeviceDescriptor {
            label: Some("editor"),
            required_features: needed.features,
            required_limits: needed.limits,
            memory_hints: wgpu::MemoryHints::default(),
        }
    });
    let options = eframe::WebOptions {
        wgpu_options: WgpuConfiguration {
            wgpu_setup: gpu.into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let runner = eframe::WebRunner::new();
    let app_runner = runner.clone();
    let create_app: eframe::AppCreator<'static> = Box::new(move |cc| {
        let state = cc.wgpu_render_state.clone().ok_or("WebGPU did not start")?;
        let engine = WgpuBackend::from_device(state.device.clone(), state.queue.clone());
        let engine = Rc::new(engine);
        stop_when_lost(app_runner, engine.clone());
        Ok(Box::new(App::new(cc, FilmPreview::new(engine, state))))
    });
    let result = runner.start(canvas, options, create_app).await;
    if let Some(error) = LOW_LIMIT.get() {
        runner.destroy();
        return Err(error.clone());
    }
    result.map_err(|error| format!("The editor could not start on this GPU: {error:?}"))
}

/// When the GPU device is lost, replace the editor with a message. Without the
/// device, the editor cannot draw anything.
fn stop_when_lost(runner: eframe::WebRunner, engine: Rc<WgpuBackend>) {
    wasm_bindgen_futures::spawn_local(async move {
        let reason = wait_for_loss().await.as_string().unwrap_or_default();
        let _ = element("message").set_attribute("data-lost", "");
        show_message(&format!(
            "The editor stopped because the browser lost its connection to the GPU \
            ({reason}). Reload the page and open your photo again."
        ));
        engine.report_device_lost(&reason);
        runner.destroy();
    });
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
