use super::*;
use ds_recipe::copies::Method;
use std::fs;

fn named(table: &str, column: &str) -> Named {
    Named {
        table: table.to_owned(),
        column: column.to_owned(),
    }
}

fn report() -> Report {
    Report {
        name: "Visits for the university".to_owned(),
        receiver: Receiver::Organization,
        group: 5,
        people: 4914,
        find: Find {
            descriptions: vec![named("patients", "born"), named("patients", "city")],
            alone: 31,
            few: 1702,
            left_out: (12, 40),
            events: vec![named("visits", "day")],
            tried: 1000,
            found: [120, 640, 901],
        },
        join: Join {
            codes: vec![named("patients", "id"), named("visits", "patient")],
            key: Keys::Kept { copies: 3 },
            matched: 4800,
        },
        learn: Learn {
            secrets: vec![named("visits", "diagnosis")],
            same: 7,
        },
        columns: vec![
            (named("patients", "id"), Some(Changed::By(Method::Token {}))),
            (named("patients", "city"), None),
        ],
        removed: 2,
        still: vec![Still {
            column: named("visits", "cost"),
            filled: (15_000, 14_960),
            different: (812, 812),
            average: Some((1234.5678, 1250.0)),
            spread: Some((310.25, 310.25)),
        }],
        related: vec![Related {
            one: named("visits", "cost"),
            other: "minutes".to_owned(),
            together: (0.8234, 0.8012),
        }],
    }
}

#[test]
fn each_count_is_in_a_sentence() {
    let page = report().page(Language::English);
    for sentence in [
        "The copy has 4,914 people.",
        "31 of 4,914 people are alone: nobody else has the same values in these columns.",
        "1,702 of 4,914 people are in a group of fewer than 5.",
        "because their group was too small: 12. Rows that left with them: 40.",
        "The app tried it with 1,000 people. One known event points to only one person for 120 of them, two known \
         events for 640, and three for 901.",
        "Copies made with the same key, with this one: 3.",
        "4,800 of 4,914 people can be found in the copy by somebody who has the original data",
        "7 of 4,914 people are in a group where everybody has the same value in one of them.",
        "Columns of the original that are not in this copy: 2.",
        "<code>patients.born</code>, <code>patients.city</code>",
        "This number is a choice, not a rule of a law.",
    ] {
        assert!(page.contains(sentence), "{sentence}");
    }
    let page = report().page(Language::Spanish);
    for sentence in [
        "31 de 4,914 personas están solas: nadie más tiene los mismos valores en estas columnas.",
        "Copias hechas con la misma clave, con esta: 3.",
        "4,800 de 4,914 personas se pueden encontrar en la copia",
    ] {
        assert!(page.contains(sentence), "{sentence}");
    }
}

#[test]
fn one_person_has_its_own_words() {
    let mut report = report();
    report.people = 1;
    report.find.alone = 1;
    assert!(
        report
            .page(Language::English)
            .contains("1 of 1 person is alone")
    );
    assert!(
        report
            .page(Language::Spanish)
            .contains("1 de 1 persona está sola")
    );
}

#[test]
fn a_number_of_the_original_is_never_on_the_page() {
    let page = report().page(Language::English);
    // The average and the spread of the original are numbers of its rows, so only their change is there.
    assert!(page.contains("<td>1% higher</td><td>The same</td>"));
    for number in ["1234", "1,234", "1250", "1,250", "310"] {
        assert!(!page.contains(number), "{number}");
    }
    assert!(page.contains("<td>14,960, before 15,000</td><td>812</td>"));
    assert!(page.contains("0.82 before, 0.80 now"));
}

#[test]
fn the_page_never_says_that_a_copy_is_safe() {
    for language in [Language::English, Language::Spanish] {
        let page = report().page(language).to_lowercase();
        // The rule of the page for its own style has this word.
        let page = page.replace("'unsafe-inline'", "");
        for word in [
            "safe",
            "segur",
            "compliant",
            "cumple",
            "gdpr",
            "guarantee",
            "garant",
        ] {
            assert!(!page.contains(word), "{word}");
        }
        // The only place of this word explains why the app does not say it.
        let word = match language {
            Language::English => "anonymous",
            Language::Spanish => "anónim",
        };
        assert_eq!(page.matches(word).count(), 1);
        assert!(
            page.contains("does not call a copy anonymous")
                || page.contains("no llama anónima a una copia")
        );
    }
}

#[test]
fn both_languages_have_the_same_parts() {
    let english = report().page(Language::English);
    let spanish = report().page(Language::Spanish);
    for part in ["<h2>", "<p>", "<li>", "<tr>", "<td>"] {
        assert_eq!(
            english.matches(part).count(),
            spanish.matches(part).count(),
            "{part}"
        );
    }
    assert_eq!(english.matches("<h2>").count(), 6);
}

#[test]
fn a_name_cannot_change_the_page() {
    let mut report = report();
    report.name = "<script>alert(1)</script>".to_owned();
    report.find.descriptions = vec![named("a\"b", "<img src=x>")];
    let page = report.page(Language::English);
    assert!(!page.contains("<script"));
    assert!(!page.contains("<img"));
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(page.contains("default-src 'none'"));
}

#[test]
fn a_copy_without_people_and_with_a_key_of_one_time_says_so() {
    let mut report = report();
    report.people = 0;
    report.find = Find::default();
    report.learn = Learn::default();
    report.join.key = Keys::Once;
    let page = report.page(Language::English);
    assert_eq!(
        page.matches("No table of this copy is about people.")
            .count(),
        2
    );
    assert!(page.contains("The key of this copy was not kept."));
    assert!(!page.contains("can be found"));
}

#[test]
fn the_page_is_written_beside_the_copy_and_never_over_a_file_of_somebody_else() {
    let folder = tempfile::tempdir().unwrap();
    let copy = folder.path().join("copy.sqlite");
    fs::write(&copy, "").unwrap();
    let name = report().write(&copy, Language::English).unwrap();
    assert_eq!(name, "copy.sqlite.report.html");
    let written = fs::read_to_string(folder.path().join(&name)).unwrap();
    assert!(written.starts_with(START));
    // The same page again changes nothing, and another language replaces it.
    assert_eq!(report().write(&copy, Language::Spanish).unwrap(), name);
    let again = fs::read_to_string(folder.path().join(&name)).unwrap();
    assert!(again.contains("Informe de la copia protegida"));

    let other = folder.path().join("other.sqlite");
    let own = folder.path().join("other.sqlite.report.html");
    fs::write(&own, "my notes").unwrap();
    assert_eq!(
        report().write(&other, Language::English),
        Err(OutputError::Occupied)
    );
    assert_eq!(fs::read_to_string(&own).unwrap(), "my notes");
}

#[test]
fn a_folder_of_files_knows_its_report() {
    let folder = tempfile::tempdir().unwrap();
    let name = report().write(folder.path(), Language::English).unwrap();
    assert_eq!(name, NAME);
    assert!(dictionary::is_ours(folder.path(), NAME));
    fs::write(folder.path().join(NAME), "my notes").unwrap();
    assert!(!dictionary::is_ours(folder.path(), NAME));
}
