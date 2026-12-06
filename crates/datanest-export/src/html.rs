use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::Result;
use std::path::Path;

pub struct HtmlWriter;

impl ExportWriter for HtmlWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Html
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        let dir = if options.rtl { "rtl" } else { "ltr" };
        let mut s = String::new();
        s.push_str("<!DOCTYPE html>\n");
        s.push_str(&format!(
            "<html lang=\"en\" dir=\"{dir}\">\n<head>\n<meta charset=\"utf-8\">\n"
        ));
        s.push_str(&format!("<title>{}</title>\n", html_escape(&table.name)));
        s.push_str("<style>table{border-collapse:collapse}th,td{border:1px solid #ccc;padding:6px 10px;text-align:start}th{background:#f2f3fa}</style>\n");
        s.push_str("</head>\n<body>\n");
        s.push_str(&format!("<h1>{}</h1>\n<table>\n", html_escape(&table.name)));
        if options.include_headers {
            s.push_str("<thead><tr>");
            for f in &table.fields {
                s.push_str(&format!("<th>{}</th>", html_escape(&f.label)));
            }
            s.push_str("</tr></thead>\n");
        }
        s.push_str("<tbody>\n");
        for row in &table.rows {
            s.push_str("<tr>");
            for cell in row {
                let v = cell
                    .as_deref()
                    .map(|x| format_value(x, options))
                    .unwrap_or_default();
                s.push_str(&format!("<td>{}</td>", html_escape(&v)));
            }
            s.push_str("</tr>\n");
        }
        s.push_str("</tbody>\n</table>\n</body>\n</html>\n");
        write_text_file(destination, &s, "utf-8")
    }
}
