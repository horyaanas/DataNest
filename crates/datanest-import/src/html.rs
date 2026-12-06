use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use scraper::{Html, Selector};
use std::path::Path;

pub struct HtmlReader;

struct HtmlTable {
    name: String,
    headers: Option<Vec<String>>,
    rows: Vec<Vec<Option<String>>>,
}

fn cell_text(el: &scraper::ElementRef) -> Option<String> {
    let text = el.text().collect::<Vec<_>>().join(" ");
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed)
    }
}

fn parse_tables(path: &Path) -> Result<Vec<HtmlTable>> {
    let sample = read_sample(path, 64 * 1024)?;
    let encoding = detect_encoding(&sample);
    let bytes = std::fs::read(path)?;
    let text = if is_utf8_family(&encoding) {
        String::from_utf8_lossy(strip_bom(&bytes)).into_owned()
    } else {
        decode_bytes(&bytes, &encoding)
    };
    let doc = Html::parse_document(&text);
    let table_sel = Selector::parse("table").unwrap();
    let row_sel = Selector::parse("tr").unwrap();
    let cell_sel = Selector::parse("th, td").unwrap();
    let caption_sel = Selector::parse("caption").unwrap();

    let mut tables = Vec::new();
    for (ti, table) in doc.select(&table_sel).enumerate() {
        let caption = table
            .select(&caption_sel)
            .next()
            .and_then(|c| c.text().next().map(|t| t.trim().to_string()))
            .filter(|s| !s.is_empty());
        let name = caption.unwrap_or_else(|| format!("Table {}", ti + 1));
        let mut raw_rows: Vec<Vec<Option<String>>> = Vec::new();
        let mut first_is_header = false;
        for (ri, tr) in table.select(&row_sel).enumerate() {
            let mut cells = Vec::new();
            for cell in tr.select(&cell_sel) {
                if ri == 0 && cell.value().name() == "th" {
                    first_is_header = true;
                }
                cells.push(cell_text(&cell));
            }
            if !cells.is_empty() {
                raw_rows.push(cells);
            }
        }
        let (headers, rows) = if first_is_header && !raw_rows.is_empty() {
            let h = raw_rows[0]
                .iter()
                .enumerate()
                .map(|(i, c)| c.clone().unwrap_or_else(|| format!("Column {}", i + 1)))
                .collect();
            (Some(h), raw_rows.into_iter().skip(1).collect())
        } else {
            (None, raw_rows)
        };
        tables.push(HtmlTable {
            name,
            headers,
            rows,
        });
    }
    Ok(tables)
}

impl ImportReader for HtmlReader {
    fn format(&self) -> DataFormat {
        DataFormat::Html
    }

    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, DataFormat::Html);
        let tables = parse_tables(path)?;
        a.encoding = Some("utf-8".into());
        for (i, t) in tables.iter().enumerate() {
            let width = t
                .headers
                .as_ref()
                .map(|h| h.len())
                .unwrap_or_else(|| t.rows.iter().map(|r| r.len()).max().unwrap_or(0));
            a.sheets.push(SheetAnalysis {
                name: t.name.clone(),
                selector: format!("table_{}", i + 1),
                rows: t.rows.len() as u64,
                columns: width as u64,
                has_headers: t.headers.is_some(),
                sample_rows: t
                    .rows
                    .iter()
                    .take(5)
                    .map(|r| r.iter().map(|c| c.clone().unwrap_or_default()).collect())
                    .collect(),
            });
        }
        a.total_rows = a.sheets.iter().map(|s| s.rows).sum();
        a.total_columns = a.sheets.iter().map(|s| s.columns).max().unwrap_or(0);
        a.can_import = !tables.is_empty();
        if !a.can_import {
            a.error = Some("no <table> elements found in the HTML file".into());
        }
        let _ = options;
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let tables = parse_tables(path)?;
        let index = item
            .selector
            .as_ref()
            .and_then(|s| s.strip_prefix("table_"))
            .and_then(|n| n.parse::<usize>().ok())
            .map(|n| n.saturating_sub(1))
            .unwrap_or(0);
        let Some(table) = tables.get(index) else {
            return Err(datanest_core::DataNestError::NotFound(format!(
                "table index {index}"
            )));
        };
        let width = table
            .headers
            .as_ref()
            .map(|h| h.len())
            .unwrap_or_else(|| table.rows.iter().map(|r| r.len()).max().unwrap_or(0));
        let labels: Vec<String> = table
            .headers
            .clone()
            .unwrap_or_else(|| (0..width).map(|i| format!("Column {}", i + 1)).collect());
        let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); width];
        for r in table.rows.iter().take(200) {
            for (i, v) in r.iter().enumerate() {
                if i < width {
                    sampled[i].push(v.clone());
                }
            }
        }
        let fields = make_field_headers(&labels, &sampled, options.type_detection);
        sink.begin_dataset(DatasetHeader {
            name: table.name.clone(),
            kind: DatasetKind::Table,
            selector: Some(format!("table_{}", index + 1)),
            fields,
            source_encoding: Some("utf-8".into()),
            source_delimiter: None,
            has_header: table.headers.is_some(),
        })?;
        let mut records = 0i64;
        let mut skipped = 0i64;
        for (i, r) in table.rows.iter().enumerate() {
            let mut row = r.clone();
            row.resize(width, None);
            if row.iter().all(|c| c.is_none()) && options.csv.empty_policy == EmptyPolicy::SkipRows
            {
                skipped += 1;
                continue;
            }
            sink.push_row_at(row, Some(i as i64))?;
            records += 1;
        }
        let mut outcome = sink.end_dataset()?;
        outcome.records = records;
        outcome.skipped = skipped;
        Ok(outcome)
    }
}
