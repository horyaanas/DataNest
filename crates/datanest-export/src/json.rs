use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use serde_json::{Map, Value};
use std::path::Path;

pub struct JsonWriter {
    format: DataFormat,
}

impl JsonWriter {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
}

/// Split a flattened field path such as `address.city` or `items[0].name`
/// into segments: names and array indexes.
fn split_path(path: &str) -> Vec<PathSeg> {
    let mut segs = Vec::new();
    for part in path.split('.') {
        if part.is_empty() {
            continue;
        }
        let mut name = String::new();
        let mut rest = part;
        if let Some(open) = part.find('[') {
            name = part[..open].to_string();
            rest = &part[open..];
            if !name.is_empty() {
                segs.push(PathSeg::Key(name));
            }
            while let Some(close) = rest.find(']') {
                let inside = &rest[1..close];
                match inside.parse::<usize>() {
                    Ok(idx) => segs.push(PathSeg::Index(idx)),
                    Err(_) => segs.push(PathSeg::Key(inside.to_string())),
                }
                rest = if close + 1 < rest.len() {
                    &rest[close + 1..]
                } else {
                    ""
                };
                if rest.is_empty() {
                    break;
                }
            }
        } else {
            segs.push(PathSeg::Key(part.to_string()));
        }
    }
    segs
}

#[derive(Clone, Debug)]
enum PathSeg {
    Key(String),
    Index(usize),
}

fn set_nested(root: &mut Value, segs: &[PathSeg], value: Value) {
    if segs.is_empty() {
        *root = value;
        return;
    }
    match &segs[0] {
        PathSeg::Key(key) => {
            if !root.is_object() {
                *root = Value::Object(Map::new());
            }
            let obj = root.as_object_mut().unwrap();
            let entry = obj.entry(key.clone()).or_insert_with(|| match segs.get(1) {
                Some(PathSeg::Index(_)) => Value::Array(Vec::new()),
                _ => Value::Object(Map::new()),
            });
            if segs.len() == 1 {
                *entry = value;
            } else {
                set_nested(entry, &segs[1..], value);
            }
        }
        PathSeg::Index(idx) => {
            if !root.is_array() {
                *root = Value::Array(Vec::new());
            }
            let arr = root.as_array_mut().unwrap();
            while arr.len() <= *idx {
                arr.push(Value::Null);
            }
            if segs.len() == 1 {
                arr[*idx] = value;
            } else {
                let placeholder = match segs.get(1) {
                    Some(PathSeg::Index(_)) => Value::Array(Vec::new()),
                    _ => Value::Object(Map::new()),
                };
                if arr[*idx].is_null() {
                    arr[*idx] = placeholder;
                }
                let mut child = arr[*idx].clone();
                set_nested(&mut child, &segs[1..], value);
                arr[*idx] = child;
            }
        }
    }
}

pub fn row_to_value(
    table: &ExportTable,
    row: &[Option<String>],
    nested: bool,
    options: &ExportOptions,
) -> Value {
    let mut root = Value::Object(Map::new());
    let mut used_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, field) in table.fields.iter().enumerate() {
        let raw = row.get(i).cloned().flatten();
        let value = match raw.as_deref() {
            None => Value::Null,
            Some(v) => json_scalar(&format_value(v, options)),
        };
        if nested {
            let segs = split_path(&field.label);
            if segs.is_empty() {
                continue;
            }
            if segs.len() == 1 {
                if let PathSeg::Key(k) = &segs[0] {
                    let mut key = k.clone();
                    let mut n = 2;
                    while used_keys.contains(&key) {
                        key = format!("{k}_{n}");
                        n += 1;
                    }
                    used_keys.insert(key.clone());
                    set_nested(&mut root, &[PathSeg::Key(key)], value);
                    continue;
                }
            }
            set_nested(&mut root, &segs, value);
        } else {
            let mut key = field.label.clone();
            let base = key.clone();
            let mut n = 2;
            while used_keys.contains(&key) {
                key = format!("{base}_{n}");
                n += 1;
            }
            used_keys.insert(key.clone());
            if let Value::Object(map) = &mut root {
                map.insert(key, value);
            }
        }
    }
    root
}

impl ExportWriter for JsonWriter {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        let nested = !options.flatten_json;
        let mut text = String::new();
        if self.format == DataFormat::Json {
            let rows: Vec<Value> = table
                .rows
                .iter()
                .map(|r| row_to_value(table, r, nested, options))
                .collect();
            text = serde_json::to_string_pretty(&Value::Array(rows))
                .map_err(datanest_core::DataNestError::Json)?;
            text.push('\n');
        } else {
            for row in &table.rows {
                let v = row_to_value(table, row, nested, options);
                text.push_str(
                    &serde_json::to_string(&v).map_err(datanest_core::DataNestError::Json)?,
                );
                text.push('\n');
            }
        }
        // JSON must not carry a UTF-8 BOM: strict parsers reject it.
        let label = match encoding_label(options).as_str() {
            "utf-8-bom" => "utf-8".to_string(),
            other => other.to_string(),
        };
        write_text_file(destination, &text, &label)
    }
}
