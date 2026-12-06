use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use quick_xml::events::Event;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufReader, Read};
use std::path::Path;

pub struct XmlReader;

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

#[derive(Default)]
struct RecordCollector {
    node: String,
    depth: i64,        // current element depth
    record_depth: i64, // depth of the record element
    in_record: bool,
    /// stack of element paths inside the current record
    stack: Vec<String>,
    /// current record fields in encounter order: path -> Vec<text>
    current: Vec<(String, String)>,
    current_index: BTreeMap<String, usize>,
    records: Vec<BTreeMap<String, String>>,
    /// union field order
    field_order: Vec<String>,
    field_seen: std::collections::HashSet<String>,
}

impl RecordCollector {
    fn new(node: String) -> Self {
        Self {
            node,
            ..Default::default()
        }
    }

    fn start_record(&mut self) {
        self.in_record = true;
        self.record_depth = self.depth;
        self.current.clear();
        self.current_index.clear();
        self.stack.clear();
    }

    fn push_field(&mut self, path: String, value: String) {
        if let Some(&idx) = self.current_index.get(&path) {
            // Repeated element: join values.
            let existing = &mut self.current[idx].1;
            if !existing.is_empty() {
                existing.push_str(", ");
            }
            existing.push_str(&value);
        } else {
            let idx = self.current.len();
            self.current_index.insert(path.clone(), idx);
            self.current.push((path, value));
        }
        if self
            .field_seen
            .insert(self.current.last().unwrap().0.clone())
        {
            let p = self.current.last().unwrap().0.clone();
            self.field_order.push(p);
        }
    }

    fn finish_record(&mut self) {
        let mut map = BTreeMap::new();
        for (k, v) in &self.current {
            map.insert(k.clone(), v.clone());
        }
        self.records.push(map);
        self.current.clear();
        self.current_index.clear();
        self.in_record = false;
    }
}

fn collect(
    path: &Path,
    node: &str,
    limit_records: Option<usize>,
) -> Result<(Vec<String>, Vec<BTreeMap<String, String>>)> {
    let mut collector = RecordCollector::new(node.to_string());
    let file = std::fs::File::open(path)?;
    let mut xr = quick_xml::Reader::from_reader(BufReader::new(file));
    xr.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut pending_text = String::new();
    loop {
        match xr.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name(std::str::from_utf8(e.name().as_ref()).unwrap_or(""));
                collector.depth += 1;
                if !collector.in_record && name == collector.node {
                    collector.start_record();
                    // Record element attributes become fields too.
                    for attr in e.attributes().flatten() {
                        let aname =
                            local_name(std::str::from_utf8(attr.key.as_ref()).unwrap_or(""));
                        let aval = attr.unescape_value().unwrap_or_default().into_owned();
                        let _ = &mut pending_text;
                        collector.push_field(format!("@{aname}"), aval);
                    }
                    continue;
                }
                if collector.in_record {
                    // Flush text gathered for the parent leaf element.
                    if !pending_text.trim().is_empty() {
                        if let Some(last) = collector.stack.last() {
                            let p = last.clone();
                            collector.push_field(p, pending_text.trim().to_string());
                        }
                    }
                    pending_text.clear();
                    let parent = collector.stack.last().cloned();
                    let path = match parent {
                        Some(p) => format!("{p}.{name}"),
                        None => name.clone(),
                    };
                    collector.stack.push(path);
                    for attr in e.attributes().flatten() {
                        let aname =
                            local_name(std::str::from_utf8(attr.key.as_ref()).unwrap_or(""));
                        let aval = attr.unescape_value().unwrap_or_default().into_owned();
                        let apath = format!(
                            "{}@{aname}",
                            collector.stack.last().cloned().unwrap_or_default()
                        );
                        collector.push_field(apath, aval);
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local_name(std::str::from_utf8(e.name().as_ref()).unwrap_or(""));
                if collector.in_record {
                    let parent = collector.stack.last().cloned();
                    let path = match parent {
                        Some(p) => format!("{p}.{name}"),
                        None => name.clone(),
                    };
                    collector.push_field(path, String::new());
                } else if name == collector.node {
                    collector.depth += 1;
                    collector.start_record();
                    collector.finish_record();
                    collector.depth -= 1;
                }
            }
            Ok(Event::Text(e)) => {
                if collector.in_record {
                    pending_text.push_str(&e.unescape().unwrap_or_default().into_owned());
                }
            }
            Ok(Event::CData(e)) => {
                if collector.in_record {
                    pending_text.push_str(std::str::from_utf8(e.as_ref()).unwrap_or(""));
                }
            }
            Ok(Event::End(_)) => {
                if collector.in_record {
                    if !pending_text.trim().is_empty() {
                        // Text belongs to the innermost open element.
                        let target = collector
                            .stack
                            .last()
                            .cloned()
                            .unwrap_or_else(|| collector.node.clone());
                        collector.push_field(target, pending_text.trim().to_string());
                    }
                    pending_text.clear();
                    if collector.depth == collector.record_depth {
                        collector.finish_record();
                    } else if !collector.stack.is_empty() {
                        collector.stack.pop();
                    }
                }
                collector.depth -= 1;
                if let Some(limit) = limit_records {
                    if collector.records.len() >= limit {
                        break;
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(datanest_core::DataNestError::Parse {
                    path: path.to_string_lossy().to_string(),
                    message: e.to_string(),
                })
            }
            _ => {}
        }
        buf.clear();
    }
    Ok((collector.field_order, collector.records))
}

fn count_elements(path: &Path) -> Result<HashMap<String, u64>> {
    let file = std::fs::File::open(path)?;
    let mut xr = quick_xml::Reader::from_reader(BufReader::new(file));
    let mut counts: HashMap<String, u64> = HashMap::new();
    let mut buf = Vec::new();
    loop {
        match xr.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let name = local_name(std::str::from_utf8(e.name().as_ref()).unwrap_or(""));
                *counts.entry(name).or_insert(0) += 1;
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(datanest_core::DataNestError::Parse {
                    path: path.to_string_lossy().to_string(),
                    message: e.to_string(),
                })
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(counts)
}

fn best_node(path: &Path) -> Result<Option<String>> {
    let counts = count_elements(path)?;
    // Prefer repeated leaf-group elements with the largest count,
    // excluding a root that wraps everything exactly once.
    let mut sorted: Vec<(String, u64)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(sorted.into_iter().find(|(_, c)| *c > 1).map(|(n, _)| n))
}

impl XmlReader {
    fn chosen_node(
        path: &Path,
        options: &ImportOptions,
        item: Option<&ImportItem>,
    ) -> Result<String> {
        if let Some(n) = item
            .and_then(|i| i.selector.clone())
            .filter(|s| !s.is_empty())
        {
            return Ok(local_name(&n));
        }
        if let Some(n) = options.xml_record_node.clone().filter(|s| !s.is_empty()) {
            return Ok(local_name(&n));
        }
        best_node(path)?.ok_or_else(|| {
            datanest_core::DataNestError::InvalidInput(
                "could not determine the repeated record element; choose one explicitly".into(),
            )
        })
    }
}

impl ImportReader for XmlReader {
    fn format(&self) -> DataFormat {
        DataFormat::Xml
    }

    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, DataFormat::Xml);
        a.encoding = Some("utf-8".into());
        let counts = count_elements(path)?;
        let mut candidates: Vec<(String, u64)> = counts.into_iter().collect();
        candidates.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
        a.xml_record_nodes = candidates
            .iter()
            .filter(|(_, c)| *c > 1)
            .map(|(n, _)| n.clone())
            .collect();
        if a.xml_record_nodes.is_empty() {
            a.can_import = false;
            a.error = Some("no repeated record element found".into());
            return Ok(a);
        }
        let node = options
            .xml_record_node
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| a.xml_record_nodes[0].clone());
        let (fields, records) = collect(path, &local_name(&node), Some(5))?;
        a.total_rows = candidates
            .iter()
            .find(|(n, _)| *n == local_name(&node))
            .map(|(_, c)| *c)
            .unwrap_or(records.len() as u64);
        a.total_columns = fields.len() as u64;
        a.sample_rows = records
            .iter()
            .map(|r| {
                fields
                    .iter()
                    .map(|f| r.get(f).cloned().unwrap_or_default())
                    .collect()
            })
            .collect();
        a.sheets = vec![SheetAnalysis {
            name: node.clone(),
            selector: node,
            rows: a.total_rows,
            columns: a.total_columns,
            has_headers: false,
            sample_rows: a.sample_rows.clone(),
        }];
        a.can_import = true;
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let node = Self::chosen_node(path, options, Some(item))?;
        let (fields, records) = collect(path, &node, None)?;
        let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); fields.len()];
        for r in records.iter().take(200) {
            for (i, f) in fields.iter().enumerate() {
                sampled[i].push(r.get(f).cloned().filter(|v| !v.is_empty()));
            }
        }
        let headers = make_field_headers(&fields, &sampled, options.type_detection);
        sink.begin_dataset(DatasetHeader {
            name: node.clone(),
            kind: DatasetKind::Records,
            selector: Some(node),
            fields: headers,
            source_encoding: Some("utf-8".into()),
            source_delimiter: None,
            has_header: false,
        })?;
        let mut count = 0i64;
        for (i, r) in records.iter().enumerate() {
            let row: Vec<Option<String>> = fields
                .iter()
                .map(|f| r.get(f).cloned().filter(|v| !v.trim().is_empty()))
                .collect();
            sink.push_row_at(row, Some(i as i64))?;
            count += 1;
        }
        let mut outcome = sink.end_dataset()?;
        outcome.records = count;
        Ok(outcome)
    }
}

// Keep `Read` import used by BufReader plumbing on some configurations.
#[allow(dead_code)]
fn _unused(_: &dyn Read) {}
