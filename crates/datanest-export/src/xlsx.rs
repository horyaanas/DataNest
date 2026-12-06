use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::text::classify_value;
use datanest_core::{DataNestError, Result, ValueType};
use rust_xlsxwriter::{Format, Workbook};
use std::path::Path;

pub struct XlsxWriter;

fn err(e: rust_xlsxwriter::XlsxError) -> DataNestError {
    DataNestError::Other(format!("xlsx: {e}"))
}

/// Writes one workbook. When `table` carries a single dataset this makes one
/// sheet; multi-table exports are written by the application service calling
/// `write_workbook` with all tables.
pub fn write_workbook(
    destination: &Path,
    tables: &[ExportTable],
    options: &ExportOptions,
) -> Result<u64> {
    let mut workbook = Workbook::new();
    let dir_rtl = options.rtl;
    let mut used_names: std::collections::HashSet<String> = std::collections::HashSet::new();

    for (ti, table) in tables.iter().enumerate() {
        let mut name = sheet_name(&table.name, &format!("Sheet{}", ti + 1));
        let base = name.clone();
        let mut n = 2;
        while used_names.contains(&name) {
            let suffix = format!(" ({n})");
            name = format!("{}{}", &base[..base.len().min(31 - suffix.len())], suffix);
            n += 1;
        }
        used_names.insert(name.clone());

        let worksheet = workbook.add_worksheet();
        worksheet.set_name(&name).map_err(err)?;
        if dir_rtl {
            worksheet.set_right_to_left(true);
        }

        let header_format = Format::new().set_bold().set_background_color("EEEAFE");
        let mut row: u32 = 0;
        if options.include_headers {
            for (col, field) in table.fields.iter().enumerate() {
                worksheet
                    .write_string_with_format(row, col as u16, &field.label, &header_format)
                    .map_err(err)?;
            }
            worksheet
                .autofilter(0, 0, 0, (table.fields.len().saturating_sub(1)) as u16)
                .ok();
            row += 1;
        }

        // Column widths from the widest sampled cell (capped).
        let last_data_row = (row + table.rows.len() as u32).saturating_sub(1);
        let _ = last_data_row;
        for (col, _field) in table.fields.iter().enumerate() {
            let mut width = 12usize;
            for r in table.rows.iter().take(200) {
                if let Some(v) = r.get(col).cloned().flatten() {
                    width = width.max(v.chars().count().min(50));
                }
            }
            worksheet
                .set_column_width(col as u16, (width + 2) as f64)
                .map_err(err)?;
        }

        for r in &table.rows {
            for (col, cell) in r.iter().enumerate() {
                let Some(raw) = cell.as_deref() else {
                    continue;
                };
                let v = format_value(raw, options);
                if v.is_empty() {
                    continue;
                }
                match classify_value(Some(&v)) {
                    ValueType::Integer | ValueType::Decimal => {
                        if let Ok(num) = v.parse::<f64>() {
                            worksheet.write_number(row, col as u16, num).map_err(err)?;
                        } else {
                            worksheet.write_string(row, col as u16, &v).map_err(err)?;
                        }
                    }
                    ValueType::Boolean => {
                        worksheet
                            .write_boolean(row, col as u16, v.eq_ignore_ascii_case("true"))
                            .map_err(err)?;
                    }
                    _ => {
                        // Text (including leading-zero phone numbers) is
                        // written as a string so zeros are preserved.
                        worksheet.write_string(row, col as u16, &v).map_err(err)?;
                    }
                }
            }
            row += 1;
        }
        if options.include_headers && row > 1 {
            worksheet.set_freeze_panes(1, 0).map_err(err)?;
        }
    }

    workbook.save(destination).map_err(err)?;
    Ok(file_len(destination))
}

impl ExportWriter for XlsxWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Xlsx
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        write_workbook(destination, std::slice::from_ref(table), options)
    }
}
