//! XLSX files, written part by part, so that a case can have every detail that a library would hide.

use super::sheet::{Cell, Sheet, Workbook, reference};
use super::{archive, escape};
use std::fmt::Write as _;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const PART: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

/// Writes a workbook.
#[must_use]
pub fn write(workbook: &Workbook) -> Vec<u8> {
    let formats = workbook.formats();
    let mut strings: Vec<&str> = Vec::new();
    let sheets: Vec<String> = workbook
        .sheets
        .iter()
        .map(|sheet| sheet_part(sheet, &formats, &mut strings))
        .collect();

    let mut types = format!(
        "{HEAD}<Types xmlns=\"{PACKAGE}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{PART}.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{PART}.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"{PART}.sharedStrings+xml\"/>"
    );
    let mut list = String::new();
    let mut links = format!("{HEAD}<Relationships xmlns=\"{PACKAGE}/relationships\">");
    for (index, sheet) in workbook.sheets.iter().enumerate() {
        let number = index + 1;
        let state = if sheet.hidden {
            " state=\"hidden\""
        } else {
            ""
        };
        let _ = write!(
            types,
            "<Override PartName=\"/xl/worksheets/sheet{number}.xml\" ContentType=\"{PART}.worksheet+xml\"/>"
        );
        let _ = write!(
            list,
            "<sheet name=\"{}\" sheetId=\"{number}\"{state} r:id=\"rId{number}\"/>",
            escape(&sheet.name)
        );
        let _ = write!(
            links,
            "<Relationship Id=\"rId{number}\" Type=\"{RELATIONS}/worksheet\" Target=\"worksheets/sheet{number}.xml\"/>"
        );
    }
    types += "</Types>";
    let next = workbook.sheets.len() + 1;
    let _ = write!(
        links,
        "<Relationship Id=\"rId{next}\" Type=\"{RELATIONS}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"{RELATIONS}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>",
        next + 1
    );
    let system = if workbook.system_1904 {
        "<workbookPr date1904=\"1\"/>"
    } else {
        "<workbookPr/>"
    };
    let mut texts = format!(
        "{HEAD}<sst xmlns=\"{MAIN}\" uniqueCount=\"{}\">",
        strings.len()
    );
    for text in &strings {
        let _ = write!(
            texts,
            "<si><t xml:space=\"preserve\">{}</t></si>",
            escape(text)
        );
    }
    texts += "</sst>";

    let names: Vec<String> = (1..=workbook.sheets.len())
        .map(|number| format!("xl/worksheets/sheet{number}.xml"))
        .collect();
    let mut files = vec![
        ("[Content_Types].xml", types),
        (
            "_rels/.rels",
            format!(
                "{HEAD}<Relationships xmlns=\"{PACKAGE}/relationships\"><Relationship Id=\"rId1\" Type=\"{RELATIONS}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{RELATIONS}\">{system}<sheets>{list}</sheets></workbook>"
            ),
        ),
        ("xl/_rels/workbook.xml.rels", links),
        ("xl/styles.xml", styles(&formats)),
        ("xl/sharedStrings.xml", texts),
    ];
    files.extend(names.iter().map(String::as_str).zip(sheets));
    archive(&files, &[])
}

fn styles(formats: &[&str]) -> String {
    let own: String = formats
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, code)| {
            format!(
                "<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>",
                163 + index,
                escape(code)
            )
        })
        .collect();
    let own = if own.is_empty() {
        own
    } else {
        format!("<numFmts count=\"{}\">{own}</numFmts>", formats.len() - 1)
    };
    let uses: String = (0..formats.len())
        .map(|index| {
            let id = if index == 0 { 0 } else { 163 + index };
            format!("<xf numFmtId=\"{id}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>")
        })
        .collect();
    format!(
        "{HEAD}<styleSheet xmlns=\"{MAIN}\">{own}<fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"1\"><fill><patternFill patternType=\"none\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{uses}</cellXfs></styleSheet>",
        formats.len()
    )
}

fn sheet_part<'a>(sheet: &'a Sheet, formats: &[&str], strings: &mut Vec<&'a str>) -> String {
    let mut rows = String::new();
    for (row, cells) in sheet.rows.iter().enumerate() {
        let hidden = if sheet.hidden_rows.contains(&row) {
            " hidden=\"1\""
        } else {
            ""
        };
        let mut content = String::new();
        for (column, cell) in cells.iter().enumerate() {
            content += &cell_part(cell, &reference(row, column), formats, strings);
        }
        // A spreadsheet leaves out rows without cells.
        if !content.is_empty() || !hidden.is_empty() {
            let _ = write!(rows, "<row r=\"{}\"{hidden}>{content}</row>", row + 1);
        }
    }
    let merges: String = sheet
        .merges
        .iter()
        .map(|&(top, left, bottom, right)| {
            format!(
                "<mergeCell ref=\"{}:{}\"/>",
                reference(top, left),
                reference(bottom, right)
            )
        })
        .collect();
    let merges = if merges.is_empty() {
        merges
    } else {
        format!(
            "<mergeCells count=\"{}\">{merges}</mergeCells>",
            sheet.merges.len()
        )
    };
    format!("{HEAD}<worksheet xmlns=\"{MAIN}\"><sheetData>{rows}</sheetData>{merges}</worksheet>")
}

fn cell_part<'a>(
    cell: &'a Cell,
    name: &str,
    formats: &[&str],
    strings: &mut Vec<&'a str>,
) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(text) => {
            let index = strings
                .iter()
                .position(|known| known == text)
                .unwrap_or_else(|| {
                    strings.push(text);
                    strings.len() - 1
                });
            format!("<c r=\"{name}\" t=\"s\"><v>{index}</v></c>")
        }
        Cell::Number(value, format) => {
            let style = formats
                .iter()
                .position(|known| known == format)
                .unwrap_or(0);
            format!(
                "<c r=\"{name}\" s=\"{style}\"><v>{}</v></c>",
                stored(*value)
            )
        }
        Cell::Boolean(value) => format!("<c r=\"{name}\" t=\"b\"><v>{}</v></c>", u8::from(*value)),
        Cell::Error(code) => format!("<c r=\"{name}\" t=\"e\"><v>{code}</v></c>"),
        Cell::Formula(formula, result) => {
            let formula = format!("<f>{}</f>", escape(formula));
            match result.as_ref() {
                // The result of a formula with text is in the cell, not in the shared list.
                Cell::Text(text) => {
                    format!(
                        "<c r=\"{name}\" t=\"str\">{formula}<v>{}</v></c>",
                        escape(text)
                    )
                }
                other => cell_part(other, name, formats, strings).replacen(
                    "<v>",
                    &format!("{formula}<v>"),
                    1,
                ),
            }
        }
    }
}

/// Writes a number with 17 digits, as Excel does: `25492.8` is stored as `25492.799999999999`.
fn stored(value: f64) -> String {
    if value.fract() == 0.0 {
        return value.to_string();
    }
    let whole = value.abs().trunc().to_string();
    let digits = if whole == "0" {
        17
    } else {
        17_usize.saturating_sub(whole.len())
    };
    format!("{value:.digits$}").trim_end_matches('0').to_owned()
}

#[cfg(test)]
mod tests {
    use super::stored;

    #[test]
    fn numbers_have_the_digits_of_a_spreadsheet() {
        assert_eq!(stored(25_492.8), "25492.799999999999");
        assert_eq!(stored(43_833.0), "43833");
        assert_eq!(stored(-0.5), "-0.5");
    }
}
