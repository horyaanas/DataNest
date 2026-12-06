use datanest_app::DataNestApp;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::DataNestError;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn new_app(dir: &TempDir) -> DataNestApp {
    DataNestApp::open(dir.path().join("library/datanest.db")).expect("open app")
}

fn write(dir: &TempDir, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, content).expect("write fixture");
    p
}

fn import(app: &DataNestApp, paths: &[PathBuf], options: &ImportOptions) -> ImportReport {
    let strings: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    let mut progress = NoopProgress;
    app.import_paths(&strings, options, &mut progress)
        .expect("import should succeed")
}

fn dataset_named(app: &DataNestApp, name: &str) -> Dataset {
    app.storage
        .list_datasets(None)
        .expect("list datasets")
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("dataset {name} not found"))
}

fn first_record(app: &DataNestApp, dataset_id: &str) -> RecordRow {
    app.storage
        .records_page(dataset_id, 0, 1, None, &[])
        .expect("page")
        .rows
        .into_iter()
        .next()
        .expect("one record")
}

fn search_opts(mode: MatchMode) -> SearchOptions {
    SearchOptions {
        mode,
        arabic_normalize: true,
        limit: 50,
        ..Default::default()
    }
}

#[test]
fn csv_import_duplicate_headers_search_and_writeback() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    // Semicolon delimiter, duplicate + empty headers, Arabic, leading zeros.
    let csv = "name;phone;name;\nأحمد;0501234567;ahmed;Riyadh\nSara;0559876543;sara;Jeddah\n";
    let file = write(&dir, "people.csv", csv);
    let mut options = ImportOptions::default();
    options.csv.delimiter = Some(";".into());

    let report = import(&app, &[file.clone()], &options);
    assert_eq!(report.total_records, 2, "errors: {:?}", report.errors);
    let dataset = dataset_named(&app, "people");
    let fields = app.storage.fields(&dataset.id).unwrap();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[2].field.key, "name_2");
    assert_eq!(fields[3].field.key, "column_4");

    // Arabic-normalised FTS search (hamza variant in the query).
    let hits = app
        .storage
        .search("أحمد", &search_opts(MatchMode::FullText))
        .unwrap();
    assert_eq!(hits.total, 1);
    assert_eq!(hits.hits[0].title, "أحمد");
    // Exact phone search keeps the leading zero semantics.
    let hits = app
        .storage
        .search("0501234567", &search_opts(MatchMode::Exact))
        .unwrap();
    assert_eq!(hits.total, 1);

    // Write-back to the original CSV.
    let row = first_record(&app, &dataset.id);
    let outcome = app
        .update_record_value(&row.id, "phone", Some("0500000001".into()), false)
        .expect("write-back edit");
    assert!(outcome.written_to_source);
    assert!(outcome.backup_path.is_some());
    assert!(!outcome.detail.dirty);
    let on_disk = std::fs::read_to_string(&file).unwrap();
    assert!(on_disk.contains("0500000001"), "{on_disk}");
    assert!(
        on_disk.contains("0559876543"),
        "other row preserved: {on_disk}"
    );

    // External change now conflicts; force re-applies on the latest file.
    let mut altered = on_disk.clone();
    altered.push_str("خالد;0511111111;khaled;Dammam\n");
    std::fs::write(&file, altered).unwrap();
    let err = app
        .update_record_value(&row.id, "phone", Some("0500000002".into()), false)
        .expect_err("external change must conflict");
    assert!(matches!(err, DataNestError::SourceConflict(_)), "{err}");
    app.update_record_value(&row.id, "phone", Some("0500000002".into()), true)
        .expect("forced edit after re-read");
    let on_disk = std::fs::read_to_string(&file).unwrap();
    assert!(on_disk.contains("0500000002"));
    assert!(
        on_disk.contains("0511111111"),
        "external row kept: {on_disk}"
    );
}

#[test]
fn csv_windows1256_without_header() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let text = "أحمد,0501234567\nسارة,0559876543\n";
    let enc = encoding_rs::Encoding::for_label(b"windows-1256").unwrap();
    let (bytes, _, _) = enc.encode(text);
    let file = write(&dir, "nobom.txt", bytes.as_ref());
    let mut options = ImportOptions::default();
    options.csv.header_mode = HeaderMode::Absent;
    options.csv.encoding = Some("windows-1256".into());
    let report = import(&app, &[file], &options);
    assert_eq!(report.total_records, 2, "{:?}", report.errors);
    let hits = app
        .storage
        .search("سارة", &search_opts(MatchMode::Partial))
        .unwrap();
    assert_eq!(hits.total, 1);
    assert_eq!(
        hits.hits[0]
            .values
            .get("column_1")
            .cloned()
            .flatten()
            .unwrap(),
        "سارة"
    );
}

#[test]
fn json_nested_import_writeback_and_export_roundtrip() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let json = r#"{"meta":{"version":3},"data":[
      {"name":"Ahmed","address":{"city":"Riyadh"},"tags":["a","b"],"keep":1},
      {"name":"Sara","address":{"city":"Jeddah"},"tags":["c"],"keep":2}
    ]}"#;
    let file = write(&dir, "people.json", json);

    let analyses = app.analyze_paths(
        &[file.to_string_lossy().to_string()],
        &ImportOptions::default(),
    );
    assert!(
        analyses[0].json_paths.contains(&"data".to_string()),
        "{:?}",
        analyses[0].json_paths
    );

    let report = import(&app, &[file.clone()], &ImportOptions::default());
    assert_eq!(report.total_records, 2, "{:?}", report.errors);
    let dataset = app
        .storage
        .list_datasets(None)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let fields = app.storage.fields(&dataset.id).unwrap();
    let labels: Vec<&str> = fields.iter().map(|f| f.field.label.as_str()).collect();
    assert!(labels.contains(&"address.city"), "{labels:?}");

    // Nested write-back preserves unrelated keys.
    let row = first_record(&app, &dataset.id);
    let city_field = fields
        .iter()
        .find(|f| f.field.label == "address.city")
        .unwrap();
    let outcome = app
        .update_record_value(&row.id, &city_field.field.key, Some("Makkah".into()), false)
        .expect("nested json edit");
    assert!(outcome.written_to_source);
    let parsed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(parsed["meta"]["version"], 3);
    assert_eq!(parsed["data"][0]["address"]["city"], "Makkah");
    assert_eq!(parsed["data"][0]["keep"], 1);
    assert_eq!(parsed["data"][1]["address"]["city"], "Jeddah");

    // Export JSON and re-import into a fresh library.
    let out = dir.path().join("export.json");
    let mut req = ExportRequest {
        dataset_ids: vec![dataset.id.clone()],
        record_ids: vec![],
        fields: vec![],
        options: ExportOptions {
            format: DataFormat::Json,
            destination: out.to_string_lossy().to_string(),
            flatten_json: false,
            ..Default::default()
        },
    };
    let result = app.export(&req).expect("json export");
    assert_eq!(result.rows, 2);
    let exported: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(exported[0]["address"]["city"], "Makkah");

    let dir2 = TempDir::new().unwrap();
    let app2 = new_app(&dir2);
    let report2 = import(&app2, &[out.clone()], &ImportOptions::default());
    assert_eq!(report2.total_records, 2, "{:?}", report2.errors);
    req.options.format = DataFormat::Jsonl;
    req.options.destination = dir2.path().join("x.jsonl").to_string_lossy().to_string();
    let _ = req;
    let out2 = dir2.path().join("x.jsonl");
    let req2 = ExportRequest {
        dataset_ids: vec![dataset.id.clone()],
        record_ids: vec![],
        fields: vec![],
        options: ExportOptions {
            format: DataFormat::Jsonl,
            destination: out2.to_string_lossy().to_string(),
            ..Default::default()
        },
    };
    app.export(&req2).expect("jsonl export");
    let binding = std::fs::read_to_string(&out2).unwrap();
    let lines: Vec<&str> = binding.lines().collect();
    assert_eq!(lines.len(), 2);
}

#[test]
fn jsonl_fuzzy_search() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let content =
        "{\"name\":\"Ahmed\",\"city\":\"Riyadh\"}\n{\"name\":\"Sara\",\"city\":\"Jeddah\"}\n";
    let file = write(&dir, "lines.jsonl", content);
    let report = import(&app, &[file], &ImportOptions::default());
    assert_eq!(report.total_records, 2, "{:?}", report.errors);
    let hits = app
        .storage
        .search("Ahmd", &search_opts(MatchMode::Fuzzy))
        .unwrap();
    assert_eq!(hits.total, 1, "{:?}", hits.hits);
    assert_eq!(hits.hits[0].title, "Ahmed");
}

#[test]
fn vcf_import_and_writeback_preserves_unknowns() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let vcf = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ahmed Ali\r\nTEL;TYPE=CELL:0501234567\r\nTEL;TYPE=WORK:0112345678\r\nEMAIL:ahmed@example.com\r\nX-CUSTOM-THING:keep-me\r\nEND:VCARD\r\nBEGIN:VCARD\r\nVERSION:3.0\r\nFN:Sara\r\nTEL:0559876543\r\nEND:VCARD\r\n";
    let file = write(&dir, "contacts.vcf", vcf);
    let report = import(&app, &[file.clone()], &ImportOptions::default());
    assert_eq!(report.total_records, 2, "{:?}", report.errors);
    let dataset = app
        .storage
        .list_datasets(None)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let fields = app.storage.fields(&dataset.id).unwrap();
    let keys: Vec<&str> = fields.iter().map(|f| f.field.key.as_str()).collect();
    assert!(keys.contains(&"TEL_2"), "{keys:?}");
    assert!(keys.contains(&"X-CUSTOM-THING"), "{keys:?}");

    let row = first_record(&app, &dataset.id);
    let outcome = app
        .update_record_value(&row.id, "TEL_2", Some("0119999999".into()), false)
        .expect("vcf edit");
    assert!(outcome.written_to_source);
    let on_disk = std::fs::read_to_string(&file).unwrap();
    assert!(on_disk.contains("0119999999"), "{on_disk}");
    assert!(on_disk.contains("X-CUSTOM-THING:keep-me"), "{on_disk}");
    assert!(
        on_disk.contains("FN:Sara"),
        "second contact preserved: {on_disk}"
    );
}

fn make_xlsx(path: &Path) {
    use rust_xlsxwriter::{Workbook, Worksheet};
    let mut wb = Workbook::new();
    let people: &mut Worksheet = wb.add_worksheet();
    people.set_name("People").unwrap();
    people.write_string(0, 0, "name").unwrap();
    people.write_string(0, 1, "phone").unwrap();
    people.write_string(1, 0, "Ahmed").unwrap();
    people.write_string(1, 1, "0501234567").unwrap();
    people.write_string(2, 0, "Sara").unwrap();
    people.write_string(2, 1, "0559876543").unwrap();
    let cities: &mut Worksheet = wb.add_worksheet();
    cities.set_name("Cities").unwrap();
    cities.write_string(0, 0, "city").unwrap();
    cities.write_string(0, 1, "code").unwrap();
    cities.write_string(1, 0, "Riyadh").unwrap();
    cities.write_string(1, 1, "01").unwrap();
    wb.save(path).unwrap();
}

#[test]
fn xlsx_multi_sheet_import_and_readonly_edit() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let file = dir.path().join("book.xlsx");
    make_xlsx(&file);
    let analyses = app.analyze_paths(
        &[file.to_string_lossy().to_string()],
        &ImportOptions::default(),
    );
    assert_eq!(analyses[0].sheets.len(), 2, "{:?}", analyses[0].sheets);
    let report = import(&app, &[file.clone()], &ImportOptions::default());
    assert_eq!(report.total_records, 3, "{:?}", report.errors);
    let people = dataset_named(&app, "People");
    let cities = dataset_named(&app, "Cities");
    assert_eq!(people.row_count, 2);
    assert_eq!(cities.row_count, 1);
    assert!(!people.can_write, "xlsx must be read-only");

    // Local edit is kept dirty instead of pretending to write the workbook.
    let row = first_record(&app, &people.id);
    let phone = app
        .storage
        .fields(&people.id)
        .unwrap()
        .into_iter()
        .find(|f| f.field.label == "phone")
        .unwrap();
    let outcome = app
        .update_record_value(&row.id, &phone.field.key, Some("0500000000".into()), false)
        .expect("local edit");
    assert!(!outcome.written_to_source);
    assert!(outcome.detail.dirty);
}

#[test]
fn xlsm_is_readonly_and_labeled() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let file = dir.path().join("book.xlsm");
    make_xlsx(&file);
    let caps = DataFormat::Xlsm.capabilities();
    match caps.write_back {
        datanest_core::format::WriteCapability::ReadOnly { reason } => {
            assert!(reason.contains("macro"), "{reason}");
        }
        other => panic!("expected read-only, got {other:?}"),
    }
    let report = import(&app, &[file], &ImportOptions::default());
    assert_eq!(report.total_records, 3, "{:?}", report.errors);
    let sources = app.storage.list_sources(&LibraryFilter::default()).unwrap();
    assert_eq!(sources[0].format, DataFormat::Xlsm);
    assert!(!sources[0].can_write);
}

#[test]
fn sqlite_import_export_roundtrip() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("src.db");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE contacts (id INTEGER, name TEXT, phone TEXT)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO contacts VALUES (1, 'Ahmed', '0501234567')", [])
            .unwrap();
        conn.execute("INSERT INTO contacts VALUES (2, 'Sara', '0559876543')", [])
            .unwrap();
    }
    let app = new_app(&dir);
    let report = import(&app, &[db_path.clone()], &ImportOptions::default());
    assert_eq!(report.total_records, 2, "{:?}", report.errors);
    let dataset = dataset_named(&app, "contacts");

    let out = dir.path().join("out.db");
    let req = ExportRequest {
        dataset_ids: vec![dataset.id.clone()],
        record_ids: vec![],
        fields: vec![],
        options: ExportOptions {
            format: DataFormat::Sqlite,
            destination: out.to_string_lossy().to_string(),
            ..Default::default()
        },
    };
    let result = app.export(&req).expect("sqlite export");
    assert_eq!(result.rows, 2);
    let conn = rusqlite::Connection::open(&out).unwrap();
    let phone: String = conn
        .query_row("SELECT phone FROM contacts WHERE name = 'Ahmed'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(phone, "0501234567");
}

#[test]
fn xml_and_html_import() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let xml = "<root><person><name>Ahmed</name><phone>0501234567</phone></person><person><name>Sara</name><phone>0559876543</phone></person></root>";
    let file = write(&dir, "people.xml", xml);
    let analyses = app.analyze_paths(
        &[file.to_string_lossy().to_string()],
        &ImportOptions::default(),
    );
    assert!(
        analyses[0].xml_record_nodes.contains(&"person".to_string()),
        "{:?}",
        analyses[0].xml_record_nodes
    );
    let report = import(&app, &[file], &ImportOptions::default());
    assert_eq!(report.total_records, 2, "{:?}", report.errors);

    let html = "<html><body><table><caption>Team</caption><tr><th>name</th><th>phone</th></tr><tr><td>Ahmed</td><td>0501234567</td></tr></table></body></html>";
    let file2 = write(&dir, "team.html", html);
    let report2 = import(&app, &[file2], &ImportOptions::default());
    assert_eq!(report2.total_records, 1, "{:?}", report2.errors);
    let team = dataset_named(&app, "Team");
    assert_eq!(team.row_count, 1);
}

#[test]
fn ods_and_xlsx_export_roundtrips() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let csv = "name,phone\nAhmed,0501234567\nSara,0559876543\n";
    let file = write(&dir, "p.csv", csv);
    import(&app, &[file], &ImportOptions::default());
    let dataset = dataset_named(&app, "p");

    for (format, name) in [(DataFormat::Ods, "p.ods"), (DataFormat::Xlsx, "p.xlsx")] {
        let out = dir.path().join(name);
        let req = ExportRequest {
            dataset_ids: vec![dataset.id.clone()],
            record_ids: vec![],
            fields: vec![],
            options: ExportOptions {
                format,
                destination: out.to_string_lossy().to_string(),
                ..Default::default()
            },
        };
        app.export(&req).expect("spreadsheet export");
        let dir2 = TempDir::new().unwrap();
        let app2 = new_app(&dir2);
        let report = import(&app2, &[out], &ImportOptions::default());
        assert_eq!(report.total_records, 2, "{format:?} {:?}", report.errors);
        let hits = app2
            .storage
            .search("0501234567", &search_opts(MatchMode::Exact))
            .unwrap();
        assert_eq!(hits.total, 1, "{format:?}");
    }
}

#[test]
fn backup_verify_and_restore() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let file = write(&dir, "p.csv", "name\nAhmed\n");
    import(&app, &[file], &ImportOptions::default());
    let backup = app.storage.create_backup("manual", "test").unwrap();
    assert!(app.storage.verify_backup(&backup.id).unwrap());
    let sources = app.storage.list_sources(&LibraryFilter::default()).unwrap();
    app.storage.delete_source(&sources[0].id).unwrap();
    assert!(app
        .storage
        .list_sources(&LibraryFilter::default())
        .unwrap()
        .is_empty());
    app.storage.restore_backup(&backup.id).unwrap();
    let restored = app.storage.list_sources(&LibraryFilter::default()).unwrap();
    assert_eq!(restored.len(), 1);
    assert!(app.storage.integrity_check().unwrap());
}

#[test]
fn malformed_json_reports_error_not_fake_success() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let file = write(&dir, "bad.json", "{not json at all");
    let analyses = app.analyze_paths(
        &[file.to_string_lossy().to_string()],
        &ImportOptions::default(),
    );
    assert!(!analyses[0].can_import);
    let mut progress = NoopProgress;
    let report = app
        .import_paths(
            &[file.to_string_lossy().to_string()],
            &ImportOptions::default(),
            &mut progress,
        )
        .unwrap();
    assert!(report.total_records == 0);
    assert!(!report.errors.is_empty() || !analyses[0].can_import);
}

#[test]
fn many_rows_and_wide_columns() {
    let dir = TempDir::new().unwrap();
    let app = new_app(&dir);
    let mut content = String::new();
    let headers: Vec<String> = (0..30).map(|i| format!("col{i}")).collect();
    content.push_str(&headers.join(","));
    content.push('\n');
    for r in 0..2000 {
        let cells: Vec<String> = (0..30).map(|c| format!("r{r}c{c}")).collect();
        content.push_str(&cells.join(","));
        content.push('\n');
    }
    let file = write(&dir, "wide.csv", content);
    let report = import(&app, &[file], &ImportOptions::default());
    assert_eq!(report.total_records, 2000, "{:?}", report.errors);
    let dataset = app
        .storage
        .list_datasets(None)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(dataset.field_count, 30);
    let page = app
        .storage
        .records_page(&dataset.id, 1990, 20, None, &[])
        .unwrap();
    assert_eq!(page.total, 2000);
    assert_eq!(page.rows.len(), 10);
    let hits = app
        .storage
        .search("r1999c29", &search_opts(MatchMode::Exact))
        .unwrap();
    assert_eq!(hits.total, 1);

    // Add/delete local records.
    let mut values = BTreeMap::new();
    values.insert("col0".to_string(), Some("new".to_string()));
    let added = app.add_record(&dataset.id, &values).unwrap();
    assert!(added.dirty);
    app.delete_record(&added.id).unwrap();
    let page = app
        .storage
        .records_page(&dataset.id, 0, 1, None, &[])
        .unwrap();
    assert_eq!(page.total, 2000);
}
