use crate::model::ValueType;

/// Arabic diacritics (harakat), Quranic marks and tatweel.
fn is_arabic_mark(c: char) -> bool {
    matches!(c,
        '\u{0610}'..='\u{061A}'
        | '\u{064B}'..='\u{065F}'
        | '\u{0670}'
        | '\u{06D6}'..='\u{06ED}'
        | '\u{0640}'
    )
}

/// Search-oriented Arabic normalisation. It never changes stored values; it is
/// only used to build and query the search index.
pub fn normalize_arabic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if is_arabic_mark(c) {
            continue;
        }
        let mapped = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' | 'ٲ' | 'ٳ' => 'ا',
            'ى' => 'ي',
            'ئ' => 'ي',
            'ؤ' => 'و',
            'ة' => 'ه',
            'ﻻ' => 'ل',
            '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}' | '\u{FEFF}' => continue,
            _ => c,
        };
        out.push(mapped);
    }
    out
}

/// Full normalisation used for substring/normalised comparisons: Arabic
/// folding, ASCII digits and lower-case Latin.
pub fn normalize_for_search(input: &str) -> String {
    let folded = normalize_arabic(input);
    let mut out = String::with_capacity(folded.len());
    let mut last_space = false;
    for c in folded.chars() {
        let c = match c {
            '\u{0660}'..='\u{0669}' => char::from_u32(c as u32 - 0x0660 + 0x30).unwrap_or(c),
            '\u{06F0}'..='\u{06F9}' => char::from_u32(c as u32 - 0x06F0 + 0x30).unwrap_or(c),
            '\u{066B}' => '.',
            '\u{066C}' | ',' => ' ',
            _ => c,
        };
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            last_space = false;
            for lower in c.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out.trim().to_string()
}

/// Normalise a whole free-text query while keeping quote and wildcard syntax.
pub fn normalize_query(query: &str) -> String {
    normalize_for_search(query)
}

/// Classify a raw cell string without losing the original text.
///
/// Leading-zero integers (phone numbers, postal codes, IDs) deliberately stay
/// `Text` so that they are never reformatted on export/write-back.
pub fn classify_value(raw: Option<&str>) -> ValueType {
    let Some(text) = raw else {
        return ValueType::Null;
    };
    let t = text.trim();
    if t.is_empty() {
        return ValueType::Null;
    }
    if t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false") {
        return ValueType::Boolean;
    }
    if is_integer(t) {
        if has_significant_leading_zero(t) {
            return ValueType::Text;
        }
        return ValueType::Integer;
    }
    if is_decimal(t) {
        return ValueType::Decimal;
    }
    if is_date(t) {
        return ValueType::Date;
    }
    if is_datetime(t) {
        return ValueType::DateTime;
    }
    ValueType::Text
}

fn has_significant_leading_zero(t: &str) -> bool {
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    digits.len() > 1 && digits.starts_with('0')
}

pub fn is_integer(t: &str) -> bool {
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
}

pub fn is_decimal(t: &str) -> bool {
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    if t.is_empty() {
        return false;
    }
    let mut dots = 0;
    let mut digits = 0;
    for c in t.chars() {
        if c == '.' {
            dots += 1;
            if dots > 1 {
                return false;
            }
        } else if c.is_ascii_digit() {
            digits += 1;
        } else {
            return false;
        }
    }
    dots == 1 && digits > 0
}

fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 {
        return false;
    }
    b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..].iter().all(u8::is_ascii_digit)
        && valid_month_day(&t[5..7], &t[8..])
}

fn is_datetime(t: &str) -> bool {
    // yyyy-mm-ddThh:mm[:ss][Z|±hh:mm]
    if t.len() < 16 || t.as_bytes().get(10) != Some(&b'T') {
        return false;
    }
    if !is_date(&t[..10]) {
        return false;
    }
    let time = &t[11..];
    let time = time
        .strip_suffix('Z')
        .unwrap_or(time)
        .split(['+', '-'])
        .next()
        .unwrap_or(time);
    let parts: Vec<&str> = time.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| p.len() >= 2 && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
}

fn valid_month_day(month: &str, day: &str) -> bool {
    let m: u32 = month.parse().unwrap_or(0);
    let d: u32 = day.parse().unwrap_or(0);
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// Build the searchable text for a record: `label value` pairs. Labels make
/// field-name searches work, values make content searches work.
pub fn build_search_document<'a, I>(pairs: I) -> String
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut doc = String::new();
    for (label, value) in pairs {
        let v = value.trim();
        if v.is_empty() {
            continue;
        }
        if !doc.is_empty() {
            doc.push('\n');
        }
        doc.push_str(label);
        doc.push_str(": ");
        doc.push_str(v);
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_folding_is_lossless_for_meaning() {
        assert_eq!(normalize_arabic("أَحْمَد"), "احمد");
        assert_eq!(normalize_arabic("مُحَمَّد"), "محمد");
        assert_eq!(normalize_arabic("عليى"), "عليي");
        assert_eq!(normalize_arabic("فاطمة"), "فاطمه");
    }

    #[test]
    fn digits_are_normalised() {
        assert_eq!(normalize_for_search("٠١٢٣٤٥٦٧٨٩"), "0123456789");
        assert_eq!(normalize_for_search("  a   b  "), "a b");
    }

    #[test]
    fn leading_zero_numbers_stay_text() {
        assert_eq!(classify_value(Some("0501234567")), ValueType::Text);
        assert_eq!(classify_value(Some("123")), ValueType::Integer);
        assert_eq!(classify_value(Some("12.5")), ValueType::Decimal);
        assert_eq!(classify_value(Some("true")), ValueType::Boolean);
        assert_eq!(classify_value(Some("2024-02-29")), ValueType::Date);
        assert_eq!(
            classify_value(Some("2024-02-29T10:00:00Z")),
            ValueType::DateTime
        );
        assert_eq!(classify_value(None), ValueType::Null);
        assert_eq!(classify_value(Some("   ")), ValueType::Null);
    }
}
