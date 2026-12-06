use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use std::collections::BTreeMap;
use std::path::Path;

pub struct VcfReader;

#[derive(Clone, Debug)]
struct Contact {
    /// ordered (key, label, value)
    props: Vec<(String, String, String)>,
}

fn label_for(prop: &str) -> String {
    match prop {
        "FN" => "Full name",
        "N" => "Name",
        "TEL" => "Phone",
        "EMAIL" => "Email",
        "ORG" => "Organization",
        "TITLE" => "Title",
        "ADR" => "Address",
        "NOTE" => "Note",
        "URL" => "Website",
        "BDAY" => "Birthday",
        "ANNIVERSARY" => "Anniversary",
        "PHOTO" => "Photo",
        "GENDER" => "Gender",
        "NICKNAME" => "Nickname",
        "CATEGORIES" => "Categories",
        "TZ" => "Time zone",
        "GEO" => "Location",
        _ => return prop.to_string(),
    }
    .to_string()
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn clean_value(prop: &str, raw: &str) -> String {
    let v = unescape(raw.trim());
    match prop {
        "N" | "ADR" | "ORG" => v
            .split(';')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        "CATEGORIES" => v.replace(',', ", "),
        _ => v,
    }
}

fn parse_contacts(text: &str) -> Vec<Contact> {
    // Unfold continuation lines (starting with space/tab).
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if (line.starts_with(' ') || line.starts_with('\t')) && !lines.is_empty() {
            let last = lines.len() - 1;
            let extra = line.trim_start().to_string();
            lines[last].push_str(&extra);
        } else {
            lines.push(line.to_string());
        }
    }

    let mut contacts = Vec::new();
    let mut current: Vec<(String, String, String)> = Vec::new();
    let mut in_card = false;
    for line in &lines {
        let upper = line.trim().to_ascii_uppercase();
        if upper == "BEGIN:VCARD" {
            in_card = true;
            current = Vec::new();
            continue;
        }
        if upper == "END:VCARD" {
            if in_card {
                contacts.push(Contact {
                    props: current.clone(),
                });
            }
            in_card = false;
            current.clear();
            continue;
        }
        if !in_card {
            continue;
        }
        let Some(colon) = line.find(':') else {
            continue;
        };
        let (left, right) = line.split_at(colon);
        let value = &right[1..];
        let prop_raw = left.split(';').next().unwrap_or(left).trim();
        // Group-prefixed properties look like "item1.EMAIL".
        let prop = prop_raw
            .rsplit('.')
            .next()
            .unwrap_or(prop_raw)
            .trim()
            .to_ascii_uppercase();
        if prop.is_empty() || matches!(prop.as_str(), "VERSION" | "PRODID" | "REV" | "UID") {
            // REV/UID are kept below via fallthrough? Keep them as fields:
            if prop == "VERSION" || prop == "PRODID" {
                continue;
            }
        }
        let clean = clean_value(&prop, value);
        current.push((prop.clone(), label_for(&prop), clean));
    }
    if in_card && !current.is_empty() {
        contacts.push(Contact { props: current });
    }
    contacts
}

fn union_keys(contacts: &[Contact]) -> Vec<(String, String)> {
    let mut order: Vec<(String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for c in contacts {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (prop, label, _) in &c.props {
            let n = counts.entry(prop.clone()).or_insert(0);
            *n += 1;
            let key = if *n == 1 {
                prop.clone()
            } else {
                format!("{prop}_{n}")
            };
            if seen.insert(key.clone()) {
                let disp = if *n == 1 {
                    label.clone()
                } else {
                    format!("{label} {n}")
                };
                order.push((key, disp));
            }
        }
    }
    order
}

fn row_for(contact: &Contact, keys: &[(String, String)]) -> Vec<Option<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (prop, _, value) in &contact.props {
        map.entry(prop.clone()).or_default().push(value.clone());
    }
    keys.iter()
        .map(|(key, _)| {
            let (prop, occ) = match key.rsplit_once('_') {
                Some((p, n)) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => {
                    (p.to_string(), n.parse::<usize>().unwrap_or(1))
                }
                _ => (key.clone(), 1usize),
            };
            map.get(&prop)
                .and_then(|vals| vals.get(occ - 1))
                .cloned()
                .filter(|v| !v.trim().is_empty())
        })
        .collect()
}

impl VcfReader {
    fn load(path: &Path) -> Result<(Vec<Contact>, String)> {
        let sample = read_sample(path, 64 * 1024)?;
        let encoding = detect_encoding(&sample);
        let bytes = std::fs::read(path)?;
        let text = if is_utf8_family(&encoding) {
            String::from_utf8_lossy(strip_bom(&bytes)).into_owned()
        } else {
            decode_bytes(&bytes, &encoding)
        };
        Ok((parse_contacts(&text), encoding))
    }
}

impl ImportReader for VcfReader {
    fn format(&self) -> DataFormat {
        DataFormat::Vcf
    }

    fn analyze(&self, path: &Path, _options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, DataFormat::Vcf);
        let (contacts, encoding) = Self::load(path)?;
        a.encoding = Some(encoding);
        let keys = union_keys(&contacts);
        a.total_rows = contacts.len() as u64;
        a.total_columns = keys.len() as u64;
        a.sample_rows = contacts
            .iter()
            .take(5)
            .map(|c| {
                row_for(c, &keys)
                    .iter()
                    .map(|v| v.clone().unwrap_or_default())
                    .collect()
            })
            .collect();
        a.sheets = vec![SheetAnalysis {
            name: "Contacts".to_string(),
            selector: "Contacts".to_string(),
            rows: contacts.len() as u64,
            columns: keys.len() as u64,
            has_headers: false,
            sample_rows: a.sample_rows.clone(),
        }];
        a.can_import = !contacts.is_empty();
        if !a.can_import {
            a.error = Some("no vCard contacts found (missing BEGIN:VCARD)".into());
        }
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        _item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let (contacts, encoding) = Self::load(path)?;
        let keys = union_keys(&contacts);
        let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); keys.len()];
        for c in contacts.iter().take(200) {
            let row = row_for(c, &keys);
            for (i, v) in row.into_iter().enumerate() {
                sampled[i].push(v);
            }
        }
        // Keys keep the original vCard property names (TEL, TEL_2, ...) so
        // write-back can locate the exact property line again.
        let fields = make_field_headers_with_keys(&keys, &sampled, options.type_detection);
        sink.begin_dataset(DatasetHeader {
            name: "Contacts".to_string(),
            kind: DatasetKind::Contacts,
            selector: Some("Contacts".to_string()),
            fields,
            source_encoding: Some(encoding),
            source_delimiter: None,
            has_header: false,
        })?;
        let mut records = 0i64;
        for (i, c) in contacts.iter().enumerate() {
            sink.push_row_at(row_for(c, &keys), Some(i as i64))?;
            records += 1;
        }
        let mut outcome = sink.end_dataset()?;
        outcome.records = records;
        Ok(outcome)
    }
}
