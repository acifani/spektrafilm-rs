//! Reference-image generation and comparison for the film engine.
//!
//! The crate has two layers:
//!
//! * Engine-independent code (`compare`, `manifest`, `refs_file`, `provenance`,
//!   `repo`) that reads and writes the reference format and scores differences.
//! * Engine code (`case`, `engine`, `check_set`) that builds decoded input in
//!   memory, renders it with the native f64 CPU backend, and checks a saved set
//!   against fresh renders. This layer is compiled only with the
//!   `precision-f64` feature.
//!
//! Generated reference sets start provisional: the manifest records
//! `provisional: true` and `approved: false`. Only a set a review has approved
//! belongs in the repository.

pub mod compare;
pub mod manifest;
pub mod provenance;
pub mod refs_file;
pub mod repo;

#[cfg(feature = "precision-f64")]
pub mod case;
#[cfg(feature = "precision-f64")]
pub mod check_set;
#[cfg(feature = "precision-f64")]
pub mod engine;
