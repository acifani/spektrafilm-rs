//! The `.f64` reference format.
//!
//! A reference file is a header-less sequence of little-endian f64 values:
//! row-major RGB, three values per pixel, `width * height * 3` values total.
//! Dimensions live in the manifest so the file stays a plain array that other
//! tools can read.

use std::path::Path;

use anyhow::{Context, Result, bail};

pub const EXTENSION: &str = "f64";

/// Encode values as little-endian f64 bytes.
pub fn encode(values: &[f64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(std::mem::size_of_val(values));
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Decode little-endian f64 bytes.
///
/// `slice::as_chunks` and `usize::is_multiple_of` are newer than the workspace
/// MSRV (Rust 1.85), so this deliberately uses `chunks_exact(8)` and `% 8`.
#[allow(clippy::chunks_exact_to_as_chunks, clippy::manual_is_multiple_of)]
pub fn decode(bytes: &[u8]) -> Result<Vec<f64>> {
    if bytes.len() % 8 != 0 {
        bail!(
            "reference byte length {} is not a multiple of 8",
            bytes.len()
        );
    }
    Ok(bytes
        .chunks_exact(8)
        .map(|chunk| {
            let value: [u8; 8] = chunk.try_into().expect("chunk length is always 8");
            f64::from_le_bytes(value)
        })
        .collect())
}

/// Blake3 hash of a byte slice as lowercase hexadecimal.
pub fn hash_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Write `values` as a little-endian f64 reference file.
pub fn write(path: &Path, values: &[f64]) -> Result<()> {
    let bytes = encode(values);
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// Read a reference file and check that it holds exactly one RGB image.
pub fn read(path: &Path, width: u32, height: u32) -> Result<Vec<f64>> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    decode_image(&path.display().to_string(), &bytes, width, height)
}

/// Decode the bytes of a reference file and check that they hold exactly one
/// RGB image. Errors include `name`.
pub fn decode_image(name: &str, bytes: &[u8], width: u32, height: u32) -> Result<Vec<f64>> {
    let values = decode(bytes).with_context(|| format!("decoding {name}"))?;
    let expected = (width as usize) * (height as usize) * 3;
    if values.len() != expected {
        bail!(
            "{name} holds {} f64 values, expected {} for {width}x{height} RGB",
            values.len(),
            expected
        );
    }
    Ok(values)
}

/// Blake3 hash of a file as lowercase hexadecimal.
pub fn hash_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(hash_bytes(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "spektrafilm-refs-file-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ))
    }

    #[test]
    fn round_trip_preserves_values_and_little_endian_bytes() {
        let path = temp_path("roundtrip.f64");
        let values = vec![0.0, 0.5, -0.25, 1.0, 1.0 / 3.0, 1e-9];
        write(&path, &values).expect("write reference");
        let bytes = std::fs::read(&path).expect("read bytes");
        assert_eq!(bytes.len(), values.len() * 8);
        assert_eq!(&bytes[8..16], &0.5f64.to_le_bytes());

        let decoded = read(&path, 2, 1).expect("read reference");
        assert_eq!(decoded, values);
        std::fs::remove_file(&path).expect("remove temp file");
    }

    #[test]
    fn wrong_value_count_is_rejected() {
        let path = temp_path("short.f64");
        write(&path, &[0.0, 0.5, 1.0]).expect("write reference");
        let error = read(&path, 2, 1).expect_err("short reference");
        assert!(error.to_string().contains("expected 6"));
        std::fs::remove_file(&path).expect("remove temp file");
    }

    #[test]
    fn malformed_byte_length_is_rejected() {
        let error = decode(&[0, 1, 2, 3]).expect_err("four bytes");
        assert!(error.to_string().contains("not a multiple of 8"));
    }

    #[test]
    fn hashes_are_stable_and_detect_changes() {
        let first = hash_bytes(&encode(&[0.0, 0.5, 1.0]));
        let second = hash_bytes(&encode(&[0.0, 0.5, 1.0]));
        let changed = hash_bytes(&encode(&[0.0, 0.5, 1.0000001]));
        assert_eq!(first, second);
        assert_ne!(first, changed);
        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn file_hash_matches_encoded_hash() {
        let path = temp_path("hash.f64");
        let values = vec![0.25, 0.5, 0.75];
        write(&path, &values).expect("write reference");
        assert_eq!(
            hash_file(&path).expect("hash file"),
            hash_bytes(&encode(&values))
        );
        std::fs::remove_file(&path).expect("remove temp file");
    }
}
