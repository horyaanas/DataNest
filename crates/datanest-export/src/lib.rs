//! Export writers. Every writer declares its format through the
//! `ExportWriter` port; unsupported formats (Parquet in this build) return an
//! explicit error instead of silently producing a file.

pub mod common;
pub mod delimited;
pub mod html;
pub mod json;
pub mod ods;
pub mod sqlite;
pub mod vcf;
pub mod xlsx;
pub mod xml;

use datanest_core::format::DataFormat;
use datanest_core::ports::ExportWriter;
use datanest_core::{DataNestError, Result};

pub fn writer_for(format: DataFormat) -> Result<Box<dyn ExportWriter>> {
    Ok(match format {
        DataFormat::Csv | DataFormat::Tsv | DataFormat::Txt => {
            Box::new(delimited::DelimitedWriter::new(format))
        }
        DataFormat::Json | DataFormat::Jsonl | DataFormat::Ndjson => {
            Box::new(json::JsonWriter::new(format))
        }
        DataFormat::Xml => Box::new(xml::XmlWriter),
        DataFormat::Vcf => Box::new(vcf::VcfWriter),
        DataFormat::Html => Box::new(html::HtmlWriter),
        DataFormat::Xlsx => Box::new(xlsx::XlsxWriter),
        DataFormat::Ods => Box::new(ods::OdsWriter),
        DataFormat::Sqlite => Box::new(sqlite::SqliteWriter),
        DataFormat::Parquet => {
            return Err(DataNestError::UnsupportedFormat(
                "Parquet export is not included in this build".into(),
            ))
        }
        DataFormat::Xls | DataFormat::Xlsm => {
            return Err(DataNestError::UnsupportedFormat(format!(
                "legacy {} export is not supported; use XLSX instead",
                format.label()
            )))
        }
        DataFormat::Unknown => {
            return Err(DataNestError::UnsupportedFormat("unknown format".into()))
        }
    })
}
