//! The description of the API for programs, in the form of OpenAPI 3.1. It is the same for every project: the
//! names of the tables and columns of one project come from `GET /tables`.

use super::ask::{MOST_SIZE, MOST_SKIP, USUAL_SIZE};
use super::problem::Problem;
use serde_json::{Value, json};

fn problems(problems: &[Problem]) -> Value {
    let mut answers = serde_json::Map::new();
    for problem in problems {
        let status = problem.status().to_string();
        let codes: Vec<&str> = problems
            .iter()
            .filter(|other| other.status() == problem.status())
            .map(|other| other.code())
            .collect();
        let answer = json!({
            "description": format!("Refused. Codes: {}.", codes.join(", ")),
            "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Problem" } } },
        });
        answers.insert(status, answer);
    }
    Value::Object(answers)
}

fn answers(good: &str, description: &str, schema: &str, more: &[Problem]) -> Value {
    let mut all = vec![
        Problem::NoToken,
        Problem::WrongToken,
        Problem::NoRight,
        Problem::WrongHost,
        Problem::OtherOrigin,
    ];
    all.extend(more);
    let mut answers = problems(&all);
    if let Some(answers) = answers.as_object_mut() {
        let content = json!({ "application/json": { "schema": { "$ref": format!("#/components/schemas/{schema}") } } });
        answers.insert(
            good.to_owned(),
            json!({ "description": description, "content": content }),
        );
    }
    answers
}

fn in_path(name: &str, description: &str) -> Value {
    json!({ "name": name, "in": "path", "required": true, "description": description, "schema": { "type": "string" } })
}

fn in_query(name: &str, description: &str, schema: &Value) -> Value {
    json!({ "name": name, "in": "query", "required": false, "description": description, "schema": schema })
}

fn paths() -> Value {
    let table = in_path("table", "The name of a table, as GET /tables gives it.");
    let text = json!({ "type": "string" });
    let read = [Problem::NotSaved, Problem::Unavailable];
    let rows = [
        Problem::NoTable,
        Problem::NoColumn,
        Problem::BadFilter,
        Problem::BadValue,
        Problem::NoOrder,
        Problem::BadPage,
        Problem::TooFar,
        Problem::NotSaved,
        Problem::Unavailable,
    ];
    let row = [
        Problem::NoTable,
        Problem::NoKey,
        Problem::BadKey,
        Problem::NoRow,
        Problem::NotSaved,
        Problem::Unavailable,
    ];
    let start = [
        Problem::Working,
        Problem::TooLarge,
        Problem::BadName,
        Problem::Exists,
        Problem::NoSource,
        Problem::Form,
    ];
    let conditions = "Conditions on columns are more parameters: `column=value`, or `column.ne`, `column.gt`, \
        `column.gte`, `column.lt`, `column.lte`, `column.contains` (texts only) and `column.empty=true|false`. \
        A column with the name of a parameter is asked with `.eq`. All conditions must be true.";
    json!({
        "/tables": { "get": {
            "summary": "What is served, and its tables with their columns and keys.",
            "responses": answers("200", "The tables.", "Tables", &read),
        } },
        "/tables/{table}": { "get": {
            "summary": "Rows of a table, in pages.",
            "description": conditions,
            "parameters": [
                table,
                in_query("order", "Columns, with a comma between them. A minus before a name turns its order. Rows without a value are the last ones. The key always ends the order.", &text),
                in_query("page", &format!("The page, from 1. At most {MOST_SKIP} rows can be before it."), &json!({ "type": "integer", "minimum": 1, "default": 1 })),
                in_query("size", "The rows of a page.", &json!({ "type": "integer", "minimum": 1, "maximum": MOST_SIZE, "default": USUAL_SIZE })),
                { "name": "conditions", "in": "query", "required": false, "style": "form", "explode": true,
                  "description": conditions, "schema": { "type": "object", "additionalProperties": { "type": "string" } } },
            ],
            "responses": answers("200", "One page.", "Page", &rows),
        } },
        "/tables/{table}/{key}": { "get": {
            "summary": "One row, by its key.",
            "parameters": [
                table,
                in_path("key", "The value of the key. A key of several columns has a comma between its parts, and a comma inside a value is written %2C."),
            ],
            "responses": answers("200", "The row.", "Row", &row),
        } },
        "/runs": { "post": {
            "summary": "Starts a run of the project. The token needs the right to run.",
            "description": "Without a body, the run reads the sources of the settings. With a body, the body is a new file for a folder of the project: it is saved there under `name`, and then the run starts. A request cannot name a path or a recipe.",
            "parameters": [
                in_query("name", "The name of the sent file, with its ending. Needed with a body.", &text),
                in_query("source", "The name or the identifier of the source that takes the file, when the project has several folders.", &text),
            ],
            "requestBody": { "required": false, "content": { "application/octet-stream": { "schema": { "type": "string", "format": "binary" } } } },
            "responses": answers("202", "The run started.", "Run", &start),
        } },
        "/runs/{id}": { "get": {
            "summary": "How a run goes, and its report when it ended.",
            "parameters": [in_path("id", "The number of the run.")],
            "responses": answers("200", "The run.", "Run", &[Problem::NoRun]),
        } },
        "/openapi.json": { "get": {
            "summary": "This description.",
            "responses": answers("200", "The description.", "Description", &[]),
        } },
    })
}

fn schemas() -> Value {
    let codes: Vec<&str> = Problem::ALL.iter().map(|problem| problem.code()).collect();
    let row = json!({
        "type": "object",
        "description": "One row: a value for each column name. Whole numbers and booleans are JSON numbers and booleans. Every other kind is a string, also exact numbers, so that no digit is lost. A value that is not there is null.",
        "additionalProperties": { "type": ["string", "integer", "boolean", "null"] },
    });
    json!({
        "Problem": { "type": "object", "required": ["code", "message"], "properties": {
            "code": { "type": "string", "enum": codes },
            "message": { "type": "string", "description": "A sentence for a person, in the language of the folder. It never has a value of the data." },
        } },
        "Column": { "type": "object", "required": ["name", "type", "required"], "properties": {
            "name": { "type": "string" },
            "type": { "type": "string", "enum": ["text", "integer", "decimal", "date", "datetime", "time", "boolean"] },
            "decimals": { "type": "integer", "description": "The digits after the point of a decimal." },
            "required": { "type": "boolean", "description": "True when every row has a value." },
        } },
        "Table": { "type": "object", "required": ["name", "columns", "key"], "properties": {
            "name": { "type": "string" },
            "columns": { "type": "array", "items": { "$ref": "#/components/schemas/Column" } },
            "key": { "type": "array", "items": { "type": "string" }, "description": "The columns of the key, in the order of the address of one row." },
        } },
        "Tables": { "type": "object", "required": ["serves", "tables"], "properties": {
            "serves": { "type": "string", "enum": ["original", "protected copy"] },
            "name": { "type": "string", "description": "The name of the protected copy." },
            "tables": { "type": "array", "items": { "$ref": "#/components/schemas/Table" } },
        } },
        "Row": row,
        "Page": { "type": "object", "required": ["table", "page", "size", "total", "rows"], "properties": {
            "table": { "type": "string" },
            "page": { "type": "integer" },
            "size": { "type": "integer" },
            "total": { "type": "integer", "description": "The rows that fit the conditions, on all pages." },
            "rows": { "type": "array", "items": { "$ref": "#/components/schemas/Row" } },
        } },
        "Run": { "type": "object", "required": ["id", "state"], "properties": {
            "id": { "type": "integer" },
            "state": { "type": "string", "enum": ["working", "ended"] },
            "report": { "type": "object", "description": "What `datasmith run --json` prints. Exit 0 is done, 1 failed, 2 needs a person, 3 was stopped by a rule of a protected copy." },
        } },
        "Description": { "type": "object" },
    })
}

/// The description.
#[must_use]
pub fn document() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Datasmith local API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Reads the tables of one destination of a pipeline folder and starts its runs. Data can only be read, and there is no SQL. The API has no TLS: for other computers, put a proxy with TLS in front of it.",
        },
        "security": [{ "token": [] }],
        "paths": paths(),
        "components": {
            "securitySchemes": { "token": { "type": "http", "scheme": "bearer", "description": "A token of `datasmith token read` or `datasmith token run`." } },
            "schemas": schemas(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve::ask::ROUTES;

    #[test]
    fn the_description_has_exactly_the_addresses_of_the_api() {
        let document = document();
        let paths = document["paths"].as_object().unwrap();
        let mut described = Vec::new();
        for (path, methods) in paths {
            for method in methods.as_object().unwrap().keys() {
                described.push((method.as_str(), path.as_str()));
            }
        }
        let mut routes = ROUTES.to_vec();
        routes.sort_unstable();
        described.sort_unstable();
        assert_eq!(described, routes);
    }

    #[test]
    fn every_reference_of_the_description_leads_to_a_schema() {
        let document = document();
        let text = document.to_string();
        let schemas = document["components"]["schemas"].as_object().unwrap();
        let mut count = 0;
        for part in text.split("#/components/schemas/").skip(1) {
            let name = part.split('"').next().unwrap();
            assert!(schemas.contains_key(name), "{name}");
            count += 1;
        }
        assert!(count > 10);
    }
}
