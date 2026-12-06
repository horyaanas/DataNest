use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::SourceWriter;
use datanest_core::{DataNestError, Result};
use std::path::Path;

pub struct VcfWriter;

#[derive(Clone, Debug)]
enum Segment {
    /// Lines outside any card, preserved verbatim.
    Raw(Vec<String>),
    /// Card lines including BEGIN:VCARD / END:VCARD.
    Card(Vec<String>),
}

fn prop_name_of(line: &str) -> Option<String> {
    let left = line.split(':').next()?;
    let prop = left.split(';').next()?.trim();
    let prop = prop.rsplit('.').next().unwrap_or(prop);
    Some(prop.trim().to_ascii_uppercase())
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

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn parse_segments(text: &str) -> Vec<Segment> {
    // Unfold first for matching, but rebuild from unfolded lines on write.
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
    let mut segments: Vec<Segment> = Vec::new();
    let mut raw: Vec<String> = Vec::new();
    let mut card: Option<Vec<String>> = None;
    for line in lines {
        if line.trim().eq_ignore_ascii_case("BEGIN:VCARD") {
            if !raw.is_empty() {
                segments.push(Segment::Raw(std::mem::take(&mut raw)));
            }
            card = Some(vec![line]);
            continue;
        }
        if let Some(cur) = &mut card {
            let done = line.trim().eq_ignore_ascii_case("END:VCARD");
            cur.push(line);
            if done {
                segments.push(Segment::Card(std::mem::take(cur)));
                card = None;
            }
            continue;
        }
        raw.push(line);
    }
    if let Some(cur) = card {
        segments.push(Segment::Card(cur));
    }
    if !raw.is_empty() {
        segments.push(Segment::Raw(raw));
    }
    segments
}

fn render(segments: &[Segment]) -> String {
    let mut out = String::new();
    for seg in segments {
        match seg {
            Segment::Raw(lines) | Segment::Card(lines) => {
                for line in lines {
                    out.push_str(line);
                    out.push_str("\r\n");
                }
            }
        }
    }
    out
}

fn split_key(field_key: &str) -> (String, usize) {
    match field_key.rsplit_once('_') {
        Some((prop, n))
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && !prop.is_empty() =>
        {
            (prop.to_ascii_uppercase(), n.parse::<usize>().unwrap_or(1))
        }
        _ => (field_key.trim().to_ascii_uppercase(), 1usize),
    }
}

impl SourceWriter for VcfWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Vcf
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
        let text = decode(&std::fs::read(source)?, Some("utf-8"));
        let mut segments = parse_segments(&text);
        let card_positions: Vec<usize> = segments
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, Segment::Card(_)))
            .map(|(i, _)| i)
            .collect();
        let idx = request
            .source_row
            .ok_or_else(|| DataNestError::InvalidInput("record has no source row".into()))?
            .max(0) as usize;
        let Some(&seg_idx) = card_positions.get(idx) else {
            return Err(DataNestError::Other(format!(
                "contact index {idx} out of range ({} contacts)",
                card_positions.len()
            )));
        };
        let (prop, occurrence) = split_key(&request.field_key);
        let new_value = request.value.clone();
        let expected_count = card_positions.len();

        let Segment::Card(lines) = &mut segments[seg_idx] else {
            unreachable!()
        };
        let mut found = 0usize;
        let mut target: Option<usize> = None;
        for (i, line) in lines.iter().enumerate() {
            if prop_name_of(line).as_deref() == Some(prop.as_str()) {
                found += 1;
                if found == occurrence {
                    target = Some(i);
                    break;
                }
            }
        }
        match (target, &new_value) {
            (Some(i), Some(v)) => {
                let prefix = lines[i].split(':').next().unwrap_or("").to_string();
                lines[i] = format!("{prefix}:{}", escape(v));
            }
            (Some(i), None) => {
                lines.remove(i);
            }
            (None, Some(v)) => {
                // Append before END:VCARD, preserving every other property.
                let insert_at = lines
                    .iter()
                    .rposition(|l| l.trim().eq_ignore_ascii_case("END:VCARD"))
                    .unwrap_or(lines.len());
                lines.insert(insert_at, format!("{prop}:{}", escape(v)));
            }
            (None, None) => {
                return Err(DataNestError::NotFound(format!(
                    "property {prop} occurrence {occurrence} on contact {idx}"
                )))
            }
        }

        let session = WriteSession::begin(
            source,
            request.expected_hash.as_deref(),
            Path::new(&request.backup_dir),
        )?;
        let rendered = render(&segments);
        std::fs::write(session.tmp_path(), encode(&rendered, Some("utf-8")))?;
        session.commit(&|tmp| {
            let t = decode(&std::fs::read(tmp)?, Some("utf-8"));
            let check = parse_segments(&t);
            let check_cards: Vec<&Vec<String>> = check
                .iter()
                .filter_map(|s| match s {
                    Segment::Card(lines) => Some(lines),
                    _ => None,
                })
                .collect();
            if check_cards.len() != expected_count {
                return Err(DataNestError::Other(
                    "validation failed: contact count changed".into(),
                ));
            }
            let card = check_cards[idx];
            let mut n = 0usize;
            let mut found_value: Option<String> = None;
            for line in card.iter() {
                if prop_name_of(line).as_deref() == Some(prop.as_str()) {
                    n += 1;
                    if n == occurrence {
                        found_value = line.split_once(':').map(|(_, v)| unescape(v.trim()));
                        break;
                    }
                }
            }
            match (&new_value, found_value) {
                (Some(want), Some(got)) if got == *want => Ok(()),
                (None, None) => Ok(()),
                _ => Err(DataNestError::Other(
                    "validation failed: written value does not match".into(),
                )),
            }
        })
    }
}
