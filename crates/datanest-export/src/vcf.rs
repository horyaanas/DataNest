use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use std::path::Path;

pub struct VcfWriter;

fn esc(v: &str) -> String {
    v.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn folded(line: &str) -> String {
    // Fold long lines at 75 octets per RFC 6350 (continuation space).
    let mut out = String::new();
    let mut count = 0usize;
    for c in line.chars() {
        let len = c.len_utf8();
        if count + len > 74 {
            out.push_str("\r\n ");
            count = 1;
        }
        out.push(c);
        count += len;
    }
    out
}

fn prop_for(field: &ExportField) -> Option<&'static str> {
    let k = format!(
        "{} {}",
        field.key.to_lowercase(),
        field.label.to_lowercase()
    );
    let has = |needles: &[&str]| needles.iter().any(|n| k.contains(n));
    if has(&["email", "mail", "بريد", "ایمیل"]) {
        Some("EMAIL")
    } else if has(&[
        "phone",
        "tel",
        "mobile",
        "cellular",
        "هاتف",
        "جوال",
        "موبايل",
        "رقم",
    ]) {
        Some("TEL")
    } else if has(&["org", "company", "organization", "شركة", "منظمة", "جهة"]) {
        Some("ORG")
    } else if has(&["title", "job", "position", "وظيفة", "منصب", "مسمى"]) {
        Some("TITLE")
    } else if has(&["address", "عنوان", "العنوان"]) && !has(&["email", "بريد"]) {
        Some("ADR")
    } else if has(&["note", "ملاحظ", "ملحوظة", "وصف"]) {
        Some("NOTE")
    } else if has(&["url", "web", "site", "موقع"]) {
        Some("URL")
    } else if has(&["birth", "bday", "ميلاد"]) {
        Some("BDAY")
    } else {
        None
    }
}

fn looks_like_name(field: &ExportField) -> bool {
    let k = format!(
        "{} {}",
        field.key.to_lowercase(),
        field.label.to_lowercase()
    );
    ["name", "الاسم", "اسم", "full", "title_field"]
        .iter()
        .any(|n| k.contains(n))
}

impl ExportWriter for VcfWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Vcf
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        let mut s = String::new();
        for row in &table.rows {
            // FN: first name-like field, else first non-empty field.
            let mut full_name: Option<String> = None;
            for (i, f) in table.fields.iter().enumerate() {
                if looks_like_name(f) {
                    if let Some(v) = row
                        .get(i)
                        .cloned()
                        .flatten()
                        .filter(|x| !x.trim().is_empty())
                    {
                        full_name = Some(v);
                        break;
                    }
                }
            }
            if full_name.is_none() {
                for v in row.iter().flatten() {
                    if !v.trim().is_empty() {
                        full_name = Some(v.clone());
                        break;
                    }
                }
            }
            s.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
            if let Some(name) = &full_name {
                s.push_str(&folded(&format!("FN:{}", esc(name))));
                s.push_str("\r\n");
            }
            for (i, field) in table.fields.iter().enumerate() {
                let Some(v) = row
                    .get(i)
                    .cloned()
                    .flatten()
                    .filter(|x| !x.trim().is_empty())
                else {
                    continue;
                };
                let v = format_value(&v, options);
                if Some(&v) == full_name.as_ref() && looks_like_name(field) {
                    continue;
                }
                match prop_for(field) {
                    Some(prop) => {
                        s.push_str(&folded(&format!("{prop}:{}", esc(&v))));
                        s.push_str("\r\n");
                    }
                    None => {
                        // Preserve unknown columns so no data is lost.
                        let key: String = field
                            .key
                            .chars()
                            .map(|c| {
                                if c.is_alphanumeric() || c == '-' {
                                    c.to_ascii_uppercase()
                                } else {
                                    '-'
                                }
                            })
                            .collect();
                        let key = key.trim_matches('-').to_string();
                        s.push_str(&folded(&format!("X-DATANEST-{key}:{}", esc(&v))));
                        s.push_str("\r\n");
                    }
                }
            }
            s.push_str("END:VCARD\r\n");
        }
        write_text_file(destination, &s, "utf-8")
    }
}
