use std::path::{Path, PathBuf};
use std::sync::Mutex;

use eframe::wgpu;
use eframe::{egui, egui_wgpu};
use params::RuntimeParams;
use wasm_bindgen::prelude::*;

mod spektrafilm_model {
    pub mod diffusion {
        pub struct DiffusionFilter<'a> {
            pub family: &'a str,
            pub strength: f64,
            pub spatial_scale: f64,
            pub halo_warmth: f64,
            pub core_intensity: f64,
            pub core_size: f64,
            pub halo_intensity: f64,
            pub halo_size: f64,
            pub bloom_intensity: f64,
            pub bloom_size: f64,
        }
    }
}

mod params {
    include!(concat!(env!("OUT_DIR"), "/params.rs"));
}

mod profile {
    use serde::Deserialize;
    use std::path::Path;
    include!(concat!(env!("OUT_DIR"), "/dev_time.rs"));

    #[derive(Clone, Deserialize)]
    pub struct Info {
        pub name: Option<String>,
        #[serde(rename = "type")]
        pub film_type: String,
        pub support: String,
        pub stage: String,
        pub target_print: Option<String>,
    }
    pub struct Data {
        pub development_time: Vec<f64>,
    }
    pub struct Profile {
        pub info: Info,
        pub data: Data,
    }
    impl Profile {
        pub fn is_positive(&self) -> bool {
            self.info.film_type == "positive"
        }
    }
    #[derive(Deserialize)]
    pub struct Entry {
        pub stock: String,
        pub info: Info,
        pub dev: Option<Vec<f64>>,
    }
    pub fn index() -> Vec<Entry> {
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/index.json"))).unwrap()
    }
    pub fn load_profile_by_name(_: &Path, stock: &str) -> Result<Profile, String> {
        let e = index().into_iter().find(|e| e.stock == stock).ok_or("missing")?;
        Ok(Profile { info: e.info, data: Data { development_time: e.dev.unwrap_or_default() } })
    }
}

fn profile_dev_times(d: &Path, stock: &str) -> Vec<f64> {
    profile::load_profile_by_name(d, stock).map(|p| p.data.development_time).unwrap_or_default()
}

static PICKED: Mutex<Option<String>> = Mutex::new(None);
static SCOPES: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

fn report(kind: &str, message: &str) {
    if let Ok(events) = js_sys::Reflect::get(&js_sys::global(), &"__eguiEvents".into())
        && let Some(events) = events.dyn_ref::<js_sys::Array>()
        && events.length() < 50
    {
        events.push(&serde_json::json!({ "kind": kind, "message": message }).to_string().into());
    }
}

fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

fn page_hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

const MEASURE_MS: f64 = 10_000.0;

struct Measure {
    start: f64,
    last: f64,
    intervals: Vec<f64>,
    hidden: bool,
    pattern_changes: u32,
    path: usize,
    path_changed: bool,
}

fn rank(sorted: &[f64], q: f64) -> f64 {
    let i = (q * sorted.len() as f64).ceil() as usize;
    sorted[i.clamp(1, sorted.len()) - 1]
}

/// Same call shape as native rfd, but the result can only arrive later.
mod rfd {
    use super::*;
    pub struct FileDialog;
    impl FileDialog {
        pub fn new() -> Self {
            Self
        }
        pub fn add_filter(self, _: &str, _: &[&str]) -> Self {
            self
        }
        pub fn pick_file(self) -> Option<PathBuf> {
            let doc = web_sys::window()?.document()?;
            let input: web_sys::HtmlInputElement = doc.create_element("input").ok()?.dyn_into().ok()?;
            input.set_type("file");
            let i2 = input.clone();
            let cb = Closure::once_into_js(move || {
                if let Some(f) = i2.files().and_then(|l| l.get(0)) {
                    *PICKED.lock().unwrap() = Some(format!("picked one file, {} bytes (name not kept, contents not read)", f.size()));
                }
            });
            input.set_onchange(Some(cb.unchecked_ref()));
            input.click();
            None
        }
    }
}

struct StubBackend(String);
impl StubBackend {
    fn name(&self) -> &str {
        &self.0
    }
}

struct NativeTex {
    id: egui::TextureId,
    size: egui::Vec2,
}
impl NativeTex {
    fn id(&self) -> egui::TextureId {
        self.id
    }
    fn size_vec2(&self) -> egui::Vec2 {
        self.size
    }
}

struct Gpu {
    pipeline: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    storage: wgpu::Texture,
    copy_to: Option<wgpu::Texture>,
    id: egui::TextureId,
}

const SIZE: wgpu::Extent3d = wgpu::Extent3d { width: 1920, height: 1080, depth_or_array_layers: 1 };

const PATHS: [(&str, &str); 3] = [
    ("direct", "1. Direct unorm texture (colours expected to look too light)"),
    ("srgbview", "2. Direct, through an sRGB view"),
    ("copy", "3. GPU copy to an sRGB texture"),
];

impl Gpu {
    fn new(rs: &egui_wgpu::RenderState, mode: &str) -> Self {
        let d = &rs.device;
        let srgb = wgpu::TextureFormat::Rgba8UnormSrgb;
        let unorm = wgpu::TextureFormat::Rgba8Unorm;
        let tex = |label, format, usage, view_formats: &[wgpu::TextureFormat]| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: SIZE,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats,
            })
        };
        use wgpu::TextureUsages as T;
        let vf: &[wgpu::TextureFormat] = if mode == "srgbview" { &[srgb] } else { &[] };
        let storage = tex("storage", unorm, T::STORAGE_BINDING | T::TEXTURE_BINDING | T::COPY_SRC, vf);
        let copy_to = (mode == "copy").then(|| tex("display", srgb, T::COPY_DST | T::TEXTURE_BINDING, &[]));
        let shown = match (&copy_to, mode) {
            (Some(t), _) => t.create_view(&Default::default()),
            (None, "srgbview") => storage.create_view(&wgpu::TextureViewDescriptor {
                label: Some("srgb view"),
                format: Some(srgb),
                usage: Some(T::TEXTURE_BINDING),
                ..Default::default()
            }),
            _ => storage.create_view(&Default::default()),
        };
        let id = rs.renderer.write().register_native_texture(d, &shown, wgpu::FilterMode::Nearest);
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = d.create_shader_module(wgpu::include_wgsl!("pattern.wgsl"));
        let pipeline = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let sv = storage.create_view(&Default::default());
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sv) },
            ],
        });
        Self { pipeline, bind, uniform, storage, copy_to, id }
    }

    fn run(&self, rs: &egui_wgpu::RenderState, time: f32, ev: f32, scale: f32) {
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&time.to_le_bytes());
        bytes[4..8].copy_from_slice(&ev.to_le_bytes());
        bytes[8..12].copy_from_slice(&scale.to_le_bytes());
        rs.queue.write_buffer(&self.uniform, 0, &bytes);
        let mut enc = rs.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.dispatch_workgroups(SIZE.width.div_ceil(8), SIZE.height.div_ceil(8), 1);
        }
        if let Some(t) = &self.copy_to {
            enc.copy_texture_to_texture(self.storage.as_image_copy(), t.as_image_copy(), SIZE);
        }
        rs.queue.submit([enc.finish()]);
    }
}

struct App {
    backend: StubBackend,
    data_dir: PathBuf,
    films: Vec<ProfileEntry>,
    papers: Vec<ProfileEntry>,
    film_name: String,
    print_name: String,
    film_dev_times: Vec<f64>,
    print_dev_times: Vec<f64>,
    params: RuntimeParams,
    image_path: Option<PathBuf>,
    output_image: Option<()>,
    export_job: Option<()>,
    last_render_ms: f32,
    last_pipeline_build_ms: f32,
    last_input_clone_ms: f32,
    last_scale_ms: f32,
    last_preview_ms: f32,
    last_worker_total_ms: f32,
    status: String,
    dirty: bool,
    zoom: f32,
    pan: egui::Vec2,
    gpu: Vec<Gpu>,
    path: usize,
    scale: f32,
    measure: Option<Measure>,
    result: serde_json::Value,
    adapter: serde_json::Value,
    last_pattern: (f32, f32),
    frames: u64,
    dirty_count: u64,
}

include!(concat!(env!("OUT_DIR"), "/panel.rs"));

impl App {
    fn load_image_from_path(&mut self, _: &Path) {}
    fn save_dialog(&mut self) {}
    fn export_dialog(&mut self, _: &egui::Context) {}
    fn cancel_export(&mut self) {}

    fn new(cc: &eframe::CreationContext<'_>, rs: &egui_wgpu::RenderState) -> Self {
        let _ = cc;
        let (mut films, mut papers) = (Vec::new(), Vec::new());
        for e in profile::index() {
            let paper = e.info.support == "paper" || e.info.stage == "printing";
            let entry = ProfileEntry { display: e.info.name.unwrap_or_else(|| e.stock.clone()), stock: e.stock };
            if paper { papers.push(entry) } else { films.push(entry) }
        }
        films.sort_by(|a, b| a.display.cmp(&b.display));
        papers.sort_by(|a, b| a.display.cmp(&b.display));
        let d = &rs.device;
        d.on_uncaptured_error(Box::new(|e| report("uncaptured GPU error", &e.to_string())));
        d.set_device_lost_callback(|r, m| report("device lost", &format!("{r:?}: {m}")));
        let info = rs.adapter.get_info();
        let l = d.limits();
        let name = format!("{:?}", info.backend);
        let adapter = serde_json::json!({
            "backend": name,
            "note": "wgpu 24 leaves every other adapter field blank on web",
            "target_format": format!("{:?}", rs.target_format),
            "device_max_texture_dimension_2d": l.max_texture_dimension_2d,
            "device_max_storage_buffer_binding_size": l.max_storage_buffer_binding_size,
            "device_max_compute_invocations_per_workgroup": l.max_compute_invocations_per_workgroup,
        });
        let gpu = PATHS
            .iter()
            .map(|(key, _)| {
                d.push_error_scope(wgpu::ErrorFilter::Validation);
                let g = Gpu::new(rs, key);
                g.run(rs, 0.0, 0.0, 1.0);
                let scope = d.pop_error_scope();
                wasm_bindgen_futures::spawn_local(async move {
                    let text = scope.await.map_or("no validation error".into(), |e| e.to_string());
                    SCOPES.lock().unwrap().push((*key, text));
                });
                g
            })
            .collect();
        Self {
            backend: StubBackend(name),
            data_dir: PathBuf::new(),
            film_name: pick_default_stock(&films, "kodak_gold_200"),
            print_name: pick_default_stock(&papers, "kodak_portra_endura"),
            films,
            papers,
            film_dev_times: vec![],
            print_dev_times: vec![],
            params: RuntimeParams::default(),
            image_path: None,
            output_image: None,
            export_job: None,
            last_render_ms: 0.0,
            last_pipeline_build_ms: 0.0,
            last_input_clone_ms: 0.0,
            last_scale_ms: 0.0,
            last_preview_ms: 0.0,
            last_worker_total_ms: 0.0,
            status: "engine stubbed".into(),
            dirty: false,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            gpu,
            path: 0,
            scale: 1.0,
            measure: None,
            result: serde_json::Value::Null,
            adapter,
            last_pattern: (0.0, 1.0),
            frames: 0,
            dirty_count: 0,
        }
    }
}

impl App {
    fn sample(&mut self) {
        let now = now_ms();
        let flag = js_sys::global();
        let key = JsValue::from("__eguiMeasure");
        if js_sys::Reflect::get(&flag, &key).is_ok_and(|v| v.is_truthy()) {
            let _ = js_sys::Reflect::set(&flag, &key, &JsValue::FALSE);
            self.result = serde_json::json!({ "state": "running" });
            self.measure = Some(Measure {
                start: now, last: now, intervals: Vec::new(), hidden: page_hidden(),
                pattern_changes: 0, path: self.path, path_changed: false,
            });
            return;
        }
        let pattern = (self.params.camera.exposure_compensation_ev as f32, self.scale);
        let changed = pattern != self.last_pattern;
        self.last_pattern = pattern;
        let Some(m) = &mut self.measure else { return };
        m.intervals.push(now - m.last);
        m.last = now;
        m.hidden |= page_hidden();
        m.pattern_changes += changed as u32;
        m.path_changed |= m.path != self.path;
        if now - m.start < MEASURE_MS {
            return;
        }
        let mut v = std::mem::take(&mut m.intervals);
        v.sort_by(f64::total_cmp);
        self.result = serde_json::json!({
            "state": "done",
            "what": "CPU-side intervals between eframe update() calls. NOT GPU time. NOT proof of the 100 ms slider target.",
            "samples": v.len(),
            "median_ms": rank(&v, 0.5),
            "p95_ms": rank(&v, 0.95),
            "max_ms": v[v.len() - 1],
            "duration_ms": now - m.start,
            "display_path": PATHS[m.path].0,
            "display_path_changed_during_run": m.path_changed,
            "frames_where_pattern_slider_or_EV_changed": m.pattern_changes,
            "page_was_hidden_during_run": m.hidden,
            "texture": [SIZE.width, SIZE.height],
            "build": "release wasm, no wasm-opt",
        });
        self.measure = None;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.frames += 1;
        self.sample();
        if std::mem::take(&mut self.dirty) {
            self.dirty_count += 1;
        }
        if let Some(s) = PICKED.lock().unwrap().take() {
            self.status = s;
        }
        if let Some(rs) = frame.wgpu_render_state() {
            let ev = self.params.camera.exposure_compensation_ev as f32;
            self.gpu[self.path].run(rs, ctx.input(|i| i.time) as f32, ev, self.scale);
        }
        egui::SidePanel::right("controls").resizable(false).exact_width(340.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.controls_panel(ui, ctx));
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label(format!("Backend: {}. Frame {}.", self.backend.name(), self.frames));
            ui.add(egui::Slider::new(&mut self.scale, 0.25..=4.0).text("Pattern scale"));
            for (i, (_, label)) in PATHS.iter().enumerate() {
                ui.radio_value(&mut self.path, i, *label);
            }
            let size = egui::vec2(SIZE.width as f32, SIZE.height as f32);
            let tex = NativeTex { id: self.gpu[self.path].id, size };
            self.draw_preview_with_zoom(ui, &tex);
        });
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.status = format!("dropped one file, path={:?}, bytes={:?} (name not kept)",
                f.path.is_some(), f.bytes.map(|b| b.len()));
        }
        if self.frames % 30 == 1 {
            let scopes: serde_json::Map<String, serde_json::Value> = SCOPES.lock().unwrap()
                .iter().map(|(k, v)| (k.to_string(), v.clone().into())).collect();
            let state = serde_json::json!({
                "frames": self.frames,
                "control_changes": self.dirty_count,
                "adapter": self.adapter,
                "display_path": PATHS[self.path].0,
                "pattern_scale": self.scale,
                "ev": self.params.camera.exposure_compensation_ev,
                "pixels_per_point": ctx.pixels_per_point(),
                "texture": [SIZE.width, SIZE.height],
                "setup_validation": scopes,
                "frame_intervals": self.result,
            });
            let _ = js_sys::Reflect::set(&js_sys::global(), &"__eguiState".into(), &state.to_string().into());
        }
        ctx.request_repaint();
    }
}

pub fn start() {
    eframe::WebLogger::init(log::LevelFilter::Warn).ok();
    std::panic::set_hook(Box::new(|info| report("panic", &info.to_string())));
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window().unwrap().document().unwrap().get_element_by_id("app").unwrap()
            .dyn_into::<web_sys::HtmlCanvasElement>().unwrap();
        let mut setup = egui_wgpu::WgpuSetupCreateNew::default();
        setup.instance_descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
        let options = eframe::WebOptions {
            wgpu_options: egui_wgpu::WgpuConfiguration { wgpu_setup: setup.into(), ..Default::default() },
            ..Default::default()
        };
        let creator: eframe::AppCreator<'static> = Box::new(|cc| {
            let rs = cc.wgpu_render_state.as_ref().ok_or("eframe gave no wgpu render state")?;
            let backend = rs.adapter.get_info().backend;
            if backend != wgpu::Backend::BrowserWebGpu {
                return Err(format!("expected BrowserWebGpu, got {backend:?}").into());
            }
            Ok(Box::new(App::new(cc, rs)))
        });
        if let Err(e) = eframe::WebRunner::new().start(canvas, options, creator).await {
            report("eframe start failed", &e.as_string().unwrap_or_else(|| format!("{e:?}")));
        }
    });
}
