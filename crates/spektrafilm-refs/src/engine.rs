//! f64 rendering of the engine cases.
//!
//! Rendering uses `CpuBackend` directly. It never calls `select_backend`, so a
//! reference can not silently come from a GPU backend.

use anyhow::{Context, Result, anyhow, bail};
use spektrafilm_core::data_source::DataSource;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile;
use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_math::image::ImageBuf;

use crate::case::{CaseSpec, input_image};

pub struct RenderedCase {
    /// Full runtime params after pipeline calibration. This is what the
    /// manifest records and what a check compares against.
    pub params: RuntimeParams,
    pub image: ImageBuf,
}

/// Build the pipeline for one case. Its `params` are the full runtime params
/// after calibration, so they can be checked without rendering.
pub fn build_pipeline<D: DataSource + ?Sized>(case: &CaseSpec, data: &D) -> Result<Pipeline> {
    let film = profile::load_profile_by_name(data, case.film)
        .with_context(|| format!("loading film profile {:?} for {}", case.film, case.name))?;
    let print = profile::load_profile_by_name(data, case.print)
        .with_context(|| format!("loading print profile {:?} for {}", case.print, case.name))?;
    Pipeline::new_with_spectral(film, print, case.params.clone(), data)
        .map_err(|error| anyhow!("building pipeline for {}: {error}", case.name))
}

/// Render one case with the f64 CPU pipeline.
pub fn render_case<D: DataSource + ?Sized>(case: &CaseSpec, data: &D) -> Result<RenderedCase> {
    let pipeline = build_pipeline(case, data)?;

    let backend = CpuBackend;
    let image = pipeline.process(input_image(case), &backend);
    if image.width != case.width || image.height != case.height {
        bail!(
            "case {} rendered {}x{}, expected {}x{}",
            case.name,
            image.width,
            image.height,
            case.width,
            case.height
        );
    }
    if image.data.len() != (case.width as usize) * (case.height as usize) * 3 {
        bail!("case {} rendered an invalid buffer length", case.name);
    }

    Ok(RenderedCase {
        params: pipeline.params.clone(),
        image,
    })
}
