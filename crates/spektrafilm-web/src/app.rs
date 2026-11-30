//! The editor's interface.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;
use js_sys::Uint8Array;
use spektrafilm_photo::DecodedPhoto;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::photo;
use crate::start::element;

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

pub struct App {
    input: web_sys::HtmlInputElement,
    chosen: Rc<RefCell<Chosen>>,
    state: State,
    /// Last text given to screen readers, which cannot read the canvas.
    announced: String,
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
        Self {
            input,
            chosen,
            state: State::Empty,
            announced: String::new(),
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
        let status = self.status();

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
            State::Failed(error) => {
                egui::Frame::new()
                    .fill(ERROR_FILL)
                    .inner_margin(12)
                    .show(ui, |ui| ui.colored_label(egui::Color32::WHITE, error));
            }
            State::Empty | State::Reading(_) | State::Decoding(..) => {}
        });

        let announcement = match &self.state {
            State::Open(open) => match &open.photo.warning {
                Some(warning) => format!("{status}. {warning}"),
                None => status,
            },
            _ => status,
        };
        if self.announced != announcement {
            element("status").set_text_content(Some(&announcement));
            self.announced = announcement;
        }
    }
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
