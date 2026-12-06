use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::SourceWriter;
use datanest_core::text::classify_value;
use datanest_core::{DataNestError, Result, ValueType};
use serde_json::{Map, Value};
use std::path::Path;

pub struct JsonWriter;
pub struct JsonLinesWriter;

#[derive(Clone, Debug)]
enum Seg {
    Key(String),
    Index(usize),
}

fn split_path(path: &str) -> Vec<Seg> {
    let mut segs = Vec::new();
    for part in path.split('.') {
        if part.is_empty() {
            continue;
        }
        if let Some(open) = part.find('[') {
            let name = &part[..open];
            if !name.is_empty() {
                segs.push(Seg::Key(name.to_string()));
            }
            let mut rest = &part[open..];
            while let Some(close) = rest.find(']') {
                let inside = &rest[1..close];
                match inside.parse::<usize>() {
                    Ok(i) => segs.push(Seg::Index(i)),
                    Err(_) => segs.push(Seg::Key(inside.to_string())),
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
            segs.push(Seg::Key(part.to_string()));
        }
    }
    segs
}

fn get_at<'a>(root: &'a Value, segs: &[Seg]) -> Option<&'a Value> {
    let mut cur = root;
    for seg in segs {
        cur = match (cur, seg) {
            (Value::Object(map), Seg::Key(k)) => map.get(k)?,
            (Value::Array(arr), Seg::Index(i)) => arr.get(*i)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn set_at(root: &mut Value, segs: &[Seg], value: Value) {
    if segs.is_empty() {
        *root = value;
        return;
    }
    match &segs[0] {
        Seg::Key(key) => {
            if !root.is_object() {
                *root = Value::Object(Map::new());
            }
            let obj = root.as_object_mut().unwrap();
            let entry = obj.entry(key.clone()).or_insert_with(|| match segs.get(1) {
                Some(Seg::Index(_)) => Value::Array(Vec::new()),
                _ => Value::Object(Map::new()),
            });
            if segs.len() == 1 {
                *entry = value;
            } else {
                set_at(entry, &segs[1..], value);
            }
        }
        Seg::Index(idx) => {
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
                if arr[*idx].is_null() {
                    arr[*idx] = match segs.get(1) {
                        Some(Seg::Index(_)) => Value::Array(Vec::new()),
                        _ => Value::Object(Map::new()),
                    };
                }
                let mut child = arr[*idx].clone();
                set_at(&mut child, &segs[1..], value);
                arr[*idx] = child;
            }
        }
    }
}

fn to_json_value(raw: Option<&str>, existing: Option<&Value>) -> Value {
    let Some(text) = raw else {
        return Value::Null;
    };
    // Flattened scalar arrays were imported joined with ", ": writing them
    // back as an array keeps the original shape when the shape is known.
    if let Some(Value::Array(arr)) = existing {
        if arr.iter().all(|v| !v.is_object() && !v.is_array()) {
            return Value::Array(text.split(", ").map(|p| scalar(p)).collect());
        }
    }
    scalar(text)
}

fn scalar(text: &str) -> Value {
    let t = text.trim();
    match classify_value(Some(t)) {
        ValueType::Integer => t
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| Value::String(text.to_string())),
        ValueType::Decimal => t
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(text.to_string())),
        ValueType::Boolean => Value::Bool(t.eq_ignore_ascii_case("true")),
        _ => Value::String(text.to_string()),
    }
}

fn resolve_records_mut<'a>(
    root: &'a mut Value,
    selector: Option<&str>,
) -> Result<&'a mut Vec<Value>> {
    let path = selector.unwrap_or("");
    if path.is_empty() {
        return match root {
            Value::Array(arr) => Ok(arr),
            Value::Object(_) => Err(DataNestError::Other(
                "JSON root is an object; a record path selector is required".into(),
            )),
            _ => Err(DataNestError::Other(
                "JSON root is not a record array".into(),
            )),
        };
    }
    let segs: Vec<Seg> = path
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|s| match s.parse::<usize>() {
            Ok(i) if s.chars().all(|c| c.is_ascii_digit()) => Seg::Index(i),
            _ => Seg::Key(s.to_string()),
        })
        .collect();
    let mut target: &mut Value = root;
    for seg in &segs {
        target = match (target, seg) {
            (Value::Object(map), Seg::Key(k)) => match map.get_mut(k) {
                Some(v) => v,
                None => {
                    return Err(DataNestError::Other(format!(
                        "record path '{path}' was not found"
                    )))
                }
            },
            (Value::Array(arr), Seg::Index(i)) => match arr.get_mut(*i) {
                Some(v) => v,
                None => {
                    return Err(DataNestError::Other(format!(
                        "record path '{path}' was not found"
                    )))
                }
            },
            _ => {
                return Err(DataNestError::Other(format!(
                    "record path '{path}' was not found"
                )))
            }
        };
    }
    match target {
        Value::Array(arr) => Ok(arr),
        _ => Err(DataNestError::Other(format!(
            "record path '{path}' is not an array"
        ))),
    }
}

impl SourceWriter for JsonWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Json
    }

    fn check(
        &self,
        path: &Path,
        stored_hash: Option<&str>,
        can_write: bool,
    ) -> Result<SourceCheck> {
        Ok(source_check(path, stored_hash, can_write, None))
    }

    fn write_record(&self, request: &SourceWriteRequest) -> Result<WriteOutcome> {
        let source = Path::new(&request.source_path);
        let text = String::from_utf8_lossy(&std::fs::read(source)?).into_owned();
        let mut root: Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| {
                DataNestError::Parse {
                    path: source.to_string_lossy().to_string(),
                    message: e.to_string(),
                }
            })?;
        let idx = request
            .source_row
            .ok_or_else(|| DataNestError::InvalidInput("record has no source row".into()))?
            .max(0) as usize;
        let field_segs = split_path(&request.field_label);
        if field_segs.is_empty() {
            return Err(DataNestError::InvalidInput("empty field path".into()));
        }
        let new_raw = request.value.clone();
        {
            let records = resolve_records_mut(&mut root, request.selector.as_deref())?;
            if idx >= records.len() {
                return Err(DataNestError::Other(format!(
                    "record index {idx} out of range ({} records)",
                    records.len()
                )));
            }
            let existing = get_at(&records[idx], &field_segs).cloned();
            let value = to_json_value(new_raw.as_deref(), existing.as_ref());
            set_at(&mut records[idx], &field_segs, value);
        }
        let session = WriteSession::begin(
            source,
            request.expected_hash.as_deref(),
            Path::new(&request.backup_dir),
        )?;
        let pretty = serde_json::to_string_pretty(&root).map_err(DataNestError::Json)?;
        std::fs::write(session.tmp_path(), encode(&pretty, Some("utf-8")))?;
        session.commit(&|tmp| {
            let t = String::from_utf8_lossy(&std::fs::read(tmp)?).into_owned();
            let parsed: Value = serde_json::from_str(&t)
                .map_err(|e| DataNestError::Other(format!("validation parse failed: {e}")))?;
            // Re-resolve and compare the affected leaf.
            let segs: Vec<Seg> = field_segs.clone();
            let mut probe_root = parsed;
            let records = resolve_records_mut(&mut probe_root, request.selector.as_deref())?;
            let got = get_at(&records[idx], &segs).cloned();
            let want = to_json_value(new_raw.as_deref(), None);
            if got != Some(want) {
                // Scalar arrays are compared loosely (stringified form).
                let got_s = got.map(|v| match v {
                    Value::String(s) => s,
                    other => other.to_string(),
                });
                let want_s = new_raw.clone().unwrap_or_default();
                if got_s.as_deref() != Some(want_s.as_str()) {
                    return Err(DataNestError::Other(
                        "validation failed: written value does not match".into(),
                    ));
                }
            }
            Ok(())
        })
    }
}

impl SourceWriter for JsonLinesWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Jsonl
    }

    fn check(
        &self,
        path: &Path,
        stored_hash: Option<&str>,
        can_write: bool,
    ) -> Result<SourceCheck> {
        Ok(source_check(path, stored_hash, can_write, None))
    }

    fn write_record(&self, request: &SourceWriteRequest) -> Result<WriteOutcome> {
        let source = Path::new(&request.source_path);
        let text = String::from_utf8_lossy(&std::fs::read(source)?).into_owned();
        let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let target_idx = request
            .source_row
            .ok_or_else(|| DataNestError::InvalidInput("record has no source row".into()))?
            .max(0) as usize;
        // Map the Nth non-empty line (the importer's index) to a line number.
        let mut seen = 0usize;
        let mut line_no: Option<usize> = None;
        for (i, line) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            if seen == target_idx {
                line_no = Some(i);
                break;
            }
            seen += 1;
        }
        let line_no = line_no.ok_or_else(|| {
            DataNestError::Other(format!("record index {target_idx} out of range"))
        })?;
        let mut obj: Value = serde_json::from_str(lines[line_no].trim())
            .map_err(|e| DataNestError::Other(e.to_string()))?;
        let segs = split_path(&request.field_label);
        let existing = get_at(&obj, &segs).cloned();
        let value = to_json_value(request.value.as_deref(), existing.as_ref());
        set_at(&mut obj, &segs, value);
        lines[line_no] = serde_json::to_string(&obj).map_err(DataNestError::Json)?;
        let expected_line = lines[line_no].clone();
        let new_raw = request.value.clone();

        let session = WriteSession::begin(
            source,
            request.expected_hash.as_deref(),
            Path::new(&request.backup_dir),
        )?;
        let mut out_text = lines.join("\n");
        if text.ends_with('\n') {
            out_text.push('\n');
        }
        std::fs::write(session.tmp_path(), encode(&out_text, Some("utf-8")))?;
        session.commit(&|tmp| {
            let t = String::from_utf8_lossy(&std::fs::read(tmp)?).into_owned();
            let check_lines: Vec<String> = t.lines().map(|l| l.to_string()).collect();
            if check_lines.len() != lines.len() {
                return Err(DataNestError::Other(
                    "validation failed: line count changed".into(),
                ));
            }
            if check_lines[line_no] != expected_line {
                let parsed: Value = serde_json::from_str(&check_lines[line_no])
                    .map_err(|e| DataNestError::Other(e.to_string()))?;
                let got = get_at(&parsed, &segs).cloned();
                let want = to_json_value(new_raw.as_deref(), None);
                if got != Some(want) {
                    return Err(DataNestError::Other(
                        "validation failed: written value does not match".into(),
                    ));
                }
            }
            Ok(())
        })
    }
}
