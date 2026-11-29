use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

pub use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader};
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::rawsource::RawSource;
use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f32, srgb_decode};
use thiserror::Error;

/// The caller's format hint. Raster signatures take precedence for codec
/// selection. A PNG hint also selects sRGB transfer decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoFormat {
    Raw,
    Png,
    Tiff,
    OtherRaster(Option<ImageFormat>),
}

impl PhotoFormat {
    pub fn from_extension(extension: &str) -> Self {
        match extension.to_lowercase().as_str() {
            "png" => Self::Png,
            "tif" | "tiff" => Self::Tiff,
            "dng" | "cr2" | "cr3" | "nef" | "nrw" | "arw" | "srf" | "sr2" | "raf" | "orf"
            | "rw2" | "pef" | "ptx" | "srw" | "x3f" | "iiq" | "3fr" | "ari" | "bay" | "crw"
            | "dcr" | "drf" | "erf" | "fff" | "k25" | "kdc" | "mef" | "mos" | "mrw" | "rwl" => {
                Self::Raw
            }
            _ => Self::OtherRaster(ImageFormat::from_extension(extension)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoColorSpace {
    LinearSrgb,
    /// The decoder leaves the samples as read. The caller chooses how to interpret them.
    Unspecified,
}

pub struct DecodedPhoto {
    pub image: ImageBuf,
    pub color_space: PhotoColorSpace,
    /// The transform declared by the file, or no transform if none can be read.
    pub orientation: Orientation,
}

#[derive(Debug, Error)]
pub enum PhotoLoadError {
    #[error("could not detect raster photo format: {0}")]
    DetectRaster(#[source] std::io::Error),
    #[error("unsupported raster photo format: {0}")]
    UnsupportedRaster(#[source] ImageError),
    #[error("could not decode raster photo: {0}")]
    DecodeRaster(#[source] ImageError),
    #[error("could not decode RAW file: {0}")]
    DecodeRaw(#[source] rawler::RawlerError),
    #[error("could not develop RAW file: {0}")]
    DevelopRaw(#[source] rawler::RawlerError),
    #[error("could not develop RAW file: unsupported or damaged sensor data")]
    InvalidRawDevelopment,
}

/// Decodes file bytes without applying orientation to the pixels.
pub fn decode_photo(bytes: Vec<u8>, format: PhotoFormat) -> Result<DecodedPhoto, PhotoLoadError> {
    let (codec, color_space) = match format {
        PhotoFormat::Raw => return decode_raw(bytes),
        PhotoFormat::Png => (Some(ImageFormat::Png), PhotoColorSpace::LinearSrgb),
        PhotoFormat::Tiff => (Some(ImageFormat::Tiff), PhotoColorSpace::Unspecified),
        PhotoFormat::OtherRaster(codec) => (codec, PhotoColorSpace::Unspecified),
    };

    let mut reader = ImageReader::new(Cursor::new(bytes));
    if let Some(codec) = codec {
        reader.set_format(codec);
    }
    let mut reader = reader
        .with_guessed_format()
        .map_err(PhotoLoadError::DetectRaster)?;
    // A large float TIFF can exceed the image crate's default allocation cap.
    reader.no_limits();
    let mut decoder = reader.into_decoder().map_err(raster_decode_error)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let rgb = DynamicImage::from_decoder(decoder)
        .map_err(raster_decode_error)?
        .into_rgb32f();
    let (width, height) = rgb.dimensions();
    let samples = rgb.into_raw().into_par_iter();
    let data = match color_space {
        PhotoColorSpace::LinearSrgb => samples.map(|v| srgb_decode(from_f32(v))).collect(),
        PhotoColorSpace::Unspecified => samples.map(from_f32).collect(),
    };
    Ok(DecodedPhoto {
        image: ImageBuf::from_data(width, height, data),
        color_space,
        orientation,
    })
}

fn raster_decode_error(error: ImageError) -> PhotoLoadError {
    match error {
        ImageError::Unsupported(_) => PhotoLoadError::UnsupportedRaster(error),
        _ => PhotoLoadError::DecodeRaster(error),
    }
}

fn decode_raw(bytes: Vec<u8>) -> Result<DecodedPhoto, PhotoLoadError> {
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
        image: developed_image(pixels),
        color_space: PhotoColorSpace::LinearSrgb,
        orientation,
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

fn developed_image(pixels: Intermediate) -> ImageBuf {
    let linear_sample = |v: f32| from_f32(v.max(0.0));
    match pixels {
        Intermediate::Monochrome(pixels) => ImageBuf::from_data(
            pixels.width as u32,
            pixels.height as u32,
            pixels
                .data
                .par_iter()
                .flat_map_iter(|&v| [linear_sample(v); 3])
                .collect(),
        ),
        Intermediate::ThreeColor(pixels) => ImageBuf::from_data(
            pixels.width as u32,
            pixels.height as u32,
            pixels
                .data
                .par_iter()
                .flat_map_iter(|px| px.map(linear_sample))
                .collect(),
        ),
        Intermediate::FourColor(pixels) => ImageBuf::from_data(
            pixels.width as u32,
            pixels.height as u32,
            pixels
                .data
                .par_iter()
                .flat_map_iter(|px| [px[0], px[1], px[2]].map(linear_sample))
                .collect(),
        ),
    }
}
