//! Global search across every imported dataset.
//!
//! `FullText` uses SQLite FTS5 (unicode61). `Exact`, `Partial` and `Fuzzy`
//! run over the normalised value column. Original values are never modified;
//! normalisation only affects matching.

use crate::{DbResultExt, Storage};
use datanest_core::model::*;
use datanest_core::text::{normalize_for_search, normalize_query};
use datanest_core::Result;
use std::collections::BTreeMap;
use std::time::Instant;

struct ParsedQuery {
    terms: Vec<String>,
    or_mode: bool,
}

fn parse_query(query: &str) -> ParsedQuery {
    let mut terms = Vec::new();
    let mut or_mode = false;
    let mut buf = String::new();
    let mut chars = query.chars().peekable();
    let mut in_quote = false;
    while let Some(c) = chars.next() {
        if c == '"' {
            in_quote = !in_quote;
            continue;
        }
        if c.is_whitespace() && !in_quote {
            if !buf.is_empty() {
                push_term(&mut buf, &mut terms, &mut or_mode);
            }
            continue;
        }
        buf.push(c);
    }
    if !buf.is_empty() {
        push_term(&mut buf, &mut terms, &mut or_mode);
    }
    ParsedQuery { terms, or_mode }
}

fn push_term(buf: &mut String, terms: &mut Vec<String>, or_mode: &mut bool) {
    let t = buf.trim().to_string();
    buf.clear();
    if t.is_empty() {
        return;
    }
    if t.eq_ignore_ascii_case("or") {
        *or_mode = true;
        return;
    }
    if t.eq_ignore_ascii_case("and") {
        return;
    }
    terms.push(t);
}

fn norm_text(text: &str, arabic: bool) -> String {
    if arabic {
        normalize_for_search(text)
    } else {
        text.trim().to_lowercase()
    }
}

impl Storage {
    pub fn search(&self, query: &str, options: &SearchOptions) -> Result<SearchPage> {
        let started = Instant::now();
        let q = query.trim();
        let limit = if options.limit <= 0 {
            50
        } else {
            options.limit.clamp(1, 500)
        };
        let offset = options.offset.max(0);
        if q.is_empty() {
            return Ok(SearchPage {
                hits: vec![],
                total: 0,
                took_ms: started.elapsed().as_millis() as u64,
                query: q.to_string(),
                mode: options.mode,
            });
        }
        let parsed = parse_query(q);
        if parsed.terms.is_empty() {
            return Ok(SearchPage {
                hits: vec![],
                total: 0,
                took_ms: started.elapsed().as_millis() as u64,
                query: q.to_string(),
                mode: options.mode,
            });
        }

        let (ordered_ids, snippets, scores): (
            Vec<String>,
            BTreeMap<String, String>,
            BTreeMap<String, f64>,
        ) = match options.mode {
            MatchMode::FullText => self.search_fts(q, &parsed, options, limit, offset)?,
            MatchMode::Exact => self.search_value_mode(&parsed, options, ValueMode::Exact)?,
            MatchMode::Partial => self.search_value_mode(&parsed, options, ValueMode::Partial)?,
            MatchMode::Fuzzy => self.search_value_mode(&parsed, options, ValueMode::Fuzzy)?,
        };

        let total = scores.len() as i64;
        let mut hits = Vec::new();
        for record_id in ordered_ids
            .iter()
            .skip(offset as usize)
            .take(limit as usize)
        {
            let Some(detail) = self.record(record_id)? else {
                continue;
            };
            let matched = matched_fields(&detail, &parsed, options);
            if !options.fields.is_empty() && matched.is_empty() {
                continue;
            }
            let snippet = snippets
                .get(record_id)
                .cloned()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| build_snippet(&detail, &matched));
            let values: BTreeMap<String, Option<String>> = detail
                .values
                .iter()
                .map(|v| (v.key.clone(), v.text.clone()))
                .collect();
            hits.push(SearchHit {
                record_id: detail.id.clone(),
                dataset_id: detail.dataset_id.clone(),
                dataset_name: detail.dataset_name.clone(),
                collection_name: detail.collection_name.clone(),
                source_id: detail.source_id.clone(),
                source_name: detail.source_name.clone(),
                source_path: detail.source_path.clone(),
                format: detail.format,
                title: detail.title.clone(),
                snippet,
                matched_fields: matched,
                score: scores.get(record_id).copied().unwrap_or(0.0),
                ordinal: detail.ordinal,
                source_row: detail.source_row,
                values,
                can_write: detail.can_write,
            });
        }

        // `total` counts verified matches (value modes) or the FTS page size
        // window (FTS) — both are computed before slicing above.
        let total = if options.mode == MatchMode::FullText {
            total
        } else {
            total
        };

        if options.sort == SearchSort::Dataset {
            hits.sort_by(|a, b| {
                a.dataset_name
                    .cmp(&b.dataset_name)
                    .then(a.ordinal.cmp(&b.ordinal))
            });
        } else if options.sort == SearchSort::Newest {
            hits.sort_by(|a, b| b.record_id.cmp(&a.record_id));
        }

        Ok(SearchPage {
            hits,
            total,
            took_ms: started.elapsed().as_millis() as u64,
            query: q.to_string(),
            mode: options.mode,
        })
    }

    fn search_fts(
        &self,
        query: &str,
        parsed: &ParsedQuery,
        options: &SearchOptions,
        _limit: i64,
        _offset: i64,
    ) -> Result<(Vec<String>, BTreeMap<String, String>, BTreeMap<String, f64>)> {
        let fts_query = build_fts_query(query, parsed, options.arabic_normalize);
        let conn = self.conn()?;
        // FTS5 auxiliary functions (snippet/bm25) require the real table
        // name, not an alias, so record_search is referenced unaliased.
        let mut sql = String::from(
            "SELECT record_search.record_id, snippet(record_search, 4, '<mark>', '</mark>', '…', 14), bm25(record_search)
             FROM record_search
             JOIN records r ON r.id = record_search.record_id
             JOIN datasets d ON d.id = r.dataset_id
             WHERE record_search MATCH ?",
        );
        let mut vals: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(fts_query.clone())];
        if !options.dataset_ids.is_empty() {
            let ph = std::iter::repeat("?")
                .take(options.dataset_ids.len())
                .collect::<Vec<_>>()
                .join(",");
            sql.push_str(&format!(" AND r.dataset_id IN ({ph})"));
            for id in &options.dataset_ids {
                vals.push(rusqlite::types::Value::Text(id.clone()));
            }
        }
        if !options.source_ids.is_empty() {
            let ph = std::iter::repeat("?")
                .take(options.source_ids.len())
                .collect::<Vec<_>>()
                .join(",");
            sql.push_str(&format!(" AND d.source_id IN ({ph})"));
            for id in &options.source_ids {
                vals.push(rusqlite::types::Value::Text(id.clone()));
            }
        }
        sql.push_str(" ORDER BY bm25(record_search) ASC LIMIT 5000");
        let mut stmt = conn.prepare(&sql).db()?;
        let rows = stmt.query_map(rusqlite::params_from_iter(vals.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, f64>(2)?,
            ))
        });
        let mut ids = Vec::new();
        let mut snippets = BTreeMap::new();
        let mut scores = BTreeMap::new();
        if let Ok(rows) = rows {
            for row in rows {
                if let Ok((id, snippet, rank)) = row {
                    if let Some(s) = snippet {
                        snippets.insert(id.clone(), s.replace('\n', " "));
                    }
                    scores.insert(id.clone(), -rank);
                    ids.push(id);
                }
            }
        }
        Ok((ids, snippets, scores))
    }

    fn search_value_mode(
        &self,
        parsed: &ParsedQuery,
        options: &SearchOptions,
        mode: ValueMode,
    ) -> Result<(Vec<String>, BTreeMap<String, String>, BTreeMap<String, f64>)> {
        let arabic = options.arabic_normalize;
        let conn = self.conn()?;
        // Candidate records: those containing at least one term (partially).
        let mut candidate_sql = String::from(
            "SELECT DISTINCT rv.record_id FROM record_values rv
             JOIN records r ON r.id = rv.record_id
             JOIN datasets d ON d.id = r.dataset_id WHERE (",
        );
        let mut vals: Vec<rusqlite::types::Value> = Vec::new();
        let use_norm = arabic;
        let column = if use_norm {
            "rv.norm_value"
        } else {
            "LOWER(rv.text_value)"
        };
        let mut clauses = Vec::new();
        for term in &parsed.terms {
            let needle = norm_text(term, arabic);
            if needle.is_empty() {
                continue;
            }
            match mode {
                ValueMode::Exact => {
                    clauses.push(format!("{column} = ?"));
                    vals.push(rusqlite::types::Value::Text(if arabic {
                        needle.clone()
                    } else {
                        term.trim().to_lowercase()
                    }));
                }
                ValueMode::Partial | ValueMode::Fuzzy => {
                    let pat = if mode == ValueMode::Fuzzy && needle.chars().count() >= 3 {
                        // Narrow candidates for fuzzy by a short leading
                        // fragment (deletion typos like "ahmd" still share
                        // the "ah" prefix with "ahmed"); edit-distance
                        // verification happens in Rust over full records.
                        let frag: String = needle.chars().take(2).collect();
                        format!(
                            "%{}%",
                            frag.replace('\\', "\\\\")
                                .replace('%', "\\%")
                                .replace('_', "\\_")
                        )
                    } else {
                        format!(
                            "%{}%",
                            needle
                                .replace('\\', "\\\\")
                                .replace('%', "\\%")
                                .replace('_', "\\_")
                        )
                    };
                    clauses.push(format!("{column} LIKE ? ESCAPE '\\'"));
                    vals.push(rusqlite::types::Value::Text(pat));
                }
            }
        }
        if clauses.is_empty() {
            return Ok((vec![], BTreeMap::new(), BTreeMap::new()));
        }
        candidate_sql.push_str(&clauses.join(" OR "));
        candidate_sql.push(')');
        if !options.dataset_ids.is_empty() {
            let ph = std::iter::repeat("?")
                .take(options.dataset_ids.len())
                .collect::<Vec<_>>()
                .join(",");
            candidate_sql.push_str(&format!(" AND r.dataset_id IN ({ph})"));
            for id in &options.dataset_ids {
                vals.push(rusqlite::types::Value::Text(id.clone()));
            }
        }
        if !options.source_ids.is_empty() {
            let ph = std::iter::repeat("?")
                .take(options.source_ids.len())
                .collect::<Vec<_>>()
                .join(",");
            candidate_sql.push_str(&format!(" AND d.source_id IN ({ph})"));
            for id in &options.source_ids {
                vals.push(rusqlite::types::Value::Text(id.clone()));
            }
        }
        candidate_sql.push_str(" ORDER BY r.dataset_id, r.ordinal LIMIT 20000");

        let mut stmt = conn.prepare(&candidate_sql).db()?;
        let rows = stmt.query_map(rusqlite::params_from_iter(vals.iter()), |r| {
            r.get::<_, String>(0)
        });
        let mut candidates: Vec<String> = Vec::new();
        if let Ok(rows) = rows {
            for row in rows {
                if let Ok(id) = row {
                    candidates.push(id);
                }
            }
        }

        // Verify in Rust against full record details.
        let mut ids = Vec::new();
        let mut scores = BTreeMap::new();
        for record_id in candidates {
            let Some(detail) = self.record(&record_id)? else {
                continue;
            };
            if !options.fields.is_empty()
                && detail
                    .values
                    .iter()
                    .all(|v| !options.fields.contains(&v.key) && !options.fields.contains(&v.label))
            {
                continue;
            }
            if record_matches(&detail, parsed, options, mode) {
                let matched_count = matched_fields(&detail, parsed, options).len() as f64;
                scores.insert(record_id.clone(), matched_count);
                ids.push(record_id);
            }
        }
        Ok((ids, BTreeMap::new(), scores))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueMode {
    Exact,
    Partial,
    Fuzzy,
}

fn build_fts_query(query: &str, parsed: &ParsedQuery, arabic: bool) -> String {
    let source = if arabic {
        normalize_query(query)
    } else {
        query.to_string()
    };
    let reparsed = parse_query(&source);
    let terms = if reparsed.terms.is_empty() {
        &parsed.terms
    } else {
        &reparsed.terms
    };
    let joiner = if parsed.or_mode { " OR " } else { " AND " };
    let mut parts: Vec<String> = Vec::new();
    for term in terms {
        let escaped = term.replace('"', "\"\"").trim().to_string();
        if escaped.is_empty() {
            continue;
        }
        if escaped.contains(' ') {
            parts.push(format!("\"{escaped}\""));
        } else {
            parts.push(format!("\"{escaped}\"*"));
        }
    }
    if parts.is_empty() {
        format!("\"{}\"*", source.replace('"', "\"\""))
    } else {
        parts.join(joiner)
    }
}

fn term_matches_value(value: &str, term: &str, options: &SearchOptions, mode: ValueMode) -> bool {
    let hay = norm_text(value, options.arabic_normalize);
    let needle = norm_text(term, options.arabic_normalize);
    if needle.is_empty() || hay.is_empty() {
        return false;
    }
    match mode {
        ValueMode::Exact => {
            if options.case_sensitive && !options.arabic_normalize {
                value.trim() == term.trim()
            } else {
                hay == needle
            }
        }
        ValueMode::Partial => hay.contains(&needle),
        ValueMode::Fuzzy => {
            let max_dist = options.fuzzy_distance.unwrap_or(2) as usize;
            if hay.contains(&needle) {
                return true;
            }
            if levenshtein(&hay, &needle) <= max_dist {
                return true;
            }
            hay.split(|c: char| !c.is_alphanumeric())
                .filter(|t| !t.is_empty())
                .any(|token| levenshtein(token, &needle) <= max_dist)
        }
    }
}

fn record_matches(
    detail: &RecordDetail,
    parsed: &ParsedQuery,
    options: &SearchOptions,
    mode: ValueMode,
) -> bool {
    let values: Vec<&RecordValueView> = detail
        .values
        .iter()
        .filter(|v| {
            options.fields.is_empty()
                || options.fields.contains(&v.key)
                || options.fields.contains(&v.label)
        })
        .collect();
    let term_hit = |term: &str| {
        values.iter().any(|v| {
            v.text
                .as_ref()
                .map(|t| term_matches_value(t, term, options, mode))
                .unwrap_or(false)
        })
    };
    if parsed.or_mode {
        parsed.terms.iter().any(|t| term_hit(t))
    } else {
        parsed.terms.iter().all(|t| term_hit(t))
    }
}

fn matched_fields(
    detail: &RecordDetail,
    parsed: &ParsedQuery,
    options: &SearchOptions,
) -> Vec<String> {
    let mode = options.mode;
    let mut out = Vec::new();
    for v in &detail.values {
        if !options.fields.is_empty()
            && !options.fields.contains(&v.key)
            && !options.fields.contains(&v.label)
        {
            continue;
        }
        let Some(text) = v.text.as_ref() else {
            continue;
        };
        let hit = match mode {
            MatchMode::FullText => {
                let hay = norm_text(text, options.arabic_normalize);
                let label = norm_text(&v.label, options.arabic_normalize);
                parsed.terms.iter().any(|t| {
                    let n = norm_text(t, options.arabic_normalize);
                    hay.contains(&n) || label.contains(&n)
                })
            }
            MatchMode::Exact => parsed
                .terms
                .iter()
                .any(|t| term_matches_value(text, t, options, ValueMode::Exact)),
            MatchMode::Partial => parsed
                .terms
                .iter()
                .any(|t| term_matches_value(text, t, options, ValueMode::Partial)),
            MatchMode::Fuzzy => parsed
                .terms
                .iter()
                .any(|t| term_matches_value(text, t, options, ValueMode::Fuzzy)),
        };
        if hit {
            out.push(v.key.clone());
        }
    }
    out
}

fn build_snippet(detail: &RecordDetail, matched: &[String]) -> String {
    let mut parts = Vec::new();
    for v in &detail.values {
        if !matched.contains(&v.key) {
            continue;
        }
        if let Some(text) = v.text.as_ref().filter(|t| !t.trim().is_empty()) {
            let mut truncated: String = text.trim().chars().take(90).collect();
            if text.trim().chars().count() > 90 {
                truncated.push('…');
            }
            parts.push(format!("{}: {}", v.label, truncated));
        }
        if parts.len() >= 4 {
            break;
        }
    }
    parts.join(" • ")
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = std::cmp::min(
                std::cmp::min(prev[j] + 1, cur[j - 1] + 1),
                prev[j - 1] + cost,
            );
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levenshtein_basics() {
        assert_eq!(levenshtein("ahmed", "ahmed"), 0);
        assert_eq!(levenshtein("ahmed", "ahmd"), 1);
        assert_eq!(levenshtein("kitten", "sitting"), 3);
    }

    #[test]
    fn fts_query_prefixes_terms() {
        let p = parse_query("ahmed mohamed");
        let q = build_fts_query("ahmed mohamed", &p, false);
        assert!(q.contains("\"ahmed\"*"), "{q}");
        assert!(q.contains(" AND "), "{q}");
    }
}
