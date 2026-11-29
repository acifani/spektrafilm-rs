//! Reference-image generation and comparison for the film engine.
//!
//! The crate has two layers:
//!
//! * Engine-independent code (`compare`, `manifest`, `refs_file`, `provenance`,
//!   `repo`) that reads and writes the reference format and scores differences.
//! * Engine code (`case`, `engine`) that builds decoded input in memory and
//!   renders it with the native f64 CPU backend. This layer is compiled only
//!   with the `precision-f64` feature.
//!
//! References are provisional until a later ticket replaces them. Nothing here
//! approves references; the manifest always records `provisional: true` and
//! `approved: false`.

pub mod compare;
pub mod manifest;
pub mod provenance;
pub mod refs_file;
pub mod repo;

#[cfg(feature = "precision-f64")]
pub mod case;
#[cfg(feature = "precision-f64")]
pub mod engine;
