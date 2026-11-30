use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::rawsource::RawSource;
use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{Scalar, from_f32};

use crate::{DecodedPhoto, Orientation, PhotoColorSpace, PhotoLoadError};

pub(crate) fn decode_raw(bytes: Vec<u8>) -> Result<DecodedPhoto, PhotoLoadError> {
    let source = RawSource::new_from_shared_vec(Arc::new(bytes));
    let params = RawDecodeParams::default();
    let raw = rawler::decode(&source, &params).map_err(PhotoLoadError::DecodeRaw)?;
    let orientation = Orientation::from_exif(raw.orientation.to_u16() as u8)
        .filter(|orientation| *orientation != Orientation::NoTransforms)
        .or_else(|| raw_exif_orientation(&source, &params))
        .unwrap_or(Orientation::NoTransforms);
    let mut developer = RawDevelop::default();
    developer
        .steps
        .retain(|step| !matches!(step, ProcessingStep::SRgb));
    let pixels = catch_unwind(AssertUnwindSafe(|| developer.develop_intermediate(&raw)))
        .map_err(|_| PhotoLoadError::InvalidRawDevelopment)?
        .map_err(PhotoLoadError::DevelopRaw)?;
    Ok(DecodedPhoto {
        image: developed_image(pixels)?,
        color_space: PhotoColorSpace::LinearSrgb,
        orientation,
        warning: None,
    })
}

fn raw_exif_orientation(source: &RawSource, params: &RawDecodeParams) -> Option<Orientation> {
    // Metadata is optional. Keep a decoder panic in this separate lookup from
    // making a file with successfully decoded pixels unloadable.
    let value = catch_unwind(AssertUnwindSafe(|| {
        rawler::get_decoder(source)
            .ok()?
            .raw_metadata(source, params)
            .ok()?
            .exif
            .orientation
    }))
    .ok()??;
    Orientation::from_exif(u8::try_from(value).ok()?)
}

fn developed_image(pixels: Intermediate) -> Result<ImageBuf, PhotoLoadError> {
    let dimensions = pixels.dim();
    let (width, height) = (dimensions.w, dimensions.h);
    let width_u32 = u32::try_from(width).map_err(|_| PhotoLoadError::RawDimensionsTooLarge)?;
    let height_u32 = u32::try_from(height).map_err(|_| PhotoLoadError::RawDimensionsTooLarge)?;
    let count = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(3))
        .ok_or(PhotoLoadError::RawDimensionsTooLarge)?;
    let mut data = Vec::new();
    data.try_reserve_exact(count)
        .map_err(PhotoLoadError::AllocateSamples)?;
    data.resize(count, Scalar::default());
    let output = data.par_chunks_exact_mut(3);
    let linear_sample = |v: f32| from_f32(v.max(0.0));
    match pixels {
        Intermediate::Monochrome(p) => output
            .zip(p.data.par_iter())
            .for_each(|(out, &v)| out.fill(linear_sample(v))),
        Intermediate::ThreeColor(p) => output
            .zip(p.data.par_iter())
            .for_each(|(out, &px)| out.copy_from_slice(&px.map(linear_sample))),
        Intermediate::FourColor(p) => output.zip(p.data.par_iter()).for_each(|(out, px)| {
            out.copy_from_slice(&[px[0], px[1], px[2]].map(linear_sample));
        }),
    }
    Ok(ImageBuf::from_data(width_u32, height_u32, data))
}
