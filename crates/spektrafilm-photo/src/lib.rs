use std::fs::File;
use std::io::{Cursor, ErrorKind, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

pub use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::rawsource::RawSource;
use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{Scalar, from_f32, srgb_decode};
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
    #[error("could not read photo file: {0}")]
    ReadFile(#[source] std::io::Error),
    #[error("photo file changed size while reading")]
    FileSizeChanged,
    #[error("encoded photo exceeds the {budget_bytes}-byte input limit")]
    EncodedPhotoTooLarge { budget_bytes: u64 },
    #[error("could not detect raster photo format: {0}")]
    DetectRaster(#[source] std::io::Error),
    #[error("unsupported raster photo format: {0}")]
    UnsupportedRaster(#[source] ImageError),
    #[error("raster photo exceeds the {budget_bytes}-byte decoding memory budget")]
    RasterTooLarge { budget_bytes: u64 },
    #[error("could not decode raster photo: {0}")]
    DecodeRaster(#[source] ImageError),
    #[error("could not decode RAW file: {0}")]
    DecodeRaw(#[source] rawler::RawlerError),
    #[error("could not allocate decoded photo samples: {0}")]
    AllocateSamples(#[source] std::collections::TryReserveError),
    #[error("RAW file dimensions exceed the supported range")]
    RawDimensionsTooLarge,
    #[error("could not develop RAW file: {0}")]
    DevelopRaw(#[source] rawler::RawlerError),
    #[error("could not develop RAW file: unsupported or damaged sensor data")]
    InvalidRawDevelopment,
}

/// Decodes file bytes without applying orientation to the pixels.
pub fn decode_photo(bytes: Vec<u8>, format: PhotoFormat) -> Result<DecodedPhoto, PhotoLoadError> {
    let budget_bytes = PHOTO_MEMORY_BUDGET;
    decode_with_budget(bytes, format, budget_bytes)
}

/// Decodes a photo from a newly opened file.
pub fn decode_photo_file(file: File, format: PhotoFormat) -> Result<DecodedPhoto, PhotoLoadError> {
    let budget_bytes = PHOTO_MEMORY_BUDGET;
    decode_file_with_budget(file, format, budget_bytes)
}

fn decode_file_with_budget(
    file: File,
    format: PhotoFormat,
    budget_bytes: u64,
) -> Result<DecodedPhoto, PhotoLoadError> {
    let len = file.metadata().map_err(PhotoLoadError::ReadFile)?.len();
    let bytes = read_photo_bytes(file, len, budget_bytes)?;
    decode_with_budget(bytes, format, budget_bytes)
}

const PHOTO_MEMORY_BUDGET: u64 = 16 * 1024 * 1024 * 1024;

fn read_photo_bytes(
    mut reader: impl Read,
    len: u64,
    budget_bytes: u64,
) -> Result<Vec<u8>, PhotoLoadError> {
    if len > budget_bytes.min(isize::MAX as u64) {
        return Err(PhotoLoadError::EncodedPhotoTooLarge { budget_bytes });
    }
    let len =
        usize::try_from(len).map_err(|_| PhotoLoadError::EncodedPhotoTooLarge { budget_bytes })?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|error| PhotoLoadError::ReadFile(std::io::Error::other(error)))?;
    bytes.resize(len, 0);
    reader
        .read_exact(&mut bytes)
        .map_err(PhotoLoadError::ReadFile)?;
    match reader.read_exact(&mut [0]) {
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(bytes),
        Err(error) => Err(PhotoLoadError::ReadFile(error)),
        Ok(()) => Err(PhotoLoadError::FileSizeChanged),
    }
}

fn decode_with_budget(
    bytes: Vec<u8>,
    format: PhotoFormat,
    budget_bytes: u64,
) -> Result<DecodedPhoto, PhotoLoadError> {
    let decode_budget = budget_bytes
        .checked_sub(bytes.capacity() as u64)
        .ok_or(PhotoLoadError::EncodedPhotoTooLarge { budget_bytes })?;
    let (codec, color_space) = match format {
        PhotoFormat::Raw => return decode_raw(bytes),
        PhotoFormat::Png => (Some(ImageFormat::Png), PhotoColorSpace::LinearSrgb),
        PhotoFormat::Tiff => (Some(ImageFormat::Tiff), PhotoColorSpace::Unspecified),
        PhotoFormat::OtherRaster(codec) => (codec, PhotoColorSpace::Unspecified),
    };

    let too_large = || PhotoLoadError::RasterTooLarge { budget_bytes };
    let decode_error = |error| match error {
        ImageError::Limits(_) => too_large(),
        ImageError::Unsupported(_) => PhotoLoadError::UnsupportedRaster(error),
        _ => PhotoLoadError::DecodeRaster(error),
    };

    // PNG needs its internal limit before the decoder is constructed.
    let mut limits = Limits::default();
    limits.max_alloc = Some(decode_budget);
    let mut reader = ImageReader::new(Cursor::new(bytes));
    reader.limits(limits);
    if let Some(codec) = codec {
        reader.set_format(codec);
    }
    let reader = reader
        .with_guessed_format()
        .map_err(PhotoLoadError::DetectRaster)?;
    let is_tiff = reader.format() == Some(ImageFormat::Tiff);
    let mut decoder = reader.into_decoder().map_err(decode_error)?;
    if !raster_buffers_fit(
        decoder.dimensions(),
        decoder.total_bytes(),
        decode_budget,
        budget_bytes,
        is_tiff,
    ) {
        return Err(too_large());
    }
    if is_tiff {
        // The image decoder accounts for its internal TIFF buffer, but the caller also allocates its output.
        let mut tiff_limits = Limits::default();
        tiff_limits.max_alloc = Some(decode_budget - decoder.total_bytes());
        decoder.set_limits(tiff_limits).map_err(decode_error)?;
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let rgb = DynamicImage::from_decoder(decoder)
        .map_err(decode_error)?
        .into_rgb32f();
    let (width, height) = rgb.dimensions();
    let samples = rgb.into_raw().into_par_iter();
    let mut data = Vec::new();
    data.try_reserve_exact(samples.len())
        .map_err(PhotoLoadError::AllocateSamples)?;
    data.resize(samples.len(), Scalar::default());
    data.par_iter_mut().zip(samples).for_each(|(out, v)| {
        *out = match color_space {
            PhotoColorSpace::LinearSrgb => srgb_decode(from_f32(v)),
            PhotoColorSpace::Unspecified => from_f32(v),
        };
    });
    Ok(DecodedPhoto {
        image: ImageBuf::from_data(width, height, data),
        color_space,
        orientation,
    })
}

fn raster_buffers_fit(
    (width, height): (u32, u32),
    decoded_bytes: u64,
    decoder_budget: u64,
    budget_bytes: u64,
    is_tiff: bool,
) -> bool {
    if decoded_bytes
        .checked_mul(if is_tiff { 3 } else { 2 })
        .is_none_or(|bytes| bytes > decoder_budget)
    {
        return false;
    }
    let samples = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(3));
    let Some(samples) = samples else {
        return false;
    };
    // The decoder and file bytes are dropped before conversion. RGB32F
    // overlaps with the original decoded pixels or the Scalar output.
    samples
        .checked_mul(size_of::<f32>() as u64)
        .zip(samples.checked_mul(size_of::<Scalar>() as u64))
        .and_then(|(rgb_bytes, scalar_bytes)| {
            if rgb_bytes > isize::MAX as u64
                || scalar_bytes > isize::MAX as u64
                || decoded_bytes > isize::MAX as u64
            {
                return None;
            }
            rgb_bytes.checked_add(decoded_bytes.max(scalar_bytes))
        })
        .is_some_and(|peak_bytes| peak_bytes <= budget_bytes)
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
        image: developed_image(pixels)?,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_native_raw_over_the_encoded_budget() {
        let file = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
        let result = decode_file_with_budget(file, PhotoFormat::Raw, 1);
        let Err(error) = result else {
            panic!("expected an encoded size error");
        };
        assert!(
            matches!(
                error,
                PhotoLoadError::EncodedPhotoTooLarge { budget_bytes: 1 }
            ),
            "expected an encoded size error, got {error:?}",
        );
    }

    #[test]
    fn rejects_raw_bytes_over_the_encoded_budget() {
        let result = decode_with_budget(b"photo".to_vec(), PhotoFormat::Raw, 1);
        let Err(error) = result else {
            panic!("expected an encoded size error");
        };
        assert!(
            matches!(
                error,
                PhotoLoadError::EncodedPhotoTooLarge { budget_bytes: 1 }
            ),
            "expected an encoded size error, got {error:?}",
        );
    }

    #[test]
    fn rejects_encoded_input_over_budget_before_reading() {
        let mut input = Cursor::new(b"photo");
        let result = read_photo_bytes(&mut input, 5, 4);
        assert!(
            matches!(
                result,
                Err(PhotoLoadError::EncodedPhotoTooLarge { budget_bytes: 4 })
            ),
            "expected a size error, got {result:?}",
        );
        assert_eq!(input.position(), 0);
    }

    #[test]
    fn accepts_encoded_input_at_the_budget() {
        let bytes = read_photo_bytes(Cursor::new(b"photo"), 5, 5).unwrap();
        assert_eq!(bytes, b"photo");
    }

    #[test]
    fn rejects_input_that_grows_without_reading_the_full_file() {
        let mut input = Cursor::new(b"photo plus extra bytes");
        let result = read_photo_bytes(&mut input, 5, 5);
        assert!(
            matches!(result, Err(PhotoLoadError::FileSizeChanged)),
            "expected a size-change error, got {result:?}",
        );
        assert_eq!(input.position(), 6);
    }

    #[test]
    fn reports_input_that_ends_early() {
        let result = read_photo_bytes(Cursor::new(b"photo"), 6, 6);
        assert!(
            matches!(result, Err(PhotoLoadError::ReadFile(ref error)) if error.kind() == std::io::ErrorKind::UnexpectedEof),
            "expected an early EOF error, got {result:?}",
        );
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn raster_budget_fits_large_float_tiffs() {
        for (width, height) in [(12_000, 8_500), (15_000, 10_000)] {
            let decoded_bytes = u64::from(width) * u64::from(height) * 3 * 4;
            assert!(raster_buffers_fit(
                (width, height),
                decoded_bytes,
                PHOTO_MEMORY_BUDGET - decoded_bytes,
                PHOTO_MEMORY_BUDGET,
                true,
            ));
        }
    }

    #[test]
    fn raster_budget_checks_decoder_and_conversion_boundaries() {
        let decoded_bytes = 3;
        let conversion_bytes = 3 * (size_of::<f32>() + size_of::<Scalar>()) as u64;
        assert!(raster_buffers_fit(
            (1, 1),
            decoded_bytes,
            decoded_bytes * 2,
            conversion_bytes,
            false,
        ));
        assert!(!raster_buffers_fit(
            (1, 1),
            decoded_bytes,
            decoded_bytes * 2 - 1,
            conversion_bytes,
            false,
        ));
        assert!(!raster_buffers_fit(
            (1, 1),
            decoded_bytes,
            decoded_bytes * 2,
            conversion_bytes - 1,
            false,
        ));
    }

    #[test]
    fn raster_budget_rejects_overflowing_sizes() {
        assert!(!raster_buffers_fit(
            (u32::MAX, u32::MAX),
            u64::MAX,
            u64::MAX,
            u64::MAX,
            true,
        ));
        assert!(!raster_buffers_fit(
            (1, 1),
            u64::MAX,
            u64::MAX,
            u64::MAX,
            true
        ));
    }

    #[test]
    fn single_strip_tiff_fits_its_decoder_budget() {
        let mut encoded = Cursor::new(Vec::new());
        DynamicImage::ImageRgb32F(image::Rgb32FImage::new(8, 8))
            .write_to(&mut encoded, ImageFormat::Tiff)
            .unwrap();
        let bytes = encoded.into_inner();
        let budget = bytes.capacity() as u64 + 3 * 8 * 8 * 3 * 4;
        let photo = decode_with_budget(bytes, PhotoFormat::Tiff, budget).unwrap();
        assert_eq!((photo.image.width, photo.image.height), (8, 8));
    }

    #[test]
    fn rejects_tiff_and_png_that_exceed_the_raster_budget() {
        let budget_bytes = 1_000;
        for (format, codec) in [
            (PhotoFormat::Tiff, ImageFormat::Tiff),
            (PhotoFormat::Png, ImageFormat::Png),
        ] {
            let mut encoded = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(8, 8)
                .write_to(&mut encoded, codec)
                .unwrap();

            let result = decode_with_budget(encoded.into_inner(), format, budget_bytes);
            assert!(
                matches!(
                    result,
                    Err(PhotoLoadError::RasterTooLarge {
                        budget_bytes: 1_000
                    })
                ),
                "{format:?} should report a raster memory budget error",
            );
        }
    }
}
