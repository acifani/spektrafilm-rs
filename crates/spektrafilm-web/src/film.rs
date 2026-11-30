//! The film simulation that the editor uses.

use std::collections::HashMap;

use spektrafilm_core::neutral_filters;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile::load_profile_by_name;
use spektrafilm_core::spectral_service::HANATOS2025_FILE;

/// The film that the desktop app starts with.
const FILM: &str = "kodak_gold_200";
/// The paper that matches `FILM`. It is fixed here so that its film profile
/// can download at the same time as the film's.
const PAPER: &str = "kodak_portra_endura";

/// Film data files by name, for example `profiles/kodak_gold_200.json`.
pub type Files = HashMap<String, Vec<u8>>;

/// The files that `Film::new` needs with the default settings. web.mjs copies
/// them to the site.
pub fn required_files() -> [String; 4] {
    [
        format!("profiles/{FILM}.json"),
        format!("profiles/{PAPER}.json"),
        neutral_filters::FILE.into(),
        HANATOS2025_FILE.into(),
    ]
}

pub struct Film {
    pub pipeline: Pipeline,
}

impl Film {
    /// Prepare the film and paper. If a file is missing or damaged, the error
    /// names it.
    pub fn new(files: Files, params: &RuntimeParams) -> Result<Self, String> {
        let film = load_profile_by_name(&files, FILM).map_err(|error| error.to_string())?;
        let paper = load_profile_by_name(&files, PAPER).map_err(|error| error.to_string())?;
        let pipeline = Pipeline::new_with_spectral(film, paper, params.clone(), &files)?;
        Ok(Self { pipeline })
    }

    /// Change only the exposure compensation, in EV. This is fast and does not
    /// need the files. Any other setting needs a new `Film`.
    #[allow(dead_code)] // The page has no exposure control yet.
    pub fn set_exposure(&mut self, ev: f32) {
        self.pipeline.set_exposure_compensation(ev);
    }

    /// The film and paper, for example "Kodak Gold 200 on Kodak Portra Endura".
    pub fn name(&self) -> String {
        let film = self.pipeline.film.info.name.as_deref().unwrap_or(FILM);
        let paper = self.pipeline.print.info.name.as_deref().unwrap_or(PAPER);
        format!("{film} on {paper}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn files() -> Files {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        required_files()
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(data.join(&name)).unwrap();
                (name, bytes)
            })
            .collect()
    }

    #[test]
    fn default_film_is_printed_on_its_matching_paper() {
        let params = RuntimeParams::default();
        let film = Film::new(files(), &params).unwrap();
        let info = &film.pipeline.film.info;
        assert_eq!(info.target_print.as_deref(), Some(PAPER));
        assert!(film.pipeline.film.is_negative() && !params.io.scan_film);
        assert_eq!(params.camera.exposure_compensation_ev, 0.0);
    }

    #[test]
    fn changing_the_exposure_matches_a_new_film() {
        let mut params = RuntimeParams::default();
        let mut film = Film::new(files(), &params).unwrap();
        let old_factor = film.pipeline.print_exposure_factor();
        film.set_exposure(1.5);

        params.camera.exposure_compensation_ev = 1.5;
        let new = Film::new(files(), &params).unwrap();
        let factor = film.pipeline.print_exposure_factor();
        assert_ne!(factor, old_factor);
        assert_eq!(factor, new.pipeline.print_exposure_factor());
        assert_eq!(film.pipeline.params.camera.exposure_compensation_ev, 1.5);
    }

    #[test]
    fn every_required_file_is_needed_and_named_when_missing() {
        for name in required_files() {
            let mut files = files();
            files.remove(&name);
            let error = Film::new(files, &RuntimeParams::default()).err().unwrap();
            assert!(error.contains(&name), "{name}: {error}");
        }
    }
}
