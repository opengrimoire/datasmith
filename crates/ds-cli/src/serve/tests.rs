//! Tests of the local API over real connections: a server on a free port, and requests written by hand.

use super::tokens::{self, Right};
use super::{serve, token};
use crate::job::Stop;
use crate::tests::{Folder, SALES};
use ds_recipe::copies::Language;
use ds_recipe::place::Place;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Stops the server also when the test fails, so that the test ends.
struct AtEnd<'a>(&'a Stop);

impl Drop for AtEnd<'_> {
    fn drop(&mut self) {
        self.0.now();
    }
}

/// A server that runs, and its two tokens.
struct Served {
    address: SocketAddr,
    reads: String,
    runs: String,
}

/// One request. The parts that a test does not name are the ones of a good request.
struct Asked<'a> {
    method: &'a str,
    target: &'a str,
    token: Option<&'a str>,
    host: Option<&'a str>,
    more: &'a [(&'a str, &'a str)],
    body: &'a [u8],
}

/// The answer: its status, its headers in small letters, and its body.
struct Got {
    status: u16,
    headers: String,
    body: Value,
}

impl Got {
    fn code(&self) -> (u16, &str) {
        (self.status, self.body["code"].as_str().unwrap_or_default())
    }
}

impl Served {
    fn send(&self, asked: &Asked<'_>) -> Got {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let host = asked
            .host
            .map_or_else(|| self.address.to_string(), str::to_owned);
        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n",
            asked.method, asked.target
        );
        if let Some(token) = asked.token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        for (name, value) in asked.more {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        if !asked.body.is_empty() {
            head.push_str(&format!("Content-Length: {}\r\n", asked.body.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        // The server can answer and close before it read a body that it refuses.
        let _ = stream.write_all(asked.body);
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answer = String::from_utf8(answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok());
        Got {
            status: status.unwrap_or_else(|| panic!("no answer: {head}")),
            headers: head.to_ascii_lowercase(),
            body: serde_json::from_str(body).unwrap_or(Value::Null),
        }
    }

    fn asked<'a>(&'a self, method: &'a str, target: &'a str) -> Asked<'a> {
        Asked {
            method,
            target,
            token: Some(&self.reads),
            host: None,
            more: &[],
            body: &[],
        }
    }

    fn get(&self, target: &str) -> Got {
        self.send(&self.asked("GET", target))
    }

    /// Waits until a run ended, and gives its report.
    fn ended(&self, id: &Value) -> Value {
        let start = Instant::now();
        loop {
            let got = self.get(&format!("/runs/{id}"));
            assert_eq!(got.status, 200, "{}", got.body);
            if got.body["state"] == "ended" {
                return got.body["report"].clone();
            }
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "the run did not end"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Serves the folder while `during` asks, and gives the exit code and what the server wrote.
fn served(folder: &Folder, during: impl FnOnce(&Served)) -> (u8, String) {
    let pipeline = folder.pipeline();
    let reads = tokens::create(&pipeline, Right::Read).unwrap();
    let runs = tokens::create(&pipeline, Right::Run).unwrap();
    let stop = Stop::default();
    let mut out = Vec::new();
    let (send, started) = channel();
    let code = std::thread::scope(|scope| {
        let place = folder.folder();
        let (stop, out) = (&stop, &mut out);
        let server = scope.spawn(move || {
            serve(&place, Some(0), stop, out, &move |address| {
                let _ = send.send(address);
            })
        });
        let end = AtEnd(stop);
        let Ok(address) = started.recv() else {
            drop(end);
            panic!("the server did not start, code {:?}", server.join());
        };
        during(&Served {
            address,
            reads,
            runs,
        });
        drop(end);
        server.join().unwrap()
    });
    (code, String::from_utf8(out).unwrap())
}

/// A folder whose database has the four sales.
fn saved() -> Folder {
    let folder = Folder::new(Language::En);
    let (code, text) = folder.datasmith(&["run"]);
    assert_eq!(code, 0, "{text}");
    folder
}

/// A folder whose source is a folder of files, with the file of the four sales in it.
fn with_inbox() -> Folder {
    let folder = Folder::with(Language::En, |home, recipe, private| {
        let inbox = home.path().join("inbox");
        std::fs::create_dir(&inbox).unwrap();
        std::fs::rename(home.path().join("ventas.csv"), inbox.join("ventas.csv")).unwrap();
        let file = ds_recipe::ids::ColumnId(recipe.next_id);
        recipe.next_id += 1;
        let source = &mut recipe.sources[0];
        source.folder = true;
        source.areas[0].file = Some(file);
        private.places.insert(source.id, Place::File(inbox));
    });
    let mut settings = std::fs::OpenOptions::new();
    settings.append(true);
    let mut settings = settings
        .open(folder.folder().join("settings.toml"))
        .unwrap();
    settings.write_all(b"\n[api]\nupload_mb = 1\n").unwrap();
    folder
}

fn sales(served: &Served) -> String {
    let tables = served.get("/tables");
    assert_eq!(tables.status, 200, "{}", tables.body);
    tables.body["tables"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_tables_and_their_rows_are_served_in_pages() {
    let folder = saved();
    let (code, text) = served(&folder, |served| {
        let tables = served.get("/tables");
        assert_eq!(tables.body["serves"], "original");
        let table = &tables.body["tables"][0];
        let names: Vec<&str> = table["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|column| column["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["folio", "cliente", "importe"]);
        assert_eq!(table["key"], serde_json::json!(["folio"]));
        assert_eq!(table["columns"][2]["type"], "decimal");
        assert!(tables.headers.contains("cache-control: no-store"));
        let name = sales(served);

        let all = served.get(&format!("/tables/{name}"));
        assert_eq!(
            (all.status, &all.body["total"], &all.body["page"]),
            (200, &serde_json::json!(4), &serde_json::json!(1))
        );
        // An exact number is a text, so that no digit is lost.
        assert_eq!(
            all.body["rows"][0],
            serde_json::json!({ "folio": "A-1", "cliente": "Ana", "importe": "1.50" })
        );

        let some = served.get(&format!(
            "/tables/{name}?cliente=Ana&importe.gt=2&order=-importe"
        ));
        assert_eq!(some.body["total"], 1, "{}", some.body);
        assert_eq!(some.body["rows"][0]["folio"], "A-4");

        let page = served.get(&format!("/tables/{name}?order=-importe&size=2&page=2"));
        let folios: Vec<&Value> = page.body["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| &row["folio"])
            .collect();
        assert_eq!(folios, ["A-2", "A-1"]);
        assert_eq!(page.body["total"], 4);

        let one = served.get(&format!("/tables/{name}/A-3"));
        assert_eq!(
            (one.status, &one.body["cliente"]),
            (200, &serde_json::json!("Eva"))
        );
        assert_eq!(
            served.get(&format!("/tables/{name}/A-9")).code(),
            (404, "no_row")
        );
        assert_eq!(
            served.get(&format!("/tables/{name}/A-1,2")).code(),
            (400, "bad_key")
        );

        let described = served.get("/openapi.json");
        assert_eq!(described.body["openapi"], "3.1.0");
        assert_eq!(served.get("/sql").code(), (404, "not_found"));
        assert_eq!(
            served
                .send(&served.asked("DELETE", &format!("/tables/{name}")))
                .code(),
            (405, "method")
        );
    });
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("the database of the project at http://127.0.0.1:"),
        "{text}"
    );
}

#[test]
fn a_request_without_a_token_of_the_folder_gets_nothing() {
    let folder = saved();
    served(&folder, |served| {
        for target in ["/tables", "/openapi.json", "/runs/1", "/nothing"] {
            let none = served.send(&Asked {
                token: None,
                ..served.asked("GET", target)
            });
            assert_eq!(none.code(), (401, "no_token"), "{target}");
            assert!(none.headers.contains("www-authenticate: bearer"));
            let wrong = served.send(&Asked {
                token: Some("ds_0000000000000000000000000000000000000000000000000000000000000000"),
                ..served.asked("GET", target)
            });
            assert_eq!(wrong.code(), (401, "wrong_token"), "{target}");
            assert!(!wrong.body.to_string().contains("Folio"));
        }
        let basic = served.send(&Asked {
            token: None,
            more: &[("Authorization", "Basic dXNlcjpwYXNz")],
            ..served.asked("GET", "/tables")
        });
        assert_eq!(basic.code(), (401, "no_token"));
        // The hash of a token is not a token.
        let kept =
            std::fs::read_to_string(folder.folder().join("state").join("tokens.json")).unwrap();
        assert!(!kept.contains(&served.reads) && !kept.contains(&served.runs));
        let hash = kept.split('"').find(|part| part.len() == 64).unwrap();
        let with_hash = served.send(&Asked {
            token: Some(hash),
            ..served.asked("GET", "/tables")
        });
        assert_eq!(with_hash.code(), (401, "wrong_token"));
    });
}

#[test]
fn a_token_that_only_reads_cannot_start_a_run() {
    let folder = saved();
    served(&folder, |served| {
        let refused = served.send(&served.asked("POST", "/runs"));
        assert_eq!(refused.code(), (403, "no_right"));
        assert_eq!(served.get("/runs/1").code(), (404, "no_run"));
        // The token that runs can also read.
        let reads = served.send(&Asked {
            token: Some(&served.runs),
            ..served.asked("GET", "/tables")
        });
        assert_eq!(reads.status, 200);
    });
}

#[test]
fn a_request_that_names_another_host_is_refused() {
    let folder = saved();
    served(&folder, |served| {
        let port = served.address.port();
        for other in [
            "evil.example",
            &format!("evil.example:{port}"),
            "127.0.0.1",
            &format!("127.0.0.1:{}", port.wrapping_add(1)),
            "",
        ] {
            let got = served.send(&Asked {
                host: Some(other),
                ..served.asked("GET", "/tables")
            });
            assert_eq!(got.code(), (403, "wrong_host"), "{other}");
        }
        for good in [
            format!("localhost:{port}"),
            format!("LOCALHOST:{port}"),
            format!("[::1]:{port}"),
        ] {
            let got = served.send(&Asked {
                host: Some(&good),
                ..served.asked("GET", "/tables")
            });
            assert_eq!(got.status, 200, "{good}");
        }
    });
}

#[test]
fn a_web_page_of_another_origin_is_refused() {
    let folder = saved();
    served(&folder, |served| {
        for origin in [
            "https://evil.example",
            "null",
            &format!("http://{}", served.address),
        ] {
            let got = served.send(&Asked {
                more: &[("Origin", origin)],
                ..served.asked("GET", "/tables")
            });
            assert_eq!(got.code(), (403, "other_origin"), "{origin}");
            assert!(!got.headers.contains("access-control"), "{}", got.headers);
        }
        // What a browser asks before it sends a token.
        let before = served.send(&Asked {
            token: None,
            more: &[
                ("Origin", "https://evil.example"),
                ("Access-Control-Request-Method", "GET"),
                ("Access-Control-Request-Headers", "authorization"),
            ],
            ..served.asked("OPTIONS", "/tables")
        });
        assert_eq!(before.code(), (403, "other_origin"));
        assert!(
            !before.headers.contains("access-control"),
            "{}",
            before.headers
        );
        let good = served.get("/tables");
        assert!(!good.headers.contains("access-control"), "{}", good.headers);
    });
}

#[test]
fn a_table_or_a_column_that_does_not_exist_is_refused_without_its_name() {
    let folder = saved();
    served(&folder, |served| {
        let name = sales(served);
        for table in [
            "sqlite_master",
            "datasmith_tables",
            "Nothing42",
            "main.sqlite_master",
        ] {
            let got = served.get(&format!("/tables/{table}"));
            assert_eq!(got.code(), (404, "no_table"), "{table}");
            assert!(!got.body.to_string().contains(table));
            assert_eq!(
                served.get(&format!("/tables/{table}/1")).code(),
                (404, "no_table")
            );
        }
        for query in [
            "Secret77=1",
            "Secret77.gt=1",
            "order=Secret77",
            "rowid=1",
            "order=-rowid",
        ] {
            let got = served.get(&format!("/tables/{name}?{query}"));
            assert_eq!(got.code(), (400, "no_column"), "{query}");
            assert!(!got.body.to_string().contains("Secret77"));
        }
        assert_eq!(
            served
                .get(&format!("/tables/{name}?cliente.like=A%25"))
                .code(),
            (400, "bad_filter")
        );
        let unfit = served.get(&format!("/tables/{name}?importe=Value88"));
        assert_eq!(unfit.code(), (400, "bad_value"));
        assert!(!unfit.body.to_string().contains("Value88"));
    });
}

#[test]
fn a_filter_with_sql_inside_is_only_a_value() {
    let folder = saved();
    served(&folder, |served| {
        let name = sales(served);
        let total = |query: &str| {
            let got = served.get(&format!("/tables/{name}?{query}"));
            assert_eq!(got.status, 200, "{query}: {}", got.body);
            got.body["total"].as_u64().unwrap()
        };
        // Ana' OR '1'='1
        assert_eq!(total("cliente=Ana%27%20OR%20%271%27%3D%271"), 0);
        // x'; DROP TABLE the table; --
        assert_eq!(
            total(&format!(
                "cliente=x%27%3B%20DROP%20TABLE%20%22{name}%22%3B%20--"
            )),
            0
        );
        assert_eq!(total("cliente.contains=%27%20OR%201%3D1%20--"), 0);
        assert_eq!(total("folio.ne=%22%20OR%20%22%22%3D%22"), 4);
        let ordered = served.get(&format!("/tables/{name}?order=folio%3B%20DROP%20TABLE%20x"));
        assert_eq!(ordered.code(), (400, "no_column"));
        let number = served.get(&format!("/tables/{name}?importe=1%20OR%201%3D1"));
        assert_eq!(number.code(), (400, "bad_value"));
        let key = served.get(&format!("/tables/{name}/A-1%27%20OR%20%271%27%3D%271"));
        assert_eq!(key.code(), (404, "no_row"));
        assert_eq!(total(""), 4);
    });
}

#[test]
fn a_page_that_is_too_large_or_too_far_is_refused() {
    let folder = saved();
    served(&folder, |served| {
        let name = sales(served);
        let why = |query: &str| {
            let got = served.get(&format!("/tables/{name}?{query}"));
            (
                got.status,
                got.body["code"].as_str().unwrap_or_default().to_owned(),
            )
        };
        assert_eq!(why("size=1001"), (400, "bad_page".to_owned()));
        assert_eq!(why("size=0"), (400, "bad_page".to_owned()));
        assert_eq!(why("page=0"), (400, "bad_page".to_owned()));
        assert_eq!(why("page=-1"), (400, "bad_page".to_owned()));
        assert_eq!(why("page=10002"), (400, "too_far".to_owned()));
        assert_eq!(why("size=1000&page=1002"), (400, "too_far".to_owned()));
        assert_eq!(
            why("page=99999999999999999999"),
            (400, "bad_page".to_owned())
        );
        // The last page that can be asked has no rows here, and it is an answer.
        let last = served.get(&format!("/tables/{name}?size=1000&page=1001"));
        assert_eq!(
            (last.status, last.body["rows"].as_array().map(Vec::len)),
            (200, Some(0))
        );
    });
}

#[test]
fn a_run_of_the_api_reads_a_file_that_a_program_sends() {
    let folder = with_inbox();
    let inbox = folder.home.path().join("inbox");
    let (code, text) = served(&folder, |served| {
        assert_eq!(served.get("/tables").code(), (503, "not_saved"));
        let post = |target: &'static str, body: &'static [u8]| Asked {
            token: Some(&served.runs),
            body,
            ..served.asked("POST", target)
        };
        // A run of the files that are there.
        let first = served.send(&post("/runs", b""));
        assert_eq!(first.status, 202, "{}", first.body);
        let report = served.ended(&first.body["id"]);
        assert_eq!(report["exit"], 0, "{report}");
        let name = sales(served);
        assert_eq!(served.get(&format!("/tables/{name}")).body["total"], 4);

        // A new file, and the run that reads it.
        let more = b"Folio;Cliente;Importe\nB-1;Luz;9,00\nB-2;Eva;1,25\n";
        let second = served.send(&post("/runs?name=abril.csv", more));
        assert_eq!(second.status, 202, "{}", second.body);
        let report = served.ended(&second.body["id"]);
        assert_eq!(report["exit"], 0, "{report}");
        assert_eq!(std::fs::read(inbox.join("abril.csv")).unwrap(), more);
        assert_eq!(served.get(&format!("/tables/{name}")).body["total"], 6);

        // What cannot be a file of the folder.
        assert_eq!(
            served.send(&post("/runs?name=abril.csv", more)).code(),
            (409, "exists")
        );
        assert_eq!(served.send(&post("/runs", more)).code(), (400, "bad_name"));
        for bad in [
            "..%2Fout.csv",
            "%2Ftmp%2Fout.csv",
            "out.exe",
            ".out.csv",
            "a%5Cb.csv",
            "recipe.datasmith.json",
        ] {
            let got = served.send(&Asked {
                token: Some(&served.runs),
                body: more,
                ..served.asked("POST", &format!("/runs?name={bad}"))
            });
            assert_eq!(got.code(), (400, "bad_name"), "{bad}");
        }
        let other = served.send(&post("/runs?name=mayo.csv&source=Nothing", more));
        assert_eq!(other.code(), (400, "no_source"));
        let form = served.send(&Asked {
            more: &[("Content-Type", "multipart/form-data; boundary=x")],
            ..post("/runs?name=mayo.csv", more)
        });
        assert_eq!(form.code(), (415, "form"));
        // A refused request starts no run, so the next one can start.
        assert_eq!(served.get("/runs/3").code(), (404, "no_run"));
    });
    assert_eq!(code, 0, "{text}");
    let names: Vec<String> = std::fs::read_dir(&inbox)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(SALES.starts_with("Folio"));
}

#[test]
fn a_sent_file_over_the_limit_is_refused_and_nothing_stays() {
    let folder = with_inbox();
    let inbox = folder.home.path().join("inbox");
    served(&folder, |served| {
        let large = vec![b'a'; 1024 * 1024 + 1];
        // The request says its size.
        let said = served.send(&Asked {
            token: Some(&served.runs),
            body: &large,
            ..served.asked("POST", "/runs?name=large.csv")
        });
        assert_eq!(said.code(), (413, "too_large"));
        // The request does not say its size, and sends the file in pieces.
        let mut stream = TcpStream::connect(served.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let head = format!(
            "POST /runs?name=pieces.csv HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\n\r\n",
            served.address, served.runs
        );
        stream.write_all(head.as_bytes()).unwrap();
        let piece = [b"10000\r\n".as_slice(), &large[..0x10000], b"\r\n"].concat();
        for _ in 0..17 {
            if stream.write_all(&piece).is_err() {
                break;
            }
        }
        let _ = stream.write_all(b"0\r\n\r\n");
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
        // No run is working, and the folder has only the file that was there.
        let empty = served.send(&Asked {
            token: Some(&served.runs),
            ..served.asked("POST", "/runs")
        });
        assert_eq!(empty.status, 202, "{}", empty.body);
        served.ended(&empty.body["id"]);
    });
    let names: Vec<_> = std::fs::read_dir(&inbox)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["ventas.csv"]);
}

#[test]
fn the_server_does_not_start_without_a_token() {
    let folder = saved();
    let mut out = Vec::new();
    let code = serve(
        &folder.folder(),
        Some(0),
        &Stop::default(),
        &mut out,
        &|_| {},
    );
    let text = String::from_utf8(out).unwrap();
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("datasmith token read"), "{text}");
}

#[test]
fn a_token_is_shown_one_time_and_all_tokens_can_be_removed() {
    let folder = saved();
    let place = folder.folder();
    let mut out = Vec::new();
    assert_eq!(token(&place, Some("read"), false, &mut out), 0);
    let text = String::from_utf8(out).unwrap();
    let made = text.lines().next().unwrap();
    assert!(made.starts_with("ds_") && made.len() == 67, "{text}");
    let pipeline = folder.pipeline();
    assert_eq!(
        tokens::right_of(&pipeline, made).unwrap(),
        Some(Right::Read)
    );
    assert_eq!(tokens::right_of(&pipeline, &made[..66]).unwrap(), None);
    let (code, json) = folder.json(&["token", "run"]);
    let runs = json["token"].as_str().unwrap();
    assert_eq!((code, &json["right"]), (0, &serde_json::json!("run")));
    assert_eq!(tokens::right_of(&pipeline, runs).unwrap(), Some(Right::Run));
    assert_ne!(runs, made);
    let (code, text) = folder.datasmith(&["token"]);
    assert!(
        code == 1 && text.contains("datasmith token remove"),
        "{text}"
    );
    let (code, text) = folder.datasmith(&["token", "remove"]);
    assert!(code == 0 && text.contains("2"), "{text}");
    assert_eq!(tokens::right_of(&pipeline, made).unwrap(), None);
    assert_eq!(tokens::count(&pipeline).unwrap(), 0);
}

#[test]
fn the_server_does_not_start_when_the_settings_name_something_that_is_not_there() {
    let folder = saved();
    tokens::create(&folder.pipeline(), Right::Read).unwrap();
    let mut settings = std::fs::OpenOptions::new();
    settings.append(true);
    let mut settings = settings
        .open(folder.folder().join("settings.toml"))
        .unwrap();
    settings
        .write_all(b"\n[api]\nserves = \"Copy 77\"\n")
        .unwrap();
    drop(settings);
    let mut out = Vec::new();
    let code = serve(
        &folder.folder(),
        Some(0),
        &Stop::default(),
        &mut out,
        &|_| {},
    );
    let text = String::from_utf8(out).unwrap();
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("not the name of exactly one protected copy"),
        "{text}"
    );
    assert!(!text.contains("Copy 77"), "{text}");
}
