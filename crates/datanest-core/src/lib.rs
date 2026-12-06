//! DataNest core: domain entities, value objects, ports and errors.
//!
//! This crate has no I/O dependencies. Every other crate depends on it, never
//! the other way around (Clean Architecture dependency rule).

pub mod error;
pub mod format;
pub mod model;
pub mod ports;
pub mod text;

pub use error::{DataNestError, Result};
pub use format::{
    CapabilityLevel, DataFormat, ExportCapability, FormatCapabilities, ReadCapability,
    WriteCapability,
};
pub use model::*;
pub use text::{normalize_arabic, normalize_for_search, normalize_query};
