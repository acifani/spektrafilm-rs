use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::{ColorType, ImageBuffer, ImageEncoder, ImageFormat, Rgb};
use spektrafilm_math::precision::Scalar;
use spektrafilm_photo::{Orientation, PhotoColorSpace, PhotoFormat, PhotoLoadError, decode_photo};

#[test]
fn decodes_png_to_linear_srgb_and_returns_orientation() {
    let mut bytes = Vec::new();
    let mut encoder = PngEncoder::new(&mut bytes);
    let exif = vec![
        b'I', b'I', 42, 0, 8, 0, 0, 0, // Little endian TIFF header.
        1, 0, // One IFD0 entry.
        0x12, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, // Orientation: rotate 90°.
        0, 0, 0, 0, // No next IFD.
    ];
    encoder.set_exif_metadata(exif).unwrap();
    encoder
        .write_image(&[0, 128, 255, 255, 0, 255], 2, 1, ColorType::Rgb8.into())
        .unwrap();

    let decoded = decode_photo(bytes, PhotoFormat::Png).unwrap();
    assert_eq!(decoded.color_space, PhotoColorSpace::LinearSrgb);
    assert_eq!(decoded.orientation, Orientation::Rotate90);
    assert_eq!((decoded.image.width, decoded.image.height), (2, 1));
    assert_eq!(decoded.image.data[0], 0.0);
    assert!((decoded.image.data[1] - 0.21586053).abs() < 1e-6);
    assert_eq!(decoded.image.data[2..], [1.0, 1.0, 0.0, 1.0]);
}

#[test]
fn keeps_tiff_samples_and_leaves_color_space_unspecified() {
    let tiff = ImageBuffer::<Rgb<u16>, _>::from_raw(1, 1, vec![0, 32768, 65535]).unwrap();
    let mut bytes = Cursor::new(Vec::new());
    tiff.write_to(&mut bytes, ImageFormat::Tiff).unwrap();

    let decoded = decode_photo(bytes.into_inner(), PhotoFormat::Tiff).unwrap();
    assert_eq!(
        decoded.color_space,
        PhotoColorSpace::AssumedLinearProPhotoRgb
    );
    assert_eq!(
        decoded.image.data.as_slice(),
        [0.0, Scalar::from(32768.0_f32 / 65535.0), 1.0]
    );
}

#[test]
fn distinguishes_unsupported_bytes_from_damaged_png_and_raw() {
    let unsupported = decode_photo(vec![0; 32], PhotoFormat::from_extension("unknown"));
    assert!(matches!(
        unsupported,
        Err(PhotoLoadError::UnsupportedRaster(_))
    ));
    let damaged_png = decode_photo(b"\x89PNG\r\n\x1a\n".to_vec(), PhotoFormat::Png);
    assert!(matches!(damaged_png, Err(PhotoLoadError::DecodeRaster(_))));
    let damaged_raw = decode_photo(vec![0; 32], PhotoFormat::Raw);
    assert!(matches!(damaged_raw, Err(PhotoLoadError::DecodeRaw(_))));
}

#[test]
fn decodes_bayer_dng_to_linear_srgb_and_returns_orientation() {
    let (width, height) = (12, 10);
    let bytes = test_dng(width, height, [0, 1, 1, 2]);
    let photo = decode_photo(bytes, PhotoFormat::Raw).unwrap();
    assert_eq!(photo.color_space, PhotoColorSpace::LinearSrgb);
    assert_eq!(photo.orientation, Orientation::Rotate90);
    assert_eq!((photo.image.width, photo.image.height), (width, height));
    assert_eq!(photo.image.data.len(), (width * height * 3) as usize);
    assert!(photo.image.data.iter().all(|value| value.is_finite()));
    assert!(photo.image.data.iter().any(|value| *value > 0.0));
}

#[test]
fn reports_unsupported_dng_sensor_data_as_a_development_error() {
    let bytes = test_dng(12, 10, [0, 1, 1, 1]);
    let error = decode_photo(bytes, PhotoFormat::Raw).err().unwrap();
    assert!(error.to_string().contains("could not develop RAW file"));
}

fn test_dng(width: u32, height: u32, cfa_pattern: [u8; 4]) -> Vec<u8> {
    use rawler::formats::tiff::{Rational, SRational, TiffWriter, Value};
    use rawler::tags::TiffCommonTag as Tag;

    let sensor_samples = vec![32_768_u16; (width * height) as usize];
    let sensor_bytes: Vec<_> = sensor_samples
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect();
    let mut bytes = Cursor::new(Vec::new());
    let mut tiff = TiffWriter::new(&mut bytes).unwrap();
    let offset = tiff.write_data(&sensor_bytes).unwrap();
    let mut ifd = tiff.new_directory();
    ifd.add_tag(Tag::ImageWidth, width);
    ifd.add_tag(Tag::ImageLength, height);
    ifd.add_tag(Tag::RowsPerStrip, height);
    ifd.add_tag(Tag::BitsPerSample, 16_u16);
    ifd.add_tag(Tag::Compression, 1_u16);
    ifd.add_tag(Tag::PhotometricInt, 32_803_u16); // Color filter array.
    ifd.add_tag(Tag::SamplesPerPixel, 1_u16);
    ifd.add_tag(Tag::StripOffsets, offset);
    ifd.add_tag(Tag::StripByteCounts, sensor_bytes.len() as u32);
    ifd.add_tag(Tag::Orientation, 6_u16);
    ifd.add_tag(Tag::CFARepeatPatternDim, [2_u16, 2]);
    ifd.add_tag(Tag::CFAPattern, cfa_pattern);
    ifd.add_tag(Tag::DNGVersion, [1_u8, 4, 0, 0]);
    ifd.add_tag(Tag::BlackLevels, 0_u16);
    ifd.add_tag(Tag::WhiteLevel, 65_535_u32);
    let identity = [1, 0, 0, 0, 1, 0, 0, 0, 1].map(|value| SRational::new(value, 1));
    ifd.add_tag(Tag::ColorMatrix1, Value::SRational(identity.to_vec()));
    ifd.add_tag(
        Tag::AsShotNeutral,
        Value::Rational(vec![Rational::new(1, 1); 3]),
    );
    tiff.build(ifd).unwrap();

    bytes.into_inner()
}
