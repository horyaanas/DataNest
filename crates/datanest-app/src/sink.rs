use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ReadOutcome, RowSink};
use datanest_core::{DataNestError, Result};
use datanest_storage::{DatasetWriter, Storage};

pub struct FinishedDataset {
    pub dataset_id: String,
    pub name: String,
    pub records: i64,
    pub fields: i64,
}

/// Bridges streaming import readers to the SQLite dataset writer.
pub struct DatasetSink {
    storage: Storage,
    source_id: String,
    collection_name: String,
    writer: Option<DatasetWriter>,
    dataset_ordinal: i64,
    finished: Vec<FinishedDataset>,
    current_name: String,
    current_fields: usize,
    encoding: Option<String>,
    delimiter: Option<String>,
}

impl DatasetSink {
    pub fn new(storage: Storage, source_id: String, collection_name: String) -> Self {
        Self {
            storage,
            source_id,
            collection_name,
            writer: None,
            dataset_ordinal: 0,
            finished: Vec::new(),
            current_name: String::new(),
            current_fields: 0,
            encoding: None,
            delimiter: None,
        }
    }

    pub fn finished(&self) -> &[FinishedDataset] {
        &self.finished
    }

    pub fn encoding(&self) -> Option<&str> {
        self.encoding.as_deref()
    }

    pub fn delimiter(&self) -> Option<&str> {
        self.delimiter.as_deref()
    }
}

impl RowSink for DatasetSink {
    fn begin_dataset(&mut self, header: DatasetHeader) -> Result<()> {
        if self.writer.is_some() {
            return Err(DataNestError::Other(
                "previous dataset was not ended before beginning a new one".into(),
            ));
        }
        if self.encoding.is_none() {
            self.encoding = header.source_encoding.clone();
        }
        if self.delimiter.is_none() {
            self.delimiter = header.source_delimiter.clone();
        }
        let collection_id = datanest_storage::import_sink::ensure_collection(
            &self.storage,
            &self.source_id,
            &self.collection_name,
            header.kind,
            self.dataset_ordinal,
        )?;
        let meta = serde_json::json!({
            "encoding": header.source_encoding,
            "delimiter": header.source_delimiter,
            "hasHeader": header.has_header,
            "selector": header.selector,
        })
        .to_string();
        self.current_name = header.name.clone();
        self.current_fields = header.fields.len();
        let writer = DatasetWriter::create(
            &self.storage,
            &self.source_id,
            &collection_id,
            &header.name,
            header.kind,
            self.dataset_ordinal,
            &header.fields,
            header.selector.as_deref(),
            &meta,
        )?;
        self.dataset_ordinal += 1;
        self.writer = Some(writer);
        Ok(())
    }

    fn push_row(&mut self, row: Vec<Option<String>>) -> Result<()> {
        self.push_row_at(row, None)
    }

    fn push_row_at(&mut self, row: Vec<Option<String>>, source_index: Option<i64>) -> Result<()> {
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| DataNestError::Other("row pushed outside a dataset".into()))?;
        writer.push_row_with_source(&row, source_index)
    }

    fn end_dataset(&mut self) -> Result<ReadOutcome> {
        let writer = self
            .writer
            .take()
            .ok_or_else(|| DataNestError::Other("no active dataset to finish".into()))?;
        let name = self.current_name.clone();
        let fields = self.current_fields as i64;
        let (dataset_id, count) = writer.finish()?;
        self.finished.push(FinishedDataset {
            dataset_id,
            name,
            records: count,
            fields,
        });
        Ok(ReadOutcome {
            records: count,
            skipped: 0,
            warnings: vec![],
        })
    }
}
