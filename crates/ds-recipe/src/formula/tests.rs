use super::kinds::{Needs, Why};
use super::parse::{Fault, parse};
use super::run::{Calculation, Trouble};
use super::write::write;
use super::{Formula, Function, Language, NeedsValue};
use crate::check::{Column, ColumnType};
use crate::ids::{ColumnId, ValueId};
use crate::private::{Private, Value};

const COLUMNS: [(&str, ColumnType); 9] = [
    ("Price", ColumnType::Decimal { scale: 2 }),
    ("Pieces", ColumnType::Integer),
    ("Name", ColumnType::Text),
    ("Last name", ColumnType::Raw),
    ("Day", ColumnType::Date),
    ("Sent", ColumnType::DateTime),
    ("Paid", ColumnType::Boolean),
    ("Odd ] name", ColumnType::Text),
    ("Año", ColumnType::Integer),
];

fn columns() -> Vec<Column> {
    let column = |(id, (name, kind)): (u32, &(&str, ColumnType))| Column {
        id: ColumnId(id),
        name: (*name).to_owned(),
        kind: *kind,
    };
    (1..).zip(&COLUMNS).map(column).collect()
}

fn kind(id: ColumnId) -> Option<ColumnType> {
    columns()
        .into_iter()
        .find(|column| column.id == id)
        .map(|column| column.kind)
}

fn read_in(text: &str, language: Language) -> Result<(Formula, Private), Fault> {
    let mut private = Private::default();
    let mut next = 0;
    let formula = parse(text, &columns(), language, &mut |text| {
        next += 1;
        private.values.insert(ValueId(next), Value::Text(text));
        ValueId(next)
    })?;
    Ok((formula, private))
}

fn read(text: &str) -> (Formula, Private) {
    read_in(text, Language::English).unwrap()
}

fn wrong(text: &str) -> (&str, Why) {
    let fault = read_in(text, Language::English).unwrap_err();
    (text.get(fault.range).unwrap(), fault.why)
}

/// The value of a formula for one row.
fn try_with(text: &str, row: &[(&str, &str)]) -> Result<Option<String>, Trouble> {
    let (formula, private) = read(text);
    let calculation = Calculation::new(&formula, &kind, &private).unwrap();
    let cells: Vec<Option<&str>> = formula
        .columns()
        .into_iter()
        .map(|id| {
            let name = COLUMNS[usize::try_from(id.0).unwrap() - 1].0;
            row.iter()
                .find(|(column, _)| *column == name)
                .map(|(_, value)| *value)
        })
        .collect();
    calculation.run(&cells)
}

fn with(text: &str, row: &[(&str, &str)]) -> String {
    let value = try_with(text, row).unwrap();
    value.unwrap_or_else(|| "missing".to_owned())
}

fn value(text: &str) -> String {
    with(text, &[])
}

#[test]
fn a_formula_calculates_with_exact_decimals() {
    let row = [("Price", "19.99"), ("Pieces", "3")];
    assert_eq!(with("=[Price] * [Pieces]", &row), "59.97");
    assert_eq!(with("price*pieces*16%", &row), "9.5952");
    assert_eq!(with("ROUND([Price] * [Pieces] * 0.16, 2)", &row), "9.6");
    assert_eq!(with("[Price] / [Pieces]", &row), "6.663333");
    assert_eq!(
        with("[Price] / [Pieces] * [Pieces] = [Price]", &row),
        "true"
    );
    assert_eq!(value("1 + 2 * 3 - 4 / 2"), "5");
    assert_eq!(value("(1 + 2) * -3"), "-9");
    assert_eq!(value("10 - 3 - 2"), "5");
    assert_eq!(value("MOD(-7, 3)"), "2");
    assert_eq!(value("ABS(-2.50)"), "2.5");
    assert_eq!(value("ROUND(1250, -2)"), "1300");
}

#[test]
fn a_missing_value_is_never_a_zero() {
    let row = [("Pieces", "3")];
    assert_eq!(with("[Price] + [Pieces]", &row), "missing");
    assert_eq!(with("[Price] > 5", &row), "missing");
    assert_eq!(with("IF([Price] > 5, \"big\", \"small\")", &row), "missing");
    assert_eq!(with("IFBLANK([Price], 0) + [Pieces]", &row), "3");
    assert_eq!(with("SUM([Price], [Pieces])", &row), "3");
    assert_eq!(with("AVERAGE([Price], [Pieces], 4)", &row), "3.5");
    assert_eq!(with("MAX([Price], [Pieces])", &row), "3");
    assert_eq!(with("MIN([Price])", &row), "missing");
    assert_eq!(with("AND([Paid], FALSE)", &row), "false");
    assert_eq!(with("OR([Paid], FALSE)", &row), "missing");
}

#[test]
fn two_quotes_ask_if_a_value_is_missing() {
    let formula = "IF([Name] = \"\", \"nobody\", [Name])";
    assert_eq!(with(formula, &[]), "nobody");
    assert_eq!(with(formula, &[("Name", "Ana")]), "Ana");
    assert_eq!(with("[Price] <> \"\"", &[]), "false");
    assert_eq!(with("ISBLANK([Day])", &[]), "true");
    let formula = "IF([Pieces] = 0, \"\", [Price] / [Pieces])";
    let row = [("Pieces", "0"), ("Price", "5.00")];
    assert_eq!(with(formula, &row), "missing");
}

#[test]
fn texts_can_be_joined_and_cut() {
    let row = [
        ("Name", "José"),
        ("Last name", "de la O"),
        ("Price", "0.50"),
    ];
    assert_eq!(with("[Name] & \" \" & [Last name]", &row), "José de la O");
    assert_eq!(with("[Name] & \" \" & [Last name]", &row[..1]), "José");
    assert_eq!(with("[Name] & \" \" & [Last name]", &[]), "missing");
    assert_eq!(with("\"$\" & [Price]", &row), "$0.5");
    assert_eq!(with("UPPER(LEFT([Name], 1))", &row), "J");
    assert_eq!(with("RIGHT([Name], 2)", &row), "sé");
    assert_eq!(with("LEFT([Name], 99)", &row), "José");
    assert_eq!(with("MID([Name], 2, 2)", &row), "os");
    // The accent is a character of its own here.
    assert_eq!(with("LEN([Name])", &[("Name", "Jose\u{301}")]), "4");
    assert_eq!(with("SUBSTITUTE([Name], \"J\", \"\")", &row), "osé");
    assert_eq!(with("CONTAINS([Last name], \"LA\")", &row), "true");
    assert_eq!(with("PROPER(\"ana LUISA\")", &row), "Ana Luisa");
    assert_eq!(with("TRIM(\" a   b \")", &row), "a b");
}

#[test]
fn dates_follow_the_calendar() {
    let row = [("Day", "2024-02-29"), ("Sent", "2024-03-01T08:30:00")];
    assert_eq!(with("[Day] + 366", &row), "2025-03-01");
    assert_eq!(with("[Day] - 60", &row), "2023-12-31");
    assert_eq!(with("DATE([Sent]) - [Day]", &row), "1");
    assert_eq!(with("YEAR([Sent]) * 100 + MONTH([Sent])", &row), "202403");
    // The first of March of 2024 was a Friday.
    assert_eq!(with("WEEKDAY([Sent])", &row), "6");
    assert_eq!(value("DATE(1970, 1, 1) + 0"), "1970-01-01");
    assert_eq!(value("DATE(2026, 12, 31) - DATE(1900, 1, 1)"), "46385");
    assert_eq!(with("[Day] < DATE(2024, 3, 1)", &row), "true");
}

#[test]
fn every_day_of_400_years_has_one_number() {
    let (formula, private) = read("DATE(1999, 12, 31) + [Pieces]");
    let next = Calculation::new(&formula, &kind, &private).unwrap();
    let (formula, private) = read("[Day] - DATE(1999, 12, 31)");
    let back = Calculation::new(&formula, &kind, &private).unwrap();
    let mut before = String::new();
    for days in 0..146_100 {
        let days = days.to_string();
        let day = next.run(&[Some(&days)]).unwrap().unwrap();
        assert!(before < day, "{before} {day}");
        assert_eq!(back.run(&[Some(&day)]).unwrap(), Some(days));
        before = day;
    }
    assert_eq!(before, "2400-01-02");
}

#[test]
fn a_row_without_a_result_says_why() {
    let zero = [("Pieces", "0"), ("Price", "5.00")];
    let run = |text| try_with(text, &zero).unwrap_err();
    assert_eq!(run("[Price] / [Pieces]"), Trouble::DividedByZero);
    assert_eq!(run("MOD([Price], [Pieces])"), Trouble::DividedByZero);
    assert_eq!(run("DATE(2026, 2, 30)"), Trouble::NotADay);
    assert_eq!(run("DATE(9999, 12, 31) + 1"), Trouble::NotADay);
    assert_eq!(run("LEFT(\"abc\", 0 - 1)"), Trouble::NotPossible);
    assert_eq!(run("MID(\"abc\", 0, 1)"), Trouble::NotPossible);
    let large = [("Pieces", "9000000000000000000")];
    let twice = try_with("[Pieces] * 2", &large);
    assert_eq!(twice.unwrap_err(), Trouble::TooLarge);
}

#[test]
fn a_compared_number_keeps_its_decimals_inside_of_a_text() {
    assert_eq!(value("(\"A\" & 1.5) = \"A1.5\""), "true");
    assert_eq!(value("(\"A\" & 2) = \"A2\""), "true");
    let (formula, _) = read("[Price] = 1.5");
    let saved = serde_json::to_string(&formula).unwrap();
    assert!(
        saved.contains("\"scale\":1") && !saved.contains("1.5"),
        "{saved}"
    );
}

#[test]
fn a_decimal_comma_between_semicolons_is_not_two_parts() {
    assert_eq!(wrong("ROUND([Price]; 1,5)"), (",", Why::Comma));
    assert_eq!(with("ROUND([Price],1)", &[("Price", "5.25")]), "5.3");
    assert_eq!(with("ROUND([Price]; 1)", &[("Price", "5.25")]), "5.3");
}

#[test]
fn an_error_points_to_its_place() {
    let kind = |needs, has| Why::Type {
        needs,
        has: Some(has),
    };
    assert_eq!(wrong("  "), ("  ", Why::Empty));
    assert_eq!(wrong("[Price] + "), ("", Why::Missing));
    assert_eq!(wrong("[Price] * (2 + 1"), ("(", Why::Open));
    assert_eq!(wrong("[Price] ^ 2"), ("^", Why::Sign));
    assert_eq!(wrong("[Price"), ("[Price", Why::Unfinished));
    assert_eq!(wrong("[Name] & \"a"), ("\"a", Why::Unfinished));
    assert_eq!(wrong("[Cost] * 2"), ("[Cost]", Why::UnknownColumn));
    assert_eq!(wrong("COST(2)"), ("COST", Why::UnknownFunction));
    assert_eq!(wrong("[Price] * 1,5"), (",", Why::Comma));
    assert_eq!(wrong("[Price] [Name]"), ("[Name]", Why::Unexpected));
    let parts = Why::Parts { least: 2, most: 3 };
    assert_eq!(wrong("1 + IF([Paid])"), ("IF([Paid])", parts));
    let text = kind(Needs::Number, ColumnType::Text);
    assert_eq!(wrong("2 * ([Name])"), ("([Name])", text));
    let same = Needs::Same(ColumnType::Text);
    assert_eq!(wrong("[Name] = 5"), ("5", kind(same, ColumnType::Integer)));
    assert_eq!(
        wrong("[Day] + 1.5"),
        ("1.5", kind(Needs::Whole, ColumnType::Decimal { scale: 1 }))
    );
    assert_eq!(wrong("\"\""), ("\"\"", Why::Empty));
    assert_eq!(wrong("0.1234567890123456789").1, Why::Digits);
    assert_eq!(wrong(&"(".repeat(3000)).1, Why::TooLarge);
    assert_eq!(wrong(&"-".repeat(900)).1, Why::TooLarge);
}

#[test]
fn a_formula_can_be_written_in_two_languages() {
    let texts = [
        ("IF([Paid], [Price], 0)", "SI([Paid], [Price], 0)"),
        ("NOT(ISBLANK([Año]))", "NO(ESBLANCO([Año]))"),
        ("YEAR([Day]) & \"\"\"\"", "AÑO([Day]) & \"\"\"\""),
        ("[Paid] = TRUE", "[Paid] = VERDADERO"),
        ("([Price] + 1) * 2", "([Price] + 1) * 2"),
        ("[Price] - ([Pieces] - 1)", "[Price] - ([Pieces] - 1)"),
        ("-([Price] + 1) / 2", "-([Price] + 1) / 2"),
        ("[Price] + 1 + 2 - 3 + 4", "[Price] + 1 + 2 - 3 + 4"),
        ("[Odd ]] name] & \" \"", "[Odd ]] name] & \" \""),
        ("[Price] > -5", "[Price] > -5"),
    ];
    for (english, spanish) in texts {
        let name = |id: ColumnId| {
            COLUMNS
                .get(usize::try_from(id.0).ok()? - 1)
                .map(|(name, _)| *name)
        };
        let (formula, private) = read(english);
        let show = |language| write(&formula, &name, &private, language).unwrap();
        assert_eq!(show(Language::English), english);
        assert_eq!(show(Language::Spanish), spanish);
        assert_eq!(read_in(spanish, Language::Spanish).unwrap().0, formula);
        // The words of the other language are known.
        assert_eq!(read_in(spanish, Language::English).unwrap().0, formula);
    }
    let (formula, _) = read_in("si(año(day)=2024;“sí”;“no”)", Language::Spanish).unwrap();
    assert_eq!(formula.columns(), [ColumnId(5)]);
}

#[test]
fn no_word_has_two_meanings() {
    let mut words: Vec<(String, Function)> = Vec::new();
    for &function in Function::ALL {
        for language in [Language::English, Language::Spanish] {
            let word = crate::words::plain(function.word(language));
            if word.is_empty() {
                continue;
            }
            for (other, same) in &words {
                assert!(*other != word || *same == function, "{word}");
            }
            words.push((word, function));
        }
    }
}

#[test]
fn a_recipe_has_the_calculation_but_no_text_and_no_compared_number() {
    let (formula, private) = read("IF([Price] * 0.16 > 45210, \"planted\", [Name])");
    let recipe = serde_json::to_string(&formula).unwrap();
    for planted in ["45210", "0.16", "planted"] {
        assert!(!recipe.contains(planted), "{recipe}");
    }
    assert_eq!(formula.values().len(), 3);
    assert_eq!(serde_json::from_str::<Formula>(&recipe).unwrap(), formula);
    let lost = Calculation::new(&formula, &kind, &Private::default());
    assert_eq!(lost.unwrap_err(), NeedsValue);
    assert_eq!(private.values.len(), 3);
    // What a price is multiplied with is part of the method.
    let (formula, private) = read("[Price] * 1.16");
    assert!(serde_json::to_string(&formula).unwrap().contains("1.16"));
    assert!(private.values.is_empty());
}

#[test]
fn a_formula_of_another_person_has_limits() {
    let mut deep = Formula::Truth { yes: true };
    for _ in 0..60 {
        deep = Formula::Call {
            function: Function::Not,
            of: vec![deep],
        };
    }
    assert!(deep.is_too_large());
    let wide = Formula::Call {
        function: Function::And,
        of: vec![Formula::Truth { yes: true }; 600],
    };
    assert!(wide.is_too_large());
    let good = Formula::Call {
        function: Function::And,
        of: vec![Formula::Truth { yes: true }; 100],
    };
    assert!(!good.is_too_large());
}
