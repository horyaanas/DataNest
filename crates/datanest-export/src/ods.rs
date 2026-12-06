use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub struct OdsWriter;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
 <manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
 <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
</manifest:manifest>
"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
 <office:font-face-decls>
  <style:font-face style:name="Liberation Sans" svg:font-family="Liberation Sans" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"/>
 </office:font-face-decls>
 <office:styles/>
</office:document-styles>
"#;

fn table_xml(table: &ExportTable, options: &ExportOptions) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "<table:table table:name=\"{}\">",
        xml_escape(&table.name)
    ));
    s.push_str(&format!(
        "<table:table-column table:number-columns=\"{}\"/>",
        table.fields.len().max(1)
    ));
    let mut push_row = |cells: &[String], s: &mut String| {
        s.push_str("<table:table-row>");
        for v in cells {
            if v.is_empty() {
                s.push_str("<table:table-cell/>");
            } else {
                s.push_str(&format!(
                    "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>",
                    xml_escape(v)
                ));
            }
        }
        s.push_str("</table:table-row>");
    };
    if options.include_headers {
        let headers: Vec<String> = table.fields.iter().map(|f| f.label.clone()).collect();
        push_row(&headers, &mut s);
    }
    for row in &table.rows {
        let cells: Vec<String> = row
            .iter()
            .map(|c| {
                c.as_deref()
                    .map(|v| format_value(v, options))
                    .unwrap_or_default()
            })
            .collect();
        push_row(&cells, &mut s);
    }
    s.push_str("</table:table>");
    s
}

pub fn write_ods_workbook(
    destination: &Path,
    tables: &[ExportTable],
    options: &ExportOptions,
) -> Result<u64> {
    let mut content = String::new();
    content.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.2">
<office:automatic-styles/>
<office:body><office:spreadsheet>"#);
    for t in tables {
        content.push_str(&table_xml(t, options));
    }
    content.push_str("</office:spreadsheet></office:body></office:document-content>\n");

    let file = std::fs::File::create(destination)?;
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored)
        .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .map_err(datanest_core::DataNestError::Io)?;
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("content.xml", deflated)
        .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
    zip.write_all(content.as_bytes())
        .map_err(datanest_core::DataNestError::Io)?;
    zip.start_file("styles.xml", deflated)
        .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
    zip.write_all(STYLES.as_bytes())
        .map_err(datanest_core::DataNestError::Io)?;
    zip.start_file("META-INF/manifest.xml", deflated)
        .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
    zip.write_all(MANIFEST.as_bytes())
        .map_err(datanest_core::DataNestError::Io)?;
    zip.finish()
        .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
    Ok(file_len(destination))
}

impl ExportWriter for OdsWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Ods
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        write_ods_workbook(destination, std::slice::from_ref(table), options)
    }
}
