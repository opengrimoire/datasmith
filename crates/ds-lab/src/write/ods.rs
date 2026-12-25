//! ODS files, the format of LibreOffice.

use super::sheet::{Cell, Sheet, Workbook};
use super::{archive, escape};
use crate::words::Day;
use std::fmt::Write as _;

const NAMES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

/// Writes a workbook. ODS stores real dates, so the date system does not matter.
#[must_use]
pub fn write(workbook: &Workbook) -> Vec<u8> {
    let tables: String = workbook.sheets.iter().map(table).collect();
    let styles = if workbook.sheets.iter().any(|sheet| sheet.hidden) {
        "<office:automatic-styles xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\"><style:style style:name=\"hidden\" style:family=\"table\"><style:table-properties table:display=\"false\"/></style:style></office:automatic-styles>"
    } else {
        ""
    };
    archive(
        &[
            (
                "mimetype",
                "application/vnd.oasis.opendocument.spreadsheet".to_owned(),
            ),
            (
                "META-INF/manifest.xml",
                format!(
                    "{HEAD}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>"
                ),
            ),
            (
                "content.xml",
                format!(
                    "{HEAD}<office:document-content {NAMES} office:version=\"1.3\">{styles}<office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"
                ),
            ),
        ],
        &["mimetype"],
    )
}

fn table(sheet: &Sheet) -> String {
    let mut rows = String::new();
    for (row, cells) in sheet.rows.iter().enumerate() {
        let hidden = if sheet.hidden_rows.contains(&row) {
            " table:visibility=\"collapse\""
        } else {
            ""
        };
        let _ = write!(rows, "<table:table-row{hidden}>");
        for (column, cell) in cells.iter().enumerate() {
            let span = sheet
                .merges
                .iter()
                .find(|merge| (merge.0, merge.1) == (row, column))
                .map(|merge| {
                    format!(
                        " table:number-columns-spanned=\"{}\" table:number-rows-spanned=\"{}\"",
                        merge.3 - merge.1 + 1,
                        merge.2 - merge.0 + 1
                    )
                })
                .unwrap_or_default();
            rows += &cell_part(cell, &span);
        }
        rows += "</table:table-row>";
    }
    let style = if sheet.hidden {
        " table:style-name=\"hidden\""
    } else {
        ""
    };
    format!(
        "<table:table table:name=\"{}\"{style}>{rows}</table:table>",
        escape(&sheet.name)
    )
}

fn cell_part(cell: &Cell, span: &str) -> String {
    match cell {
        Cell::Empty => format!("<table:table-cell{span}/>"),
        Cell::Text(text) => {
            let paragraphs: String = text
                .split('\n')
                .map(|part| format!("<text:p>{}</text:p>", escape(part)))
                .collect();
            format!(
                "<table:table-cell{span} office:value-type=\"string\">{paragraphs}</table:table-cell>"
            )
        }
        Cell::Number(value, format) if format.contains("yy") => {
            let day = Day::from_number(value.floor() as i64 - 25_569).iso();
            format!(
                "<table:table-cell{span} office:value-type=\"date\" office:date-value=\"{day}\"><text:p>{day}</text:p></table:table-cell>"
            )
        }
        Cell::Number(value, _) => format!(
            "<table:table-cell{span} office:value-type=\"float\" office:value=\"{value}\"><text:p>{value}</text:p></table:table-cell>"
        ),
        Cell::Boolean(value) => format!(
            "<table:table-cell{span} office:value-type=\"boolean\" office:boolean-value=\"{value}\"><text:p>{value}</text:p></table:table-cell>"
        ),
        Cell::Error(code) => format!(
            "<table:table-cell{span} office:value-type=\"string\" office:string-value=\"\"><text:p>{code}</text:p></table:table-cell>"
        ),
        Cell::Formula(formula, result) => cell_part(
            result,
            &format!("{span} table:formula=\"of:={}\"", escape(formula)),
        ),
    }
}
