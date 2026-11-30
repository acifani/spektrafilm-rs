//! Opens photos and prepares the plain preview, which has no film look.

use moxcms::{ColorProfile, Matrix3d, Vector3d};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, srgb_encode, to_f64};
use spektrafilm_photo::{DecodedPhoto, PhotoColorSpace, PhotoFormat, decode_photo};

/// Decode a photo whose color space is known.
pub fn open(name: &str, bytes: Vec<u8>) -> Result<DecodedPhoto, String> {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let format = PhotoFormat::from_extension(extension);
    if matches!(format, PhotoFormat::OtherRaster(_)) {
        return Err("this type of file is not supported yet. Open a PNG or TIFF photo".into());
    }
    let photo = decode_photo(bytes, format).map_err(|error| error.to_string())?;
    // The decoder goes by the contents, so a TIFF name can hold another format.
    if photo.color_space == PhotoColorSpace::Unspecified {
        return Err("the file's contents do not match its name".into());
    }
    Ok(photo)
}

/// A decoded photo at preview size. It is still linear, and its color space
/// has not changed.
pub struct Reduced {
    pub image: ImageBuf,
    pub color_space: PhotoColorSpace,
    /// Each preview pixel is the average of a square block of photo pixels.
    /// This is the length of one side of that block.
    pub block: usize,
}

/// An 8-bit sRGB image.
pub struct Preview {
    pub size: [usize; 2],
    pub rgb: Vec<u8>,
}

/// Reduce a photo so that no side is longer than `max_side`, by averaging
/// square blocks of linear light.
pub fn reduce(photo: &DecodedPhoto, max_side: usize) -> Reduced {
    let width = photo.image.width as usize;
    let height = photo.image.height as usize;
    let block = width.max(height).div_ceil(max_side).max(1);
    let size = [width.div_ceil(block), height.div_ceil(block)];
    let mut data = Vec::with_capacity(size[0] * size[1] * 3);
    for top in (0..height).step_by(block) {
        let rows = top..(top + block).min(height);
        for left in (0..width).step_by(block) {
            let columns = left..(left + block).min(width);
            let mut sum = [0.0; 3];
            for y in rows.clone() {
                for x in columns.clone() {
                    let pixel = (y * width + x) * 3;
                    for (sum, &value) in sum.iter_mut().zip(&photo.image.data[pixel..pixel + 3]) {
                        *sum += to_f64(value);
                    }
                }
            }
            let count = (rows.len() * columns.len()) as f64;
            data.extend(sum.map(|sum| from_f64(sum / count)));
        }
    }
    Reduced {
        image: ImageBuf::from_data(size[0] as u32, size[1] as u32, data),
        color_space: photo.color_space,
        block,
    }
}

/// Convert a reduced photo to sRGB.
pub fn preview(photo: &Reduced) -> Preview {
    let to_srgb = match photo.color_space {
        PhotoColorSpace::LinearProPhotoRgb | PhotoColorSpace::AssumedLinearProPhotoRgb => {
            Some(prophoto_to_srgb())
        }
        PhotoColorSpace::LinearSrgb | PhotoColorSpace::Unspecified => None,
    };
    let mut rgb = Vec::with_capacity(photo.image.data.len());
    for pixel in photo.image.data.chunks_exact(3) {
        let mut linear = [pixel[0], pixel[1], pixel[2]].map(to_f64);
        if let Some(matrix) = to_srgb {
            linear = matrix.mul_vector(Vector3d { v: linear }).v;
        }
        rgb.extend(linear.map(|value| {
            let encoded = to_f64(srgb_encode(from_f64(value.clamp(0.0, 1.0))));
            (encoded * 255.0).round() as u8
        }));
    }
    Preview {
        size: [photo.image.width as usize, photo.image.height as usize],
        rgb,
    }
}

/// Both matrices use the same D50 white point, so sRGB colors that were
/// converted to ProPhoto RGB become the original colors again.
fn prophoto_to_srgb() -> Matrix3d {
    ColorProfile::new_srgb()
        .rgb_to_xyz_matrix()
        .inverse()
        .mat_mul(ColorProfile::new_pro_photo_rgb().rgb_to_xyz_matrix())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{ExtendedColorType, ImageEncoder};
    use spektrafilm_photo::Orientation;

    use super::*;

    const COLORS: [u8; 12] = [200, 40, 60, 30, 160, 90, 64, 128, 192, 128, 128, 128];

    fn assert_close(actual: &[u8], expected: &[u8]) {
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            assert!(a.abs_diff(*e) <= 1, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn png_preview_keeps_srgb_colors() {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&COLORS, 4, 1, ExtendedColorType::Rgb8)
            .unwrap();
        let preview = preview(&reduce(&open("photo.PNG", bytes).unwrap(), 2048));
        assert_eq!(preview.size, [4, 1]);
        assert_eq!(preview.rgb, COLORS);
    }

    #[test]
    fn tiff_with_an_srgb_profile_keeps_its_colors() {
        let mut bytes = Cursor::new(Vec::new());
        let mut encoder = image::codecs::tiff::TiffEncoder::new(&mut bytes);
        encoder
            .set_icc_profile(ColorProfile::new_srgb().encode().unwrap())
            .unwrap();
        encoder
            .write_image(&COLORS, 4, 1, ExtendedColorType::Rgb8)
            .unwrap();
        let photo = open("photo.tif", bytes.into_inner()).unwrap();
        assert_eq!(photo.color_space, PhotoColorSpace::LinearProPhotoRgb);
        assert_close(&preview(&reduce(&photo, 2048)).rgb, &COLORS);
    }

    #[test]
    fn large_preview_averages_linear_light() {
        let data = [0.0, 1.0, 0.5, 0.5, 0.25]
            .into_iter()
            .flat_map(|value| [from_f64(value); 3])
            .collect();
        let photo = DecodedPhoto {
            image: ImageBuf::from_data(5, 1, data),
            color_space: PhotoColorSpace::LinearSrgb,
            orientation: Orientation::NoTransforms,
            warning: None,
        };
        let preview = preview(&reduce(&photo, 3));
        assert_eq!(preview.size, [3, 1]);
        // Linear 0.5 is 188 in sRGB, and linear 0.25 is 137.
        assert_close(&preview.rgb, &[188, 188, 188, 188, 188, 188, 137, 137, 137]);
    }

    #[test]
    fn unsupported_and_mismatched_files_are_errors() {
        let error = |name: &str, bytes: &[u8]| open(name, bytes.to_vec()).err().unwrap();
        assert!(error("photo.jpg", b"").contains("not supported yet"));
        assert!(error("photo", b"").contains("not supported yet"));
        assert!(error("photo.png", b"damaged").contains("could not decode"));

        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&COLORS, 4, 1, ExtendedColorType::Rgb8)
            .unwrap();
        assert!(error("photo.tif", &png).contains("do not match"));
    }
}
