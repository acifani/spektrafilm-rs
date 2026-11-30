use std::fs::File;
use std::io::{Cursor, ErrorKind, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

pub use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use moxcms::{DataColorSpace, Matrix3d, ToneCurveEvaluator, ToneReprCurve, Vector3d};
use rawler::decoders::RawDecodeParams;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rawler::rawsource::RawSource;
use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{Scalar, from_f32, from_f64, srgb_decode};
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
    LinearProPhotoRgb,
    /// TIFF samples interpreted as linear ProPhoto RGB by default.
    AssumedLinearProPhotoRgb,
}

pub struct DecodedPhoto {
    pub image: ImageBuf,
    pub color_space: PhotoColorSpace,
    /// The transform declared by the file, or no transform if none can be read.
    pub orientation: Orientation,
    pub warning: Option<String>,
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
    let (codec, mut color_space) = match format {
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
    let mut reader = ImageReader::new(Cursor::new(bytes.as_slice()));
    reader.limits(limits);
    if let Some(codec) = codec {
        reader.set_format(codec);
    }
    let reader = reader
        .with_guessed_format()
        .map_err(PhotoLoadError::DetectRaster)?;
    let is_tiff = reader.format() == Some(ImageFormat::Tiff);
    let mut decoder = reader.into_decoder().map_err(decode_error)?;
    let decoded_bytes = decoder.total_bytes();
    if !raster_buffers_fit(
        decoder.dimensions(),
        decoded_bytes,
        decode_budget,
        budget_bytes,
        is_tiff,
    ) {
        return Err(too_large());
    }
    if is_tiff {
        // The image decoder accounts for its internal TIFF buffer, but the caller also allocates its output.
        let mut tiff_limits = Limits::default();
        tiff_limits.max_alloc = Some(decode_budget - decoded_bytes);
        decoder.set_limits(tiff_limits).map_err(decode_error)?;
    }
    let color_type = decoder.color_type();
    let original_color_type = decoder.original_color_type();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let decoded = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    let profile = if is_tiff {
        tiff_profile(&bytes, decode_budget - decoded_bytes)
    } else {
        Ok(None)
    };
    drop(bytes);
    let (transform, mut warning) = tiff_color_transform(profile, color_type, original_color_type);
    let rgb = decoded.into_rgb32f();
    let (width, height) = rgb.dimensions();
    let samples = rgb.into_raw();
    if is_tiff {
        color_space = PhotoColorSpace::AssumedLinearProPhotoRgb;
    }
    let mut data = Vec::new();
    data.try_reserve_exact(samples.len())
        .map_err(PhotoLoadError::AllocateSamples)?;
    data.resize(samples.len(), Scalar::default());
    if let Some(transform) = transform {
        match transform.convert(&samples, &mut data) {
            Ok(()) => color_space = PhotoColorSpace::LinearProPhotoRgb,
            Err(error) => {
                warning = Some(format!("TIFF color profile could not be used ({error})."));
            }
        }
    }
    if color_space != PhotoColorSpace::LinearProPhotoRgb {
        data.par_iter_mut().zip(samples).for_each(|(out, value)| {
            let value = from_f32(value);
            *out = if color_space == PhotoColorSpace::LinearSrgb {
                srgb_decode(value)
            } else {
                value
            };
        });
    }
    Ok(DecodedPhoto {
        image: ImageBuf::from_data(width, height, data),
        color_space,
        orientation,
        warning,
    })
}

fn tiff_profile(bytes: &[u8], budget: u64) -> Result<Option<Vec<u8>>, String> {
    use tiff::tags::{Tag, Type};

    let mut decoder =
        tiff::decoder::Decoder::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let mut ifd = decoder.image_ifd();
    let Some(entry) = ifd.find_entry(Tag::IccProfile) else {
        return Ok(None);
    };
    if !matches!(entry.field_type(), Type::BYTE | Type::UNDEFINED) {
        return Err("unsupported ICC profile field type".into());
    }
    let count = entry.count();
    if count > budget.min(isize::MAX as u64).min(bytes.len() as u64) {
        return Err("ICC profile exceeds the available input or memory budget".into());
    }
    let count = usize::try_from(count).map_err(|error| error.to_string())?;
    let mut profile = Vec::new();
    profile
        .try_reserve_exact(count)
        .map_err(|error| error.to_string())?;
    profile.resize(count, 0);
    match ifd.find_tag_bytes(Tag::IccProfile, &mut profile, 0) {
        Ok(Some(read)) if read == count => Ok(Some(profile)),
        Ok(_) => Err("incomplete ICC profile".into()),
        Err(error) => Err(error.to_string()),
    }
}

enum Curve {
    Linear,
    Encoded(Box<dyn ToneCurveEvaluator + Send + Sync>),
}

impl Curve {
    fn new(curve: &ToneReprCurve) -> Result<Self, String> {
        let linear = match curve {
            ToneReprCurve::Lut(values) => values.is_empty() || values.as_slice() == [256],
            ToneReprCurve::Parametric(values) => matches!(
                values.as_slice(),
                [1.0]
                    | [1.0, 1.0, 0.0]
                    | [1.0, 1.0, 0.0, 0.0]
                    | [1.0, 1.0, 0.0, 1.0, _]
                    | [1.0, 1.0, 0.0, 1.0, _, 0.0, 0.0]
            ),
        };
        if linear {
            return Ok(Self::Linear);
        }
        curve
            .make_linear_evaluator()
            .map(Self::Encoded)
            .map_err(|error| error.to_string())
    }

    fn eval(&self, value: f32) -> Result<f32, &'static str> {
        if !value.is_finite() {
            return Err("non-finite TIFF sample");
        }
        match self {
            Self::Linear => Ok(value),
            Self::Encoded(curve) if (0.0..=1.0).contains(&value) => {
                let result = curve.evaluate_value(value);
                if result.is_finite() {
                    Ok(result)
                } else {
                    Err("invalid tone curve result")
                }
            }
            Self::Encoded(_) => Err("nonlinear tone curve input outside [0, 1]"),
        }
    }
}

enum TiffTransform {
    Rgb {
        curves: [Curve; 3],
        matrix: Matrix3d,
    },
    Gray(Curve),
}

impl TiffTransform {
    fn convert(&self, samples: &[f32], data: &mut [Scalar]) -> Result<(), &'static str> {
        data.par_chunks_exact_mut(3)
            .zip(samples.par_chunks_exact(3))
            .try_for_each(|(out, sample)| {
                match self {
                    Self::Rgb { curves, matrix } => {
                        let linear = Vector3d {
                            v: [
                                f64::from(curves[0].eval(sample[0])?),
                                f64::from(curves[1].eval(sample[1])?),
                                f64::from(curves[2].eval(sample[2])?),
                            ],
                        };
                        let converted = matrix.mul_vector(linear).v.map(from_f64);
                        if converted.iter().any(|value| !value.is_finite()) {
                            return Err("non-finite color transform result");
                        }
                        out.copy_from_slice(&converted);
                    }
                    Self::Gray(curve) => out.fill(from_f32(curve.eval(sample[0])?)),
                }
                Ok(())
            })
    }
}

fn tiff_color_transform(
    profile: Result<Option<Vec<u8>>, String>,
    color_type: image::ColorType,
    original_color_type: image::ExtendedColorType,
) -> (Option<TiffTransform>, Option<String>) {
    let result = profile.and_then(|profile| {
        profile
            .map(|bytes| {
                let source =
                    moxcms::ColorProfile::new_from_slice(&bytes).map_err(|e| e.to_string())?;
                if source.lut_a_to_b_perceptual.is_some()
                    || source.lut_a_to_b_colorimetric.is_some()
                    || source.lut_a_to_b_saturation.is_some()
                {
                    return Err("device-to-PCS LUT profiles are unsupported".into());
                }
                if source.pcs != DataColorSpace::Xyz {
                    return Err("unsupported profile connection space".into());
                }
                let curve = |value: &Option<ToneReprCurve>| {
                    Curve::new(value.as_ref().ok_or("missing tone curve")?)
                };
                match (source.color_space, color_type.channel_count()) {
                    (DataColorSpace::Gray, 1 | 2) => {
                        Ok(TiffTransform::Gray(curve(&source.gray_trc)?))
                    }
                    (DataColorSpace::Rgb, 3 | 4)
                        if !matches!(
                            original_color_type,
                            image::ExtendedColorType::Cmyk8 | image::ExtendedColorType::Cmyk16
                        ) =>
                    {
                        let target_bytes = moxcms::ColorProfile::new_pro_photo_rgb()
                            .encode()
                            .map_err(|e| e.to_string())?;
                        let target = moxcms::ColorProfile::new_from_slice(&target_bytes)
                            .map_err(|e| e.to_string())?;
                        let source_matrix = source.rgb_to_xyz_matrix();
                        if source_matrix.determinant().is_none() {
                            return Err("invalid profile colorants".into());
                        }
                        Ok(TiffTransform::Rgb {
                            curves: [
                                curve(&source.red_trc)?,
                                curve(&source.green_trc)?,
                                curve(&source.blue_trc)?,
                            ],
                            matrix: target.rgb_to_xyz_matrix().inverse().mat_mul(source_matrix),
                        })
                    }
                    _ => Err("unsupported TIFF color layout or color profile".into()),
                }
            })
            .transpose()
    });
    match result {
        Ok(transform) => (transform, None),
        Err(error) => (
            None,
            Some(format!("TIFF color profile could not be used ({error}).")),
        ),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tiff_with_profile(profile: Option<Vec<u8>>, pixel: [u8; 3]) -> Vec<u8> {
        use image::ImageEncoder;
        let mut bytes = Cursor::new(Vec::new());
        let mut encoder = image::codecs::tiff::TiffEncoder::new(&mut bytes);
        if let Some(profile) = profile {
            encoder.set_icc_profile(profile).unwrap();
        }
        encoder
            .write_image(&pixel, 1, 1, image::ExtendedColorType::Rgb8)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn tiff_color_profiles_and_fallback() {
        let absent =
            decode_photo(tiff_with_profile(None, [128, 128, 128]), PhotoFormat::Tiff).unwrap();
        assert_eq!(
            absent.color_space,
            PhotoColorSpace::AssumedLinearProPhotoRgb
        );
        assert!(absent.warning.is_none());
        assert!((absent.image.data[0] as f64 - 128.0 / 255.0).abs() < 0.00001);
        let invalid = decode_photo(
            tiff_with_profile(Some(vec![1, 2, 3]), [128, 128, 128]),
            PhotoFormat::Tiff,
        )
        .unwrap();
        assert!(invalid.warning.is_some());
        assert_eq!(invalid.image.data, absent.image.data);
        let srgb = moxcms::ColorProfile::new_srgb().encode().unwrap();
        let converted = decode_photo(
            tiff_with_profile(Some(srgb), [128, 128, 128]),
            PhotoFormat::Tiff,
        )
        .unwrap();
        assert!(converted.warning.is_none());
        for value in converted.image.data {
            assert!((value as f64 - 0.21586).abs() < 0.002, "{value}");
        }
    }

    #[test]
    fn tiff_srgb_profile_converts_non_neutral_pixel() {
        let profile = moxcms::ColorProfile::new_srgb().encode().unwrap();
        let photo = decode_photo(
            tiff_with_profile(Some(profile), [64, 128, 192]),
            PhotoFormat::Tiff,
        )
        .unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        for (actual, expected) in photo.image.data.iter().zip([0.172491, 0.208435, 0.482455]) {
            assert!(
                (*actual as f64 - expected).abs() < 0.002,
                "{actual} != {expected}"
            );
        }
    }

    #[test]
    fn tiff_with_unreadable_profile_metadata_uses_prophoto_and_warns() {
        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut encoded).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGB8>(1, 1)
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::IccProfile, &[1u16, 2, 3][..])
            .unwrap();
        image.write_data(&[128; 3]).unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert_eq!(photo.color_space, PhotoColorSpace::AssumedLinearProPhotoRgb);
        assert!(photo.warning.unwrap().contains("field type"));
        assert!((photo.image.data[0] as f64 - 128.0 / 255.0).abs() < 0.00001);
    }

    #[test]
    fn gray_tiff_profile_linearizes_gray_samples() {
        use image::ImageEncoder;

        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = image::codecs::tiff::TiffEncoder::new(&mut encoded);
        let profile = moxcms::ColorProfile::new_gray_with_gamma(2.0)
            .encode()
            .unwrap();
        encoder.set_icc_profile(profile).unwrap();
        encoder
            .write_image(&[128], 1, 1, image::ExtendedColorType::L8)
            .unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        for value in photo.image.data {
            assert!((value as f64 - (128.0f64 / 255.0).powi(2)).abs() < 0.002);
        }
    }

    fn prophoto_profile(gammas: [f32; 3]) -> Vec<u8> {
        let mut profile = moxcms::ColorProfile::new_pro_photo_rgb();
        profile.red_trc = Some(moxcms::curve_from_gamma(gammas[0]));
        profile.green_trc = Some(moxcms::curve_from_gamma(gammas[1]));
        profile.blue_trc = Some(moxcms::curve_from_gamma(gammas[2]));
        profile.encode().unwrap()
    }

    fn assert_samples_close(actual: &[Scalar], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (index, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (actual as f64 - expected).abs() < tolerance,
                "sample {index}: {actual} != {expected}"
            );
        }
    }

    #[test]
    fn linear_float_tiff_profile_preserves_extended_range() {
        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut encoded).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGB32Float>(1, 1)
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::IccProfile, &prophoto_profile([1.0; 3])[..])
            .unwrap();
        image.write_data(&[-0.25, 0.5, 1.25]).unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        assert_samples_close(&photo.image.data, &[-0.25, 0.5, 1.25], 0.000001);
    }

    #[test]
    fn rgb16_tiff_profile_preserves_neighboring_samples() {
        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut encoded).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGB16>(2, 1)
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::IccProfile, &prophoto_profile([1.0; 3])[..])
            .unwrap();
        image
            .write_data(&[32768, 32768, 32768, 32769, 32769, 32769])
            .unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        let a = 32768.0 / 65535.0;
        let b = 32769.0 / 65535.0;
        assert_samples_close(&photo.image.data, &[a, a, a, b, b, b], 0.000001);
    }

    #[test]
    fn gray16_tiff_profile_preserves_neighboring_samples() {
        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut encoded).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::Gray16>(2, 1)
            .unwrap();
        let profile = moxcms::ColorProfile::new_gray_with_gamma(2.0)
            .encode()
            .unwrap();
        image
            .encoder()
            .write_tag(tiff::tags::Tag::IccProfile, &profile[..])
            .unwrap();
        image.write_data(&[32768, 32769]).unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        let a = (32768.0f64 / 65535.0).powi(2);
        let b = (32769.0f64 / 65535.0).powi(2);
        assert_samples_close(&photo.image.data, &[a, a, a, b, b, b], 0.000001);
    }

    #[test]
    fn tiff_profile_applies_each_rgb_channel_curve() {
        let mut encoded = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut encoded).unwrap();
        let mut image = encoder
            .new_image::<tiff::encoder::colortype::RGB16>(1, 1)
            .unwrap();
        image
            .encoder()
            .write_tag(
                tiff::tags::Tag::IccProfile,
                &prophoto_profile([1.0, 2.0, 3.0])[..],
            )
            .unwrap();
        image.write_data(&[32768; 3]).unwrap();

        let photo = decode_photo(encoded.into_inner(), PhotoFormat::Tiff).unwrap();
        assert!(photo.warning.is_none(), "{:?}", photo.warning);
        let sample = 32768.0f64 / 65535.0;
        assert_samples_close(
            &photo.image.data,
            &[sample, sample.powi(2), sample.powi(3)],
            0.000001,
        );
    }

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
