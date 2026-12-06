use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, FieldHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

pub struct JsonReader {
    format: DataFormat,
}

impl JsonReader {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
    fn is_lines(&self) -> bool {
        matches!(self.format, DataFormat::Jsonl | DataFormat::Ndjson)
    }
}

/// Flatten a JSON value into (path, text) pairs. Objects recurse with dot
/// paths; arrays of scalars join with ", "; arrays of objects and nested
/// objects in non-flatten mode become compact JSON text.
pub fn flatten_value(
    value: &Value,
    prefix: &str,
    flatten: bool,
    out: &mut Vec<(String, Option<String>)>,
) {
    match value {
        Value::Object(map) => {
            if map.is_empty() {
                out.push((prefix.to_string(), Some("{}".to_string())));
                return;
            }
            for (k, v) in map {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                if flatten {
                    flatten_value(v, &path, flatten, out);
                } else {
                    out.push((path, scalar_or_json(v)));
                }
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                out.push((prefix.to_string(), None));
                return;
            }
            let all_scalar = arr.iter().all(|v| !v.is_object() && !v.is_array());
            if flatten && all_scalar {
                let parts: Vec<String> = arr.iter().filter_map(|v| scalar_text(v)).collect();
                out.push((prefix.to_string(), Some(parts.join(", "))));
            } else if flatten {
                // Array of objects: index each element's fields.
                for (i, item) in arr.iter().enumerate() {
                    flatten_value(item, &format!("{prefix}[{i}]"), flatten, out);
                }
            } else {
                out.push((
                    prefix.to_string(),
                    Some(serde_json::to_string(value).unwrap_or_default()),
                ));
            }
        }
        other => out.push((prefix.to_string(), scalar_text(other))),
    }
}

fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        Value::Object(_) | Value::Array(_) => Some(serde_json::to_string(v).unwrap_or_default()),
    }
}

fn scalar_or_json(v: &Value) -> Option<String> {
    match v {
        Value::Object(_) | Value::Array(_) => Some(serde_json::to_string(v).unwrap_or_default()),
        other => scalar_text(other),
    }
}

/// All paths that point at arrays (record-path candidates), root first.
pub fn json_record_paths(value: &Value) -> Vec<String> {
    let mut out = Vec::new();
    collect_array_paths(value, "", &mut out);
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn collect_array_paths(value: &Value, prefix: &str, out: &mut Vec<String>) {
    match value {
        Value::Array(_) => out.push(prefix.to_string()),
        Value::Object(map) => {
            for (k, v) in map {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                collect_array_paths(v, &path, out);
            }
        }
        _ => {}
    }
}

pub fn resolve_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    if path.is_empty() {
        return Some(root);
    }
    let mut cur = root;
    for seg in path.split('.') {
        if seg.is_empty() {
            continue;
        }
        cur = match cur {
            Value::Object(map) => map.get(seg)?,
            Value::Array(arr) => {
                let idx: usize = seg.parse().ok()?;
                arr.get(idx)?
            }
            _ => return None,
        };
    }
    Some(cur)
}

/// The value whose elements become records under `path`.
fn records_at<'a>(root: &'a Value, path: &str) -> Option<Vec<&'a Value>> {
    let target = resolve_path(root, path)?;
    match target {
        Value::Array(items) => Some(items.iter().collect()),
        Value::Object(_) => Some(vec![target]),
        _ => None,
    }
}

fn auto_record_path(root: &Value) -> String {
    // Prefer the first array of objects found breadth-first.
    let paths = json_record_paths(root);
    for p in &paths {
        if let Some(v) = resolve_path(root, p) {
            if let Value::Array(items) = v {
                if items.iter().any(|i| i.is_object()) {
                    return p.clone();
                }
            }
        }
    }
    paths.first().cloned().unwrap_or_default()
}

fn union_fields(records: &[Value], flatten: bool) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut order: Vec<String> = Vec::new();
    for r in records {
        let mut pairs = Vec::new();
        flatten_value(r, "", flatten, &mut pairs);
        for (k, _) in pairs {
            if seen.insert(k.clone()) {
                order.push(k);
            }
        }
    }
    order
}

fn row_for(record: &Value, fields: &[String], flatten: bool) -> Vec<Option<String>> {
    let mut pairs: Vec<(String, Option<String>)> = Vec::new();
    flatten_value(record, "", flatten, &mut pairs);
    let map: BTreeMap<String, Option<String>> = pairs.into_iter().collect();
    fields
        .iter()
        .map(|f| map.get(f).cloned().flatten())
        .collect()
}

fn headers_for(
    paths: &[String],
    records: &[Value],
    flatten: bool,
    detect: bool,
) -> Vec<FieldHeader> {
    let labels: Vec<String> = paths.to_vec();
    let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); paths.len()];
    for r in records.iter().take(200) {
        let row = row_for(r, paths, flatten);
        for (i, v) in row.into_iter().enumerate() {
            if i < sampled.len() {
                sampled[i].push(v);
            }
        }
    }
    make_field_headers(&labels, &sampled, detect)
}

impl JsonReader {
    fn load_lines(&self, path: &Path) -> Result<Vec<Value>> {
        let f = std::fs::File::open(path)?;
        let reader = BufReader::new(f);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        for (i, line) in reader.lines().enumerate() {
            let line = line?;
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(t) {
                Ok(v) => out.push(v),
                Err(e) => warnings.push(format!("line {}: {}", i + 1, e)),
            }
        }
        let _ = warnings;
        Ok(out)
    }

    fn dataset_name(path: &Path, selector: &str) -> String {
        if selector.is_empty() {
            file_stem(path)
        } else {
            selector.rsplit('.').next().unwrap_or(selector).to_string()
        }
    }
}

impl ImportReader for JsonReader {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, self.format);
        if self.is_lines() {
            a.encoding = Some("utf-8".into());
            let f = std::fs::File::open(path)?;
            let reader = BufReader::new(f);
            let mut count = 0u64;
            let mut first: Vec<Value> = Vec::new();
            for line in reader.lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                count += 1;
                if first.len() < 5 {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        first.push(v);
                    }
                }
            }
            let fields = union_fields(&first, options.flatten_json);
            a.total_rows = count;
            a.total_columns = fields.len() as u64;
            a.json_paths = vec![String::new()];
            a.sample_rows = first
                .iter()
                .map(|r| {
                    row_for(r, &fields, options.flatten_json)
                        .iter()
                        .map(|c| c.clone().unwrap_or_default())
                        .collect()
                })
                .collect();
            a.sheets = vec![SheetAnalysis {
                name: file_stem(path),
                selector: String::new(),
                rows: count,
                columns: fields.len() as u64,
                has_headers: false,
                sample_rows: a.sample_rows.clone(),
            }];
            a.can_import = count > 0;
            return Ok(a);
        }

        let text =
            std::fs::read_to_string(path).map_err(|e| datanest_core::DataNestError::Parse {
                path: path.to_string_lossy().to_string(),
                message: e.to_string(),
            })?;
        let root: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(v) => v,
            Err(e) => {
                a.can_import = false;
                a.error = Some(e.to_string());
                return Ok(a);
            }
        };
        a.encoding = Some("utf-8".into());
        let paths = json_record_paths(&root);
        a.json_paths = paths.clone();
        let chosen = options
            .json_record_path
            .clone()
            .unwrap_or_else(|| auto_record_path(&root));
        let records: Vec<Value> = records_at(&root, &chosen)
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect();
        let fields = union_fields(&records, options.flatten_json);
        a.total_rows = records.len() as u64;
        a.total_columns = fields.len() as u64;
        a.sample_rows = records
            .iter()
            .take(5)
            .map(|r| {
                row_for(r, &fields, options.flatten_json)
                    .iter()
                    .map(|c| c.clone().unwrap_or_default())
                    .collect()
            })
            .collect();
        a.sheets = vec![SheetAnalysis {
            name: Self::dataset_name(path, &chosen),
            selector: chosen.clone(),
            rows: records.len() as u64,
            columns: fields.len() as u64,
            has_headers: false,
            sample_rows: a.sample_rows.clone(),
        }];
        a.can_import = !records.is_empty() || matches!(root, Value::Array(_));
        if !a.can_import {
            a.error = Some("no record array found at the selected path".into());
        }
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let chosen = item
            .selector
            .clone()
            .filter(|s| self.is_lines() || !s.is_empty())
            .or_else(|| options.json_record_path.clone())
            .unwrap_or_default();

        if self.is_lines() {
            // Two passes: pass 1 collects the union of flattened keys.
            let f = std::fs::File::open(path)?;
            let reader = BufReader::new(f);
            let mut field_order: Vec<String> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            let mut total_first: Vec<Value> = Vec::new();
            for line in reader.lines() {
                let line = line?;
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let v: Value = match serde_json::from_str(t) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if total_first.len() < 200 {
                    total_first.push(v.clone());
                }
                let mut pairs = Vec::new();
                flatten_value(&v, "", options.flatten_json, &mut pairs);
                for (k, _) in pairs {
                    if seen.insert(k.clone()) {
                        field_order.push(k);
                    }
                }
            }
            let fields = headers_for(
                &field_order,
                &total_first,
                options.flatten_json,
                options.type_detection,
            );
            sink.begin_dataset(DatasetHeader {
                name: file_stem(path),
                kind: DatasetKind::Records,
                selector: Some(chosen.clone()),
                fields,
                source_encoding: Some("utf-8".into()),
                source_delimiter: None,
                has_header: false,
            })?;
            let f2 = std::fs::File::open(path)?;
            let reader2 = BufReader::new(f2);
            let mut records = 0i64;
            let mut skipped = 0i64;
            let mut warnings = Vec::new();
            let mut idx: i64 = 0;
            for line in reader2.lines() {
                let line = line?;
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let v: Value = match serde_json::from_str(t) {
                    Ok(v) => v,
                    Err(e) => {
                        skipped += 1;
                        warnings.push(format!("line {}: {}", idx + 1, e));
                        idx += 1;
                        continue;
                    }
                };
                sink.push_row_at(row_for(&v, &field_order, options.flatten_json), Some(idx))?;
                records += 1;
                idx += 1;
            }
            let mut outcome = sink.end_dataset()?;
            outcome.records = records;
            outcome.skipped = skipped;
            outcome.warnings.extend(warnings);
            return Ok(outcome);
        }

        let text = std::fs::read_to_string(path)?;
        let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let chosen = if chosen.is_empty() && options.json_record_path.is_none() {
            auto_record_path(&root)
        } else {
            chosen
        };
        let records_owned: Vec<Value> = match resolve_path(&root, &chosen) {
            Some(Value::Array(items)) => items.clone(),
            Some(Value::Object(_)) => vec![resolve_path(&root, &chosen).unwrap().clone()],
            _ => vec![],
        };
        let fields = headers_for(
            &union_fields(&records_owned, options.flatten_json),
            &records_owned.iter().take(200).cloned().collect::<Vec<_>>(),
            options.flatten_json,
            options.type_detection,
        );
        let field_paths: Vec<String> = fields.iter().map(|f| f.label.clone()).collect();
        sink.begin_dataset(DatasetHeader {
            name: Self::dataset_name(path, &chosen),
            kind: DatasetKind::Records,
            selector: Some(chosen.clone()),
            fields,
            source_encoding: Some("utf-8".into()),
            source_delimiter: None,
            has_header: false,
        })?;
        let mut records = 0i64;
        for (i, r) in records_owned.iter().enumerate() {
            sink.push_row_at(
                row_for(r, &field_paths, options.flatten_json),
                Some(i as i64),
            )?;
            records += 1;
        }
        let mut outcome = sink.end_dataset()?;
        outcome.records = records;
        Ok(outcome)
    }
}
