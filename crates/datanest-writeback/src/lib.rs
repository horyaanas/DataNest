//! Transactional source write-back.
//!
//! Only formats whose representation can be updated safely are writable:
//! delimited text (CSV/TSV/TXT), JSON, JSONL/NDJSON and vCard. Every write
//! follows the same pipeline: verify the source (existence, permission,
//! hash), back it up, rewrite a temp file, validate the temp file, then
//! atomically replace the original. Any failure leaves the original intact
//! and is reported as an error — never as success.

pub mod common;
pub mod delimited;
pub mod json;
pub mod vcf;

pub use common::{hash_file, source_check};

use datanest_core::format::{DataFormat, WriteCapability};
use datanest_core::ports::SourceWriter;
use datanest_core::{DataNestError, Result};

pub fn writer_for(format: DataFormat) -> Result<Box<dyn SourceWriter>> {
    Ok(match format {
        DataFormat::Csv | DataFormat::Tsv | DataFormat::Txt => {
            Box::new(delimited::DelimitedWriter::new(format))
        }
        DataFormat::Json => Box::new(json::JsonWriter),
        DataFormat::Jsonl | DataFormat::Ndjson => Box::new(json::JsonLinesWriter),
        DataFormat::Vcf => Box::new(vcf::VcfWriter),
        other => {
            let reason = match &other.capabilities().write_back {
                WriteCapability::ExportOnly { reason } => reason.clone(),
                WriteCapability::ReadOnly { reason } => reason.clone(),
                WriteCapability::WriteBack => "format is not writable in this build".into(),
            };
            return Err(DataNestError::UnsupportedOperation(format!(
                "{} files are read-only in DataNest: {reason}",
                other.label()
            )));
        }
    })
}

pub fn can_write_back(format: DataFormat) -> bool {
    format.can_write_back()
}
