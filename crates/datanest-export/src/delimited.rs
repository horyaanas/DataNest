use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use std::io::Cursor;
use std::path::Path;

pub struct DelimitedWriter {
    format: DataFormat,
}

impl DelimitedWriter {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
}

impl ExportWriter for DelimitedWriter {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        // Multi-table exports are flattened into one delimited file: extra
        // tables follow after a blank separator line with their headers.
        // The application layer splits per-table files when the user asks
        // for separate outputs, so this stays deterministic.
        let delimiter = match self.format {
            DataFormat::Tsv => b'\t',
            DataFormat::Txt => delimiter_byte(options, b'\t'),
            _ => delimiter_byte(options, b','),
        };
        let mut buf: Vec<u8> = Vec::new();
        {
            let mut wtr = csv::WriterBuilder::new()
                .delimiter(delimiter)
                .has_headers(options.include_headers)
                .from_writer(&mut buf);
            if options.include_headers {
                wtr.write_record(table.fields.iter().map(|f| f.label.as_str()))
                    .map_err(csv_err)?;
            }
            for row in &table.rows {
                let cells: Vec<String> = row
                    .iter()
                    .map(|c| {
                        c.as_deref()
                            .map(|v| format_value(v, options))
                            .unwrap_or_default()
                    })
                    .collect();
                wtr.write_record(cells.iter()).map_err(csv_err)?;
            }
            wtr.flush().map_err(io_err)?;
        }
        let text = String::from_utf8_lossy(&buf).into_owned();
        write_text_file(destination, &text, &encoding_label(options))
    }
}

fn io_err(e: std::io::Error) -> datanest_core::DataNestError {
    datanest_core::DataNestError::Io(e)
}

fn csv_err(e: csv::Error) -> datanest_core::DataNestError {
    datanest_core::DataNestError::Other(e.to_string())
}

pub fn render_delimited_bytes(
    table: &ExportTable,
    options: &ExportOptions,
    delimiter: u8,
) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::new();
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .has_headers(options.include_headers)
        .from_writer(Cursor::new(&mut buf));
    if options.include_headers {
        let _ = wtr.write_record(table.fields.iter().map(|f| f.label.as_str()));
    }
    for row in &table.rows {
        let cells: Vec<String> = row
            .iter()
            .map(|c| {
                c.as_deref()
                    .map(|v| format_value(v, options))
                    .unwrap_or_default()
            })
            .collect();
        let _ = wtr.write_record(cells.iter());
    }
    let _ = wtr.flush();
    drop(wtr);
    buf
}
