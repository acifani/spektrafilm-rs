//! Provenance recorded in the reference manifest.

use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, PartialEq)]
pub struct Provenance {
    pub generated_at_utc: String,
    pub git_commit: String,
    pub git_dirty: bool,
    pub rustc: String,
    pub platform: String,
    pub build_profile: String,
    pub thread_count: usize,
}

impl Provenance {
    /// Collect the commit, dirty flag, compiler version, platform, and build
    /// profile for the current process.
    pub fn collect(repository: &Path) -> Result<Self> {
        Ok(Self {
            generated_at_utc: format_utc(SystemTime::now()),
            git_commit: git_output(repository, &["rev-parse", "HEAD"])?,
            git_dirty: !git_output(repository, &["status", "--porcelain"])?.is_empty(),
            rustc: rustc_version(),
            platform: platform(),
            build_profile: if cfg!(debug_assertions) {
                "debug".to_string()
            } else {
                "release".to_string()
            },
            thread_count: rayon::current_num_threads(),
        })
    }
}

/// Platform string recorded in the manifest: `OS-ARCH`, for example
/// `linux-x86_64`.
///
/// A check compares this string with the current process to decide whether
/// pixel differences can come from cross-platform floating point.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn git_output(repository: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(args)
        .output()
        .with_context(|| format!("running git {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8(output.stdout)
        .context("git printed non-UTF-8 output")?
        .trim()
        .to_string())
}

fn rustc_version() -> String {
    Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Format a system time as `YYYY-MM-DDTHH:MM:SSZ` in UTC.
pub fn format_utc(time: SystemTime) -> String {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i64,
        Err(error) => -(error.duration().as_secs() as i64),
    };
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / 3_600;
    let minute = (second_of_day % 3_600) / 60;
    let second = second_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant's civil-from-days algorithm. `days` counts from 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn utc(seconds: u64) -> String {
        format_utc(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    #[test]
    fn epoch_and_known_dates() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(utc(1_795_910_400), "2026-11-29T00:00:00Z");
        assert_eq!(utc(946_598_400), "1999-12-31T00:00:00Z");
    }

    #[test]
    fn time_of_day_is_preserved() {
        assert_eq!(utc(3_661), "1970-01-01T01:01:01Z");
        assert_eq!(utc(1_795_910_400 + 86_399), "2026-11-29T23:59:59Z");
    }

    #[test]
    fn dates_before_epoch_stay_representable() {
        let before = UNIX_EPOCH
            .checked_sub(Duration::from_secs(86_400))
            .expect("epoch minus a day");
        assert_eq!(format_utc(before), "1969-12-31T00:00:00Z");
    }
}
