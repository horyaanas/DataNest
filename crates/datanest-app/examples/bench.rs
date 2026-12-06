//! Manual benchmark: generate a large CSV, import it, search it, export it.
//! Run with: cargo run --release -p datanest-app --example bench -- <rows> [cols]

use datanest_app::DataNestApp;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rows: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let cols: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8);
    let root = PathBuf::from(std::env::temp_dir()).join("datanest-bench");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let csv_path = root.join("bench.csv");
    {
        let mut out = String::new();
        out.push_str(
            &(0..cols)
                .map(|c| format!("col{c}"))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
        for r in 0..rows {
            let cells: Vec<String> = (0..cols).map(|c| format!("value-{r}-{c}")).collect();
            out.push_str(&cells.join(","));
            out.push('\n');
        }
        std::fs::write(&csv_path, out).unwrap();
    }
    let csv_bytes = std::fs::metadata(&csv_path).unwrap().len();
    let app = DataNestApp::open(root.join("library/datanest.db")).unwrap();

    let t0 = Instant::now();
    let mut progress = NoopProgress;
    let report = app
        .import_paths(
            &[csv_path.to_string_lossy().to_string()],
            &ImportOptions::default(),
            &mut progress,
        )
        .unwrap();
    let import_ms = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let opts = SearchOptions {
        mode: MatchMode::FullText,
        limit: 50,
        ..Default::default()
    };
    let page = app.storage.search("value-99999-3", &opts).unwrap();
    let search_ms = t1.elapsed().as_millis();

    let dataset = app.storage.list_datasets(None).unwrap()[0].clone();
    let out_csv = root.join("out.csv");
    let t2 = Instant::now();
    let exported = app
        .export(&ExportRequest {
            dataset_ids: vec![dataset.id.clone()],
            record_ids: vec![],
            fields: vec![],
            options: ExportOptions {
                format: DataFormat::Csv,
                destination: out_csv.to_string_lossy().to_string(),
                ..Default::default()
            },
        })
        .unwrap();
    let export_ms = t2.elapsed().as_millis();

    let stats = app.storage.dashboard_stats().unwrap();
    println!("rows={rows} cols={cols} csv_bytes={csv_bytes}");
    println!(
        "import_records={} import_ms={import_ms} skipped={}",
        report.total_records, report.skipped_records
    );
    println!(
        "search_hits={} search_total={} search_ms={search_ms}",
        page.hits.len(),
        page.total
    );
    println!(
        "export_rows={} export_bytes={} export_ms={export_ms}",
        exported.rows, exported.bytes
    );
    println!(
        "db_bytes={} integrity={}",
        stats.database_bytes,
        app.storage.integrity_check().unwrap()
    );
    let _ = std::fs::remove_dir_all(&root);
}
