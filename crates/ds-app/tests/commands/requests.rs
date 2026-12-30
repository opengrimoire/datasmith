//! Thirty requests in two languages, each with an invented answer and the result that a person expects.
//!
//! No model wrote these answers. They show that the complete way works for the usual wishes: the words are accepted,
//! the answer becomes steps, and the steps give the known result. They do not show how often a model is right.

use crate::call;
use crate::helper::opened;
use crate::steps::{accepted, id, people, texts, tried};
use serde_json::{Value, json};

/// What the table must be after the steps.
enum Known {
    /// The texts of a column, in the order of the rows.
    Texts(&'static str, &'static [&'static str]),
    /// The texts of a column, in any order.
    Mixed(&'static str, &'static [&'static str]),
    /// A column that the table no longer has.
    Gone(&'static str),
}

/// One request: the words of a person, the steps of the invented answer, and the known result.
struct Request {
    words: &'static str,
    steps: fn(&Value) -> Value,
    known: Known,
}

const fn request(words: &'static str, steps: fn(&Value) -> Value, known: Known) -> Request {
    Request {
        words,
        steps,
        known,
    }
}

fn clean(column: Value, spaces: bool, accents: bool, case: Option<&str>) -> Value {
    json!({ "type": "clean", "columns": [column], "spaces": spaces, "accents": accents, "case": case })
}

fn fill(project: &Value) -> Value {
    json!({ "type": "fill", "columns": [id(project, "Region")] })
}

fn filter(keep: bool, condition: Value) -> Value {
    json!({ "type": "filter", "keep": keep, "any": false, "conditions": [condition] })
}

fn one_of(project: &Value, column: &str, value: &str) -> Value {
    json!({ "type": "oneOf", "column": id(project, column), "values": [value] })
}

fn replace(project: &Value, from: &str, to: &str) -> Value {
    json!({
        "type": "replace", "column": id(project, "City"),
        "pairs": [{ "from": from, "stored": null, "to": to }],
    })
}

fn join(project: &Value, columns: [&str; 2], between: &str, name: &str) -> Value {
    let columns = columns.map(|column| id(project, column));
    json!({ "type": "join", "columns": columns, "between": between, "name": name })
}

fn one_per_city(project: &Value) -> Value {
    json!({
        "type": "duplicates", "all": false, "columns": [id(project, "City")], "keep": { "type": "first" },
    })
}

fn by_city(project: &Value, what: &str, column: Value, name: &str) -> Value {
    json!({
        "type": "group", "columns": [id(project, "City")],
        "figures": [{ "what": what, "column": column, "name": name }],
    })
}

const ORDERS: [&str; 4] = ["P-0001", "P-0002", "P-0003", "P-0004"];

const ENGLISH: [Request; 15] = [
    request(
        "Fill the empty regions with the value above",
        |project| json!([fill(project)]),
        Known::Texts("Region", &["North", "North", "South", "South"]),
    ),
    request(
        "Remove the price column",
        |project| json!([{ "type": "remove", "columns": [id(project, "Price")] }]),
        Known::Gone("Price"),
    ),
    request(
        "Clean the extra spaces in the names of the people",
        |project| json!([clean(id(project, "Person"), true, false, None)]),
        Known::Texts("Person", &["Ana Ruiz", "Luis Mora Paz", "Eva Sanz", "Olga"]),
    ),
    request(
        "Make every city start with a capital letter",
        |project| json!([clean(id(project, "City"), false, false, Some("words"))]),
        Known::Texts("City", &["Lima", "Lima", "Cusco", "Cusco"]),
    ),
    request(
        "Copy the order column as Reference",
        |project| json!([{ "type": "copy", "column": id(project, "Order"), "name": "Reference" }]),
        Known::Texts("Reference", &ORDERS),
    ),
    request(
        "Join the order and the city with a dash in a column Label",
        |project| json!([join(project, ["Order", "City"], "dash", "Label")]),
        Known::Texts(
            "Label",
            &["P-0001-Lima", "P-0002-lima", "P-0003-Cusco", "P-0004-Cusco"],
        ),
    ),
    request(
        "Clean the person and split it at the first space into First and Rest",
        |project| {
            let person = id(project, "Person");
            json!([
                clean(person.clone(), true, false, None),
                { "type": "cut", "column": person, "at": "space", "from": "start", "names": ["First", "Rest"] },
            ])
        },
        Known::Texts("First", &["Ana", "Luis", "Eva", "Olga"]),
    ),
    request(
        "Replace Cusco with Cuzco in the city",
        |project| json!([replace(project, "Cusco", "Cuzco")]),
        Known::Texts("City", &["Lima", "lima", "Cuzco", "Cuzco"]),
    ),
    request(
        "Keep only the rows where the city is Cusco",
        |project| json!([filter(true, one_of(project, "City", "Cusco"))]),
        Known::Texts("Order", &["P-0003", "P-0004"]),
    ),
    request(
        "Remove the rows of the region South",
        |project| json!([filter(false, one_of(project, "Region", "South"))]),
        Known::Texts("Order", &["P-0001", "P-0002", "P-0004"]),
    ),
    request(
        "Keep the orders whose person contains Sanz",
        |project| {
            let condition =
                json!({ "type": "contains", "column": id(project, "Person"), "text": "Sanz" });
            json!([filter(true, condition)])
        },
        Known::Texts("Order", &["P-0003"]),
    ),
    request(
        "Remove duplicates by city and keep the first one",
        |project| json!([one_per_city(project)]),
        Known::Texts("Order", &["P-0001", "P-0002", "P-0003"]),
    ),
    request(
        "Count the orders of each city in a column Orders",
        |project| json!([by_city(project, "count", Value::Null, "Orders")]),
        Known::Mixed("Orders", &["1", "1", "2"]),
    ),
    request(
        "Fill the regions and then keep only North",
        |project| {
            json!([
                fill(project),
                filter(true, one_of(project, "Region", "North"))
            ])
        },
        Known::Texts("Order", &["P-0001", "P-0002"]),
    ),
    request(
        "Turn the columns city and region into rows, with a label Kind and a value Text",
        |project| {
            json!([{
                "type": "unpivot", "columns": [id(project, "City"), id(project, "Region")],
                "label": "Kind", "value": "Text", "leaveOut": true,
            }])
        },
        Known::Mixed(
            "Text",
            &["Cusco", "Cusco", "Lima", "North", "South", "lima"],
        ),
    ),
];

const SPANISH: [Request; 15] = [
    request(
        "Rellena las regiones vacías con el valor de arriba",
        |project| json!([fill(project)]),
        Known::Texts("Region", &["North", "North", "South", "South"]),
    ),
    request(
        "Quita la columna de la ciudad",
        |project| json!([{ "type": "remove", "columns": [id(project, "City")] }]),
        Known::Gone("City"),
    ),
    request(
        "Pon las ciudades en mayúsculas",
        |project| json!([clean(id(project, "City"), false, false, Some("upper"))]),
        Known::Texts("City", &["LIMA", "LIMA", "CUSCO", "CUSCO"]),
    ),
    request(
        "Pon la región en minúsculas",
        |project| json!([clean(id(project, "Region"), false, false, Some("lower"))]),
        Known::Texts("Region", &["north", "-", "south", "-"]),
    ),
    request(
        "Copia la ciudad en una columna nueva llamada Lugar",
        |project| json!([{ "type": "copy", "column": id(project, "City"), "name": "Lugar" }]),
        Known::Texts("Lugar", &["Lima", "lima", "Cusco", "Cusco"]),
    ),
    request(
        "Une el pedido y la ciudad con un espacio en una columna Etiqueta",
        |project| json!([join(project, ["Order", "City"], "space", "Etiqueta")]),
        Known::Texts(
            "Etiqueta",
            &["P-0001 Lima", "P-0002 lima", "P-0003 Cusco", "P-0004 Cusco"],
        ),
    ),
    request(
        "Separa el pedido por el guion en Letra y Numero",
        |project| {
            json!([{
                "type": "cut", "column": id(project, "Order"), "at": "dash", "from": "start",
                "names": ["Letra", "Numero"],
            }])
        },
        Known::Texts("Numero", &["0001", "0002", "0003", "0004"]),
    ),
    request(
        "Cambia lima por Lima en la ciudad",
        |project| json!([replace(project, "lima", "Lima")]),
        Known::Texts("City", &["Lima", "Lima", "Cusco", "Cusco"]),
    ),
    request(
        "Quita las filas donde la región está vacía",
        |project| {
            json!([filter(
                false,
                json!({ "type": "empty", "column": id(project, "Region") })
            )])
        },
        Known::Texts("Order", &["P-0001", "P-0003"]),
    ),
    request(
        "Deja solo las filas que tienen región",
        |project| {
            json!([filter(
                true,
                json!({ "type": "notEmpty", "column": id(project, "Region") })
            )])
        },
        Known::Texts("Order", &["P-0001", "P-0003"]),
    ),
    request(
        "Quédate con los pedidos con un precio de al menos 3",
        |project| {
            let condition =
                json!({ "type": "atLeast", "column": id(project, "Price"), "limit": "3" });
            json!([filter(true, condition)])
        },
        Known::Texts("Order", &["P-0003", "P-0004"]),
    ),
    request(
        "Pon las ciudades con mayúscula inicial y deja una fila por ciudad, la primera",
        |project| {
            json!([
                clean(id(project, "City"), false, false, Some("words")),
                one_per_city(project)
            ])
        },
        Known::Texts("Order", &["P-0001", "P-0003"]),
    ),
    request(
        "Pon las ciudades con mayúscula inicial y cuenta los pedidos por ciudad en una columna Pedidos",
        |project| {
            json!([
                clean(id(project, "City"), false, false, Some("words")),
                by_city(project, "count", Value::Null, "Pedidos"),
            ])
        },
        Known::Mixed("Pedidos", &["2", "2"]),
    ),
    request(
        "Rellena la región y quita las filas del south",
        |project| {
            json!([
                fill(project),
                filter(false, one_of(project, "Region", "South"))
            ])
        },
        Known::Texts("Order", &["P-0001", "P-0002"]),
    ),
    request(
        "Quita los espacios de más en la persona, sin acentos y en mayúsculas",
        |project| json!([clean(id(project, "Person"), true, true, Some("upper"))]),
        Known::Texts("Person", &["ANA RUIZ", "LUIS MORA PAZ", "EVA SANZ", "OLGA"]),
    ),
];

/// Reads the invented answer of a request, accepts each proposed step as a person does, and compares the table.
fn gives_the_known_result(request: &Request) {
    let home = tempfile::tempdir().unwrap();
    let (app, mut project) = people(home.path());
    let words = request.words;
    let wanted = (request.steps)(&project);
    let input = json!({
        "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
        "words": words, "answer": json!({ "steps": wanted }).to_string(),
    });
    let found = call(&app, "read_helper_answer", input);
    assert_eq!(found["refused"], Value::Null, "{words}: {found}");
    let steps = found["steps"].as_array().unwrap();
    assert_eq!(steps.len(), wanted.as_array().unwrap().len(), "{words}");
    for step in steps {
        let ready = opened(&app, &project, words, step);
        assert_eq!(ready["refused"], Value::Null, "{words}: {ready}");
        let seen = tried(&app, &project, &Value::Null, &ready["step"]);
        project = accepted(&app, &seen);
    }

    let all = json!({ "type": "all" });
    match request.known {
        Known::Texts(column, known) => {
            assert_eq!(texts(&app, &project, &all, column), known, "{words}")
        }
        Known::Mixed(column, known) => {
            let mut found = texts(&app, &project, &all, column);
            found.sort();
            assert_eq!(found, known, "{words}");
        }
        Known::Gone(column) => {
            let columns = project["tables"][0]["columns"].as_array().unwrap();
            assert!(
                columns.iter().all(|found| found["name"] != column),
                "{words}"
            );
        }
    }
}

#[test]
fn fifteen_requests_in_english_give_the_known_result() {
    ENGLISH.iter().for_each(gives_the_known_result);
}

#[test]
fn fifteen_requests_in_spanish_give_the_known_result() {
    SPANISH.iter().for_each(gives_the_known_result);
}
