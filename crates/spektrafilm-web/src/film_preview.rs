//! Shows the film picture. The engine renders it on the interface's GPU device,
//! and nothing is read back.

use std::cell::RefCell;
use std::rc::Rc;

use eframe::{egui, egui_wgpu, wgpu};
use js_sys::Promise;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_gpu::wgpu_backend::{PreviewTexture, WgpuBackend};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::app::now_ms;
use crate::film::{Film, FilmInput};

#[wasm_bindgen(module = "/web/gpu.js")]
extern "C" {
    #[wasm_bindgen(js_name = workDone)]
    fn work_done() -> Promise;
}

/// What can be shown for the open photo.
pub enum Picture {
    None,
    Ready(Times),
    Failed(String),
}

/// The exposures of a picture, and how long each part of rendering it took, in
/// milliseconds. The first two parts block the page.
#[derive(Clone, Copy)]
pub struct Times {
    pub ev: f32,
    pub print_exposure: f32,
    /// Updating the film for the new settings.
    pub film: f64,
    /// Preparing the engine's input and giving the work to the GPU.
    pub cpu: f64,
    /// From then until the GPU finished.
    pub gpu: f64,
}

struct Render {
    /// The value of `FilmPreview::photo` when the render started.
    photo: u32,
    times: Times,
}

/// The result of a render: how long the GPU took, or an error.
type Finished = Rc<RefCell<Option<Result<f64, String>>>>;

/// Renders one picture at a time, always with the newest settings. While one
/// render is running, any number of changes add up to one more render.
pub struct FilmPreview {
    gpu: Rc<WgpuBackend>,
    render_state: egui_wgpu::RenderState,
    texture: Option<PreviewTexture>,
    texture_id: Option<egui::TextureId>,
    picture: Picture,
    /// Changes with each photo, so a render of an older photo is not shown.
    photo: u32,
    /// The picture does not have the newest settings yet.
    waiting: bool,
    running: Option<Render>,
    finished: Finished,
}

impl FilmPreview {
    pub fn new(gpu: Rc<WgpuBackend>, render_state: egui_wgpu::RenderState) -> Self {
        Self {
            gpu,
            render_state,
            texture: None,
            texture_id: None,
            picture: Picture::None,
            photo: 0,
            waiting: false,
            running: None,
            finished: Finished::default(),
        }
    }

    /// Stop showing the picture, because its photo is no longer open.
    pub fn clear(&mut self) {
        self.photo += 1;
        self.waiting = false;
        self.picture = Picture::None;
    }

    /// Ask for a picture with the newest settings.
    pub fn request(&mut self) {
        self.waiting = true;
    }

    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// True if the picture does not have the newest settings yet.
    pub fn is_updating(&self) -> bool {
        self.waiting || self.running.is_some()
    }

    /// The texture to draw, if there is a picture, and its size in pixels.
    pub fn texture(&self) -> Option<(egui::TextureId, egui::Vec2)> {
        match (&self.picture, self.texture_id, &self.texture) {
            (Picture::Ready(_), Some(id), Some(preview)) => {
                let texture = preview.texture();
                let size = egui::vec2(texture.width() as f32, texture.height() as f32);
                Some((id, size))
            }
            _ => None,
        }
    }

    /// Use the result of the last render, if it has finished.
    pub fn finish(&mut self) {
        let Some(result) = self.finished.borrow_mut().take() else {
            return;
        };
        let Some(Render { photo, mut times }) = self.running.take() else {
            return;
        };
        match result {
            Ok(gpu) if photo == self.photo => {
                times.gpu = gpu;
                self.picture = Picture::Ready(times);
            }
            Ok(_) => {}
            Err(error) => {
                self.remove_texture();
                if photo == self.photo {
                    self.picture = Picture::Failed(error);
                }
            }
        }
    }

    /// If a picture was asked for and none is being rendered, start one. Call
    /// this before anything is drawn, because it can destroy the texture that
    /// was shown before.
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        film: &mut Film,
        input: &FilmInput,
        edits: &RuntimeParams,
    ) {
        if !self.waiting || self.running.is_some() {
            return;
        }
        self.waiting = false;
        match self.submit(ctx, film, input, edits) {
            Ok(times) => {
                let photo = self.photo;
                self.running = Some(Render { photo, times });
            }
            Err(error) => {
                self.remove_texture();
                self.picture = Picture::Failed(error);
            }
        }
    }

    fn submit(
        &mut self,
        ctx: &egui::Context,
        film: &mut Film,
        input: &FilmInput,
        edits: &RuntimeParams,
    ) -> Result<Times, String> {
        let start = now_ms();
        film.update(&input.params(edits))?;
        let updated = now_ms();
        let pending = film
            .pipeline
            .film_chain(&input.image, |chain| {
                self.gpu.start_preview(chain, &mut self.texture)
            })?
            .map_err(|error| error.to_string())?;
        // This covers the work above, but not what is submitted later.
        let done = JsFuture::from(work_done());
        let submitted = now_ms();
        if pending.is_new_texture() {
            self.register_texture();
        }

        let (finished, ctx) = (self.finished.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let result = pending.finish().await;
            let done = done.await;
            *finished.borrow_mut() = Some(match (result, done) {
                (Err(error), _) => Err(error.to_string()),
                (Ok(()), Err(_)) => Err("the GPU did not finish the picture".into()),
                (Ok(()), Ok(_)) => Ok(now_ms() - submitted),
            });
            ctx.request_repaint();
        });
        Ok(Times {
            ev: edits.camera.exposure_compensation_ev,
            print_exposure: edits.enlarger.print_exposure,
            film: updated - start,
            cpu: submitted - updated,
            gpu: 0.0,
        })
    }

    /// Give egui the new texture. The old one is already destroyed.
    fn register_texture(&mut self) {
        let Some(texture) = &self.texture else {
            return;
        };
        let device = &self.render_state.device;
        let filter = wgpu::FilterMode::Linear;
        let mut renderer = self.render_state.renderer.write();
        match self.texture_id {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture(device, texture.view(), filter, id)
            }
            None => {
                let id = renderer.register_native_texture(device, texture.view(), filter);
                self.texture_id = Some(id);
            }
        }
    }

    fn remove_texture(&mut self) {
        if let Some(id) = self.texture_id.take() {
            self.render_state.renderer.write().free_texture(&id);
        }
        self.texture = None;
    }
}
