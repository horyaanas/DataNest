//! Streaming import readers. Each reader implements `ImportReader` and
//! declares its real capabilities through `DataFormat::capabilities()`.
//!
//! Format routes:
//! - CSV / TSV / TXT  -> delimited (streaming for UTF-8)
//! - JSON               -> whole-document (documented), JSONL/NDJSON streamed in two passes
//! - XML                -> streaming collector (records buffered per document)
//! - VCF                -> contact parser
//! - XLSX / XLS / XLSM / ODS -> calamine (all worksheets)
//! - HTML               -> table extractor
//! - SQLite             -> read-only table reader
//! - Parquet            -> analysed as unsupported in this build

pub mod common;
pub mod delimited;
pub mod excel;
pub mod html;
pub mod json;
pub mod sqlite;
pub mod vcf;
pub mod xml;

use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ImportReader;
use datanest_core::{DataNestError, Result};
use std::io::Read;
use std::path::Path;

pub fn reader_for(format: DataFormat) -> Result<Box<dyn ImportReader>> {
    Ok(match format {
        DataFormat::Csv | DataFormat::Tsv | DataFormat::Txt => {
            Box::new(delimited::DelimitedReader::new(format))
        }
        DataFormat::Json | DataFormat::Jsonl | DataFormat::Ndjson => {
            Box::new(json::JsonReader::new(format))
        }
        DataFormat::Xml => Box::new(xml::XmlReader),
        DataFormat::Vcf => Box::new(vcf::VcfReader),
        DataFormat::Xlsx | DataFormat::Xls | DataFormat::Xlsm | DataFormat::Ods => {
            Box::new(excel::ExcelReader::new(format))
        }
        DataFormat::Html => Box::new(html::HtmlReader),
        DataFormat::Sqlite => Box::new(sqlite::SqliteReader),
        DataFormat::Parquet => {
            return Err(DataNestError::UnsupportedFormat(
                "Parquet reading is not included in this build".into(),
            ))
        }
        DataFormat::Unknown => {
            return Err(DataNestError::UnsupportedFormat("unknown format".into()))
        }
    })
}

/// Sniff a format from the first bytes when the extension is missing/unknown.
pub fn sniff_format(path: &Path) -> DataFormat {
    let by_ext = DataFormat::from_path(path);
    if by_ext != DataFormat::Unknown {
        return by_ext;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return DataFormat::Unknown;
    };
    let mut buf = [0u8; 4096];
    let n = f.read(&mut buf).unwrap_or(0);
    let head = &buf[..n];
    let text = String::from_utf8_lossy(common::strip_bom(head));
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return DataFormat::Json;
    }
    if trimmed.starts_with('<') {
        let lower = text.to_ascii_lowercase();
        if lower.contains("<table") {
            return DataFormat::Html;
        }
        return DataFormat::Xml;
    }
    if text.contains("BEGIN:VCARD") {
        return DataFormat::Vcf;
    }
    if head.starts_with(b"SQLite format 3\0") {
        return DataFormat::Sqlite;
    }
    if head.starts_with(b"PAR1") {
        return DataFormat::Parquet;
    }
    if !trimmed.is_empty()
        && trimmed
            .bytes()
            .take(1024)
            .all(|b| b == b'\n' || b == b'\r' || b == b'\t' || b == b',' || b == b';' || b >= 0x20)
    {
        return DataFormat::Txt;
    }
    DataFormat::Unknown
}

pub fn analyze_file(path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
    let format = sniff_format(path);
    if !format.importable() {
        let mut a = common::base_analysis(path, format);
        a.error = Some(match format {
            DataFormat::Parquet => "Parquet files are not supported in this build".to_string(),
            _ => "unsupported file format".to_string(),
        });
        a.warnings = vec![format.capabilities().notes];
        return Ok(a);
    }
    let reader = reader_for(format)?;
    reader.analyze(path, options)
}

pub fn all_supported_formats() -> Vec<DataFormat> {
    vec![
        DataFormat::Xlsx,
        DataFormat::Xls,
        DataFormat::Xlsm,
        DataFormat::Ods,
        DataFormat::Csv,
        DataFormat::Tsv,
        DataFormat::Txt,
        DataFormat::Json,
        DataFormat::Jsonl,
        DataFormat::Ndjson,
        DataFormat::Xml,
        DataFormat::Vcf,
        DataFormat::Html,
        DataFormat::Sqlite,
    ]
}
