//! One file per component: WIT bindings, version, subcommands and result mapping.
//! Each `VERSION` must equal the catalog (apps/sdk/catalog.js); scripts/versions.mjs checks it.
pub mod base64;
pub mod csv;
pub mod diff;
pub mod encoding;
pub mod hash;
pub mod image;
pub mod inspect;
pub mod markdown;
pub mod pdf;
pub mod qr;
pub mod regex;
pub mod text;

/// Imports every module file needs.
pub mod prelude {
    pub use crate::host::{
        load, packaging, print_json, print_text, read_input, read_text, trap, write_output, Exit,
    };
    pub use anyhow::Result;
    pub use clap::{Subcommand, ValueEnum};
    pub use serde_json::json;
    pub use std::path::{Path, PathBuf};
}
