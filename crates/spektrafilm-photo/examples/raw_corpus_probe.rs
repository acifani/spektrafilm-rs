use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write, stdout};
use std::path::Path;

use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use spektrafilm_photo::{PhotoFormat, decode_photo_file};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [path] => fingerprint(Path::new(path)),
        [path, left, top, size] => camera_rgb(
            Path::new(path),
            left.to_str().ok_or("invalid left")?.parse()?,
            top.to_str().ok_or("invalid top")?.parse()?,
            size.to_str().ok_or("invalid size")?.parse()?,
        ),
        _ => Err("expected a RAW file and optional left, top, and size of a square crop".into()),
    }
}

fn fingerprint(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let photo = decode_photo_file(File::open(path)?, PhotoFormat::Raw)?;
    let image = photo.image;
    if image.data.iter().any(|sample| !sample.is_finite()) {
        return Err("decoded input contains non-finite samples".into());
    }
    let mut hash = DefaultHasher::new();
    for sample in image.data {
        sample.to_bits().hash(&mut hash);
    }
    println!(
        "{} {} {} {:016x}",
        image.width,
        image.height,
        photo.orientation.to_exif(),
        hash.finish()
    );
    Ok(())
}

fn camera_rgb(
    path: &Path,
    left: usize,
    top: usize,
    size: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let raw = rawler::decode_file(path)?;
    if raw.cpp != 1
        || left.saturating_add(size) > raw.width
        || top.saturating_add(size) > raw.height
    {
        return Err("requested crop does not fit the sensor data".into());
    }
    let developer = RawDevelop {
        steps: vec![ProcessingStep::Rescale, ProcessingStep::Demosaic],
    };
    let Intermediate::ThreeColor(image) = developer.develop_intermediate(&raw)? else {
        return Err("demosaic did not produce RGB".into());
    };
    if (image.width, image.height) != (raw.width, raw.height) {
        return Err("demosaic changed sensor dimensions".into());
    }
    // Output a four-channel crop. The first channel verifies alignment before
    // comparing the interpolated channels in camera RGB.
    let sensor = raw.data.as_f32();
    let mut output = BufWriter::new(stdout().lock());
    for row in top..top + size {
        for col in left..left + size {
            let index = row * image.width + col;
            output.write_all(&sensor[index].to_le_bytes())?;
            for channel in image.data[index] {
                output.write_all(&channel.to_le_bytes())?;
            }
        }
    }
    output.flush()?;
    Ok(())
}
