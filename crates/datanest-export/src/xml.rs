use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use std::path::Path;

pub struct XmlWriter;

impl ExportWriter for XmlWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Xml
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        let mut s = String::new();
        s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        s.push_str(&format!(
            "<dataset name=\"{}\" exported=\"{}\">\n",
            xml_escape(&table.name),
            chrono::Utc::now().to_rfc3339()
        ));
        for row in &table.rows {
            s.push_str("  <record>\n");
            for (i, field) in table.fields.iter().enumerate() {
                let v = row
                    .get(i)
                    .cloned()
                    .flatten()
                    .map(|x| format_value(&x, options))
                    .unwrap_or_default();
                s.push_str(&format!(
                    "    <field name=\"{}\">{}</field>\n",
                    xml_escape(&field.label),
                    xml_escape(&v)
                ));
            }
            s.push_str("  </record>\n");
        }
        s.push_str("</dataset>\n");
        write_text_file(destination, &s, &encoding_label(options))
    }
}
