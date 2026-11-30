//! The editor's interface.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;
use js_sys::{Promise, Uint8Array};
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_photo::DecodedPhoto;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::film::{self, Film};
use crate::photo;
use crate::start::element;

#[wasm_bindgen(module = "/web/data.js")]
extern "C" {
    #[wasm_bindgen(js_name = fetchData)]
    fn fetch_data(name: &str) -> Promise;
}

/// Longest side of the plain preview, in pixels.
const MAX_PREVIEW_SIDE: usize = 2048;

const ERROR_FILL: egui::Color32 = egui::Color32::from_rgb(110, 24, 24);

/// The file that the person chose last. Choosing another file replaces it, so
/// an older file that finishes loading later is ignored.
#[derive(Default)]
struct Chosen {
    number: u32,
    event: Option<Event>,
}

enum Event {
    Reading(String),
    Read(String, Result<Vec<u8>, String>),
}

enum State {
    Empty,
    Reading(String),
    /// The bytes have arrived. Decoding blocks the page, so it waits until the
    /// next update and lets this state appear first.
    Decoding(String, Vec<u8>),
    Open(Box<OpenPhoto>),
    Failed(String),
}

struct OpenPhoto {
    name: String,
    /// The decoded input for the film engine.
    photo: DecodedPhoto,
    /// The plain preview of `photo`.
    preview: egui::TextureHandle,
    /// How long decoding and preparing the preview blocked the page.
    open_ms: f64,
}

/// The film simulation. It does not depend on whether a photo is open.
enum FilmState {
    Loading,
    /// The files have arrived. Preparing the film blocks the page, so it waits
    /// until the next update and lets this state appear first.
    Preparing {
        files: film::Files,
        load_ms: f64,
    },
    Ready {
        film: Box<Film>,
        load_ms: f64,
        /// How long preparing the film blocked the page.
        prepare_ms: f64,
    },
    Failed(String),
}

impl FilmState {
    fn status(&self) -> String {
        match self {
            Self::Loading => "Loading the film data…".into(),
            Self::Preparing { .. } => "Preparing the film…".into(),
            Self::Ready {
                film,
                load_ms,
                prepare_ms,
            } => format!(
                "Film ready: {}. Loaded in {load_ms:.0} ms, prepared in {prepare_ms:.0} ms",
                film.name()
            ),
            Self::Failed(error) => {
                format!("The film look is not available. {error}. Reload the page to try again.")
            }
        }
    }
}

type LoadedFiles = Rc<RefCell<Option<Result<film::Files, String>>>>;

pub struct App {
    input: web_sys::HtmlInputElement,
    chosen: Rc<RefCell<Chosen>>,
    state: State,
    /// The edit settings. Exposure is `camera.exposure_compensation_ev`.
    params: RuntimeParams,
    film: FilmState,
    loaded_files: LoadedFiles,
    load_start: f64,
    /// Last text given to screen readers, which cannot read the canvas.
    announced: String,
    announced_film: String,
    _on_change: Closure<dyn FnMut()>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let input: web_sys::HtmlInputElement = element("file").unchecked_into();
        let chosen = Rc::new(RefCell::new(Chosen::default()));
        let on_change = Closure::new({
            let (input, chosen, ctx) = (input.clone(), chosen.clone(), cc.egui_ctx.clone());
            move || {
                let Some(file) = input.files().and_then(|files| files.get(0)) else {
                    return;
                };
                // Let the person choose the same file again.
                input.set_value("");
                let number = {
                    let mut chosen = chosen.borrow_mut();
                    chosen.number += 1;
                    chosen.event = Some(Event::Reading(file.name()));
                    chosen.number
                };
                ctx.request_repaint();
                let (chosen, ctx) = (chosen.clone(), ctx.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    let bytes = read(&file).await;
                    let mut chosen = chosen.borrow_mut();
                    if chosen.number == number {
                        chosen.event = Some(Event::Read(file.name(), bytes));
                        ctx.request_repaint();
                    }
                });
            }
        });
        input.set_onchange(Some(on_change.as_ref().unchecked_ref()));

        let load_start = now_ms();
        let loaded_files = LoadedFiles::default();
        wasm_bindgen_futures::spawn_local({
            let (loaded_files, ctx) = (loaded_files.clone(), cc.egui_ctx.clone());
            async move {
                let files = load_film_files().await;
                *loaded_files.borrow_mut() = Some(files);
                ctx.request_repaint();
            }
        });
        Self {
            input,
            chosen,
            state: State::Empty,
            params: RuntimeParams::default(),
            film: FilmState::Loading,
            loaded_files,
            load_start,
            announced: String::new(),
            announced_film: String::new(),
            _on_change: on_change,
        }
    }

    fn advance(&mut self, ctx: &egui::Context) {
        let event = self.chosen.borrow_mut().event.take();
        self.state = match (event, std::mem::replace(&mut self.state, State::Empty)) {
            (Some(Event::Reading(name)), _) => State::Reading(name),
            (Some(Event::Read(name, Ok(bytes))), _) => {
                ctx.request_repaint();
                State::Decoding(name, bytes)
            }
            (Some(Event::Read(name, Err(error))), _) => State::Failed(failure(&name, &error)),
            (None, State::Decoding(name, bytes)) => open(ctx, name, bytes),
            (None, state) => state,
        };
    }

    fn advance_film(&mut self, ctx: &egui::Context) {
        let loaded = self.loaded_files.borrow_mut().take();
        self.film = match (
            loaded,
            std::mem::replace(&mut self.film, FilmState::Loading),
        ) {
            (Some(Ok(files)), _) => {
                ctx.request_repaint();
                let load_ms = now_ms() - self.load_start;
                FilmState::Preparing { files, load_ms }
            }
            (Some(Err(error)), _) => FilmState::Failed(error),
            (None, FilmState::Preparing { files, load_ms }) => {
                let copies: Vec<film::Files> = (0..5).map(|_| files.clone()).collect();
                let start = now_ms();
                let first = Film::new(files, &self.params);
                let mut text = format!("TIMING first {:.2}; full", now_ms() - start);
                if let Ok(film) = &first {
                    let mut params = self.params.clone();
                    for (i, files) in copies.into_iter().enumerate() {
                        params.camera.exposure_compensation_ev = i as f32 - 1.5;
                        let start = now_ms();
                        let full = Film::new(files, &params).map(|film| film.pipeline);
                        text += &format!(" {:.2}", now_ms() - start);
                        drop(full);
                    }
                    let mut pipeline = film.pipeline.clone();
                    text += "; update";
                    for i in 0..10 {
                        let start = now_ms();
                        pipeline.set_exposure_compensation(i as f32 * 0.3 - 1.4);
                        text += &format!(" {:.3}", now_ms() - start);
                    }
                    let start = now_ms();
                    let copy = pipeline.clone();
                    text += &format!(
                        "; clone {:.2} {}",
                        now_ms() - start,
                        copy.print_exposure_factor()
                    );
                }
                element("message").set_text_content(Some(&text));
                match first {
                    Ok(film) => FilmState::Ready {
                        film: Box::new(film),
                        load_ms,
                        prepare_ms: now_ms() - start,
                    },
                    Err(error) => FilmState::Failed(format!("Could not prepare the film: {error}")),
                }
            }
            (None, film) => film,
        };
    }

    fn status(&self) -> String {
        match &self.state {
            State::Empty => "Open a PNG or TIFF photo. It stays on this computer.".into(),
            State::Reading(name) | State::Decoding(name, _) => format!("Opening {name}…"),
            State::Open(open) => format!(
                "{}: {} × {} pixels, opened in {:.0} ms",
                open.name, open.photo.image.width, open.photo.image.height, open.open_ms
            ),
            State::Failed(error) => error.clone(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.advance(ctx);
        self.advance_film(ctx);
        let status = self.status();
        let film_status = self.film.status();

        egui::TopBottomPanel::top("controls").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open photo…").clicked() {
                    self.input.click();
                }
                if !matches!(self.state, State::Failed(_)) {
                    ui.label(&status);
                }
            });
        });
        egui::TopBottomPanel::bottom("film").show(ctx, |ui| {
            if matches!(self.film, FilmState::Failed(_)) {
                show_error(ui, &film_status);
            } else {
                ui.label(&film_status);
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| match &self.state {
            State::Open(open) => {
                ui.strong("Original photo. The film look is not applied yet.");
                if let Some(warning) = &open.photo.warning {
                    ui.colored_label(ui.visuals().warn_fg_color, warning);
                }
                ui.add(
                    egui::Image::new(&open.preview)
                        .fit_to_original_size(1.0 / ctx.pixels_per_point())
                        .max_size(ui.available_size()),
                );
            }
            State::Failed(error) => show_error(ui, error),
            State::Empty | State::Reading(_) | State::Decoding(..) => {}
        });

        let announcement = match &self.state {
            State::Open(open) => match &open.photo.warning {
                Some(warning) => format!("{status}. {warning}"),
                None => status,
            },
            _ => status,
        };
        announce("status", &mut self.announced, announcement);
        announce("film-status", &mut self.announced_film, film_status);
    }
}

fn show_error(ui: &mut egui::Ui, error: &str) {
    egui::Frame::new()
        .fill(ERROR_FILL)
        .inner_margin(12)
        .show(ui, |ui| ui.colored_label(egui::Color32::WHITE, error));
}

/// Give changed text to screen readers.
fn announce(id: &str, announced: &mut String, text: String) {
    if *announced != text {
        element(id).set_text_content(Some(&text));
        *announced = text;
    }
}

/// Download the film data files at the same time.
async fn load_film_files() -> Result<film::Files, String> {
    // Creating every `JsFuture` first also handles every failed download.
    let downloads = film::required_files().map(|name| {
        let download = JsFuture::from(fetch_data(&name));
        (name, download)
    });
    let mut files = film::Files::new();
    for (name, download) in downloads {
        let bytes = download.await.map_err(|error| {
            let reason = error.dyn_ref::<js_sys::Error>().map_or_else(
                || "unknown error".into(),
                |error| String::from(error.message()),
            );
            format!("Could not download {name}: {reason}")
        })?;
        files.insert(name, Uint8Array::new(&bytes).to_vec());
    }
    Ok(files)
}

fn open(ctx: &egui::Context, name: String, bytes: Vec<u8>) -> State {
    let start = now_ms();
    let photo = match photo::open(&name, bytes) {
        Ok(photo) => photo,
        Err(error) => return State::Failed(failure(&name, &error)),
    };
    let preview = photo::preview(&photo, MAX_PREVIEW_SIDE);
    let preview = ctx.load_texture(
        "photo preview",
        egui::ColorImage::from_rgb(preview.size, &preview.rgb),
        egui::TextureOptions::LINEAR,
    );
    State::Open(Box::new(OpenPhoto {
        name,
        photo,
        preview,
        open_ms: now_ms() - start,
    }))
}

fn failure(name: &str, error: &str) -> String {
    format!("Could not open {name}: {error}.")
}

async fn read(file: &web_sys::File) -> Result<Vec<u8>, String> {
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| "the browser could not read the file")?;
    let array = Uint8Array::new(&buffer);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(array.length() as usize)
        .map_err(|_| "the file is too large")?;
    bytes.resize(array.length() as usize, 0);
    array.copy_to(&mut bytes);
    Ok(bytes)
}

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}
