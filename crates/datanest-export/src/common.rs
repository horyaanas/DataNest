use datanest_core::model::ExportOptions;
use datanest_core::text::classify_value;
use datanest_core::ValueType;

pub fn delimiter_byte(options: &ExportOptions, default: u8) -> u8 {
    match options.delimiter.as_deref() {
        Some(",") | Some("comma") => b',',
        Some(";") | Some("semicolon") => b';',
        Some("\t") | Some("tab") => b'\t',
        Some("|") => b'|',
        Some(other) if other.len() == 1 => other.as_bytes()[0],
        _ => default,
    }
}

pub fn encoding_label(options: &ExportOptions) -> String {
    options
        .encoding
        .clone()
        .unwrap_or_else(|| "utf-8-bom".to_string())
}

/// Optionally reformat ISO dates/datetimes with a user strftime pattern.
pub fn format_value(raw: &str, options: &ExportOptions) -> String {
    let Some(fmt) = options.date_format.as_ref() else {
        return raw.to_string();
    };
    for pattern in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d",
    ] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(raw, pattern) {
            return dt.format(fmt).to_string();
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, pattern) {
            return d.format(fmt).to_string();
        }
    }
    raw.to_string()
}

/// JSON scalar for a cell: numbers/booleans become native JSON values unless
/// the text has leading zeros (phone numbers etc. must stay strings).
pub fn json_scalar(text: &str) -> serde_json::Value {
    let t = text.trim();
    match classify_value(Some(t)) {
        ValueType::Integer => t
            .parse::<i64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| serde_json::Value::String(text.to_string())),
        ValueType::Decimal => t
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(text.to_string())),
        ValueType::Boolean => serde_json::Value::Bool(t.eq_ignore_ascii_case("true")),
        _ => serde_json::Value::String(text.to_string()),
    }
}

pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn html_escape(text: &str) -> String {
    xml_escape(text)
}

/// Unique, Excel-safe sheet name (max 31 chars, no forbidden characters).
pub fn sheet_name(raw: &str, fallback: &str) -> String {
    let mut cleaned: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | '?' | '*' | '[' | ']' | ':' => '_',
            c => c,
        })
        .collect();
    cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        cleaned = fallback.to_string();
    }
    cleaned.chars().take(31).collect()
}

pub fn sanitize_sqlite_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}

pub fn file_len(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Encode a full text payload in the requested encoding and write it out.
pub fn write_text_file(
    path: &std::path::Path,
    text: &str,
    encoding: &str,
) -> datanest_core::Result<u64> {
    let bytes: Vec<u8> = match encoding {
        "utf-8-bom" => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(text.as_bytes());
            v
        }
        "windows-1256" => {
            let enc = encoding_rs::Encoding::for_label(b"windows-1256")
                .unwrap_or(encoding_rs::WINDOWS_1252);
            let (cow, _, _) = enc.encode(text);
            cow.into_owned()
        }
        "windows-1252" => {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.encode(text);
            cow.into_owned()
        }
        "utf-16le" => text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(),
        "utf-16be" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
        _ => text.as_bytes().to_vec(),
    };
    std::fs::write(path, &bytes)?;
    Ok(bytes.len() as u64)
}
