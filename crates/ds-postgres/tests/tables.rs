//! The tables of a project on a real server, next to the things of others.
#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use ds_output::compared::{Compared, Difference, Kind};
use ds_output::sqlite::Prints;
use ds_output::table::{Column, Reference, Table};
use ds_postgres::testing::Database;
use ds_postgres::{
    Aim, Before, Blocked, Home, Inside, Password, PostgresError, Purpose, Session, connect, never,
    was_saved,
};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::place::Server;
use ds_recipe::recipe::Blanks;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const PROJECT: &str = "d0000000000000001";
const MONEY: ColumnType = ColumnType::Decimal { scale: 2 };

type Row<'a> = Vec<Option<&'a str>>;

fn column(id: u32, name: &str, kind: ColumnType) -> Column {
    Column {
        id: ColumnId(id),
        name: name.to_owned(),
        title: name.to_owned(),
        comment: None,
        kind,
        digits: 0,
        required: false,
    }
}

fn table(id: u32, name: &str, columns: Vec<Column>, key: Vec<usize>) -> Table {
    Table {
        id: TableId(id),
        name: name.to_owned(),
        title: name.to_owned(),
        comment: None,
        columns,
        generated: None,
        key,
        references: Vec::new(),
    }
}

fn people() -> Table {
    let mut code = column(1, "code", ColumnType::Text);
    code.required = true;
    let name = column(2, "name", ColumnType::Text);
    let amount = column(3, "amount", MONEY);
    table(10, "people", vec![code, name, amount], vec![0])
}

/// Orders that refer to people.
fn orders() -> Table {
    let mut folio = column(4, "folio", ColumnType::Integer);
    folio.required = true;
    let columns = vec![folio, column(5, "person", ColumnType::Text)];
    let mut orders = table(11, "orders", columns, vec![0]);
    orders.references.push(Reference {
        columns: vec![1],
        table: "people".to_owned(),
        key: vec!["code".to_owned()],
        index: Some("orders_person".to_owned()),
    });
    orders
}

fn row<'a>(cells: &[&'a str]) -> Row<'a> {
    let cells = cells.iter();
    cells
        .map(|cell| Some(*cell).filter(|cell| !cell.is_empty()))
        .collect()
}

fn three() -> Vec<Row<'static>> {
    vec![
        row(&["A-1", "Ana", "10.50"]),
        row(&["A-2", "Bruno", ""]),
        row(&["A-3", "Carla", "7.00"]),
    ]
}

struct Shop {
    database: Database,
    server: Server,
    password: Password,
    home: Home,
}

impl Shop {
    fn new() -> Option<Self> {
        let database = Database::new()?;
        Some(Self {
            server: database.server.clone(),
            password: database.password.clone(),
            home: Home {
                schema: "public".to_owned(),
                project: PROJECT.to_owned(),
            },
            database,
        })
    }

    fn session(&self) -> Session {
        connect(&self.server, &self.password, Purpose::Destination, never()).unwrap()
    }

    fn before(&self) -> Before {
        Before::new(self.session(), self.home.clone()).unwrap()
    }

    /// Sends rows, and holds the tables.
    fn inside(&self, aim: Aim, tables: &[(Table, Vec<Row<'_>>)]) -> Result<Inside, PostgresError> {
        let mut staging = self.before().stage(aim)?;
        for (table, rows) in tables {
            let mut writer = staging.table(table)?;
            for (row, number) in rows.iter().zip(1..) {
                if table.generated.is_some() {
                    writer.numbered(number, row, None)?;
                } else {
                    writer.row(row, None)?;
                }
            }
            assert_eq!(writer.finish()?, rows.len() as u64);
        }
        staging.lock()
    }

    /// Replaces all rows, as a run does it.
    fn replace(&self, tables: &[(Table, Vec<Row<'_>>)]) -> Result<String, PostgresError> {
        let mut inside = self.inside(Aim::All, tables)?;
        if !inside.fits() {
            inside.make_again()?;
        }
        fill(&mut inside, Blanks::Empty)?;
        let after: Vec<u64> = tables.iter().map(|(_, rows)| rows.len() as u64).collect();
        let ready = inside.finish(&after)?;
        let mark = ready.mark().to_owned();
        ready.commit()?;
        Ok(mark)
    }

    fn people(&self) -> Vec<String> {
        let sql = "SELECT concat_ws('|', code, coalesce(name, '-'), coalesce(amount::text, '-')) \
                   FROM public.people ORDER BY code";
        self.database.texts(sql)
    }
}

/// Writes all rows, first the ones that others refer to.
fn fill(inside: &mut Inside, blanks: Blanks) -> Result<(), PostgresError> {
    let order = inside.order();
    for table in &order {
        inside.update(*table, blanks)?;
        inside.insert(*table)?;
    }
    for table in order.iter().rev() {
        inside.remove(*table)?;
    }
    Ok(())
}

#[test]
fn the_same_rows_again_change_nothing() {
    let Some(shop) = Shop::new() else { return };
    let mut order = orders();
    order.comment = Some("What people buy".to_owned());
    let tables = [
        (order, vec![row(&["1", "A-1"]), row(&["2", "A-3"])]),
        (people(), three()),
    ];
    assert_eq!(shop.before().mark(), None);
    let mark = shop.replace(&tables).unwrap();
    assert_eq!(
        shop.people(),
        ["A-1|Ana|10.50", "A-2|Bruno|-", "A-3|Carla|7.00"]
    );
    let constraints = "SELECT conrelid::regclass::text || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
                       WHERE contype IN ('p', 'f') AND convalidated AND conrelid::regclass::text IN ('public.orders', 'public.people') \
                       ORDER BY 1";
    assert_eq!(
        shop.database.texts(constraints),
        [
            "public.orders FOREIGN KEY (person) REFERENCES public.people(code)",
            "public.orders PRIMARY KEY (folio)",
            "public.people PRIMARY KEY (code)",
        ]
    );
    let comment = "SELECT obj_description('public.orders'::regclass, 'pg_class')";
    assert_eq!(shop.database.texts(comment), ["What people buy"]);
    let mut inside = shop.inside(Aim::All, &tables).unwrap();
    assert_eq!(inside.mark(), Some(mark.as_str()));
    assert!(inside.fits());
    let same = |rows| Compared {
        before: rows,
        rows,
        ..Compared::default()
    };
    assert_eq!(inside.compare(0).unwrap(), same(2));
    assert_eq!(inside.compare(1).unwrap(), same(3));
    inside.leave();
    assert_eq!(shop.before().mark(), Some(mark.as_str()));
    shop.replace(&tables).unwrap();
}

#[test]
fn a_change_by_hand_changes_the_mark() {
    let Some(shop) = Shop::new() else { return };
    let mark = shop.replace(&[(people(), three())]).unwrap();
    // Reading and cleaning change no row.
    shop.database.run("VACUUM (FREEZE, ANALYZE) public.people");
    assert_eq!(shop.before().mark(), Some(mark.as_str()));
    shop.database
        .run("UPDATE public.people SET name = name WHERE code = 'A-1'");
    assert_ne!(shop.before().mark(), Some(mark.as_str()));
}

#[test]
fn a_new_column_of_somebody_changes_the_mark() {
    let Some(shop) = Shop::new() else { return };
    let mark = shop.replace(&[(people(), three())]).unwrap();
    // An index of somebody stays, so it is no news.
    shop.database.run("CREATE INDEX ON public.people (name)");
    assert_eq!(shop.before().mark(), Some(mark.as_str()));
    shop.database
        .run("ALTER TABLE public.people ADD COLUMN notes text");
    assert_ne!(shop.before().mark(), Some(mark.as_str()));
}

#[test]
fn new_rows_come_to_the_ones_that_are_there() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    let rows = vec![
        row(&["A-1", "Ana", "12.00"]),
        row(&["A-3", "", "7.00"]),
        row(&["A-4", "Diego", "1.00"]),
    ];
    let mut inside = shop.inside(Aim::More, &[(people(), rows.clone())]).unwrap();
    let compared = Compared {
        before: 3,
        rows: 3,
        new: 1,
        others: 1,
        blanks: 1,
        changed: 2,
        unsaid: 0,
    };
    assert_eq!(inside.compare(0).unwrap(), compared);
    let difference = |code: &str, column, database: &str, files: Option<&str>| Difference {
        key: vec![(ColumnId(1), code.to_owned())],
        column: ColumnId(column),
        database: Some(database.to_owned()),
        files: files.map(str::to_owned),
    };
    let blank = difference("A-3", 2, "Carla", None);
    assert_eq!(
        inside.differences(0, false, 3).unwrap(),
        [difference("A-1", 3, "10.50", Some("12.00")), blank.clone()]
    );
    assert_eq!(inside.differences(0, true, 3).unwrap(), [blank]);
    fill(&mut inside, Blanks::Keep).unwrap();
    inside.finish(&[4]).unwrap().commit().unwrap();
    let kept = [
        "A-1|Ana|12.00",
        "A-2|Bruno|-",
        "A-3|Carla|7.00",
        "A-4|Diego|1.00",
    ];
    assert_eq!(shop.people(), kept);
    let mut inside = shop.inside(Aim::More, &[(people(), rows)]).unwrap();
    fill(&mut inside, Blanks::Empty).unwrap();
    inside.finish(&[4]).unwrap().commit().unwrap();
    assert_eq!(shop.people()[2], "A-3|-|7.00");
}

#[test]
fn a_column_that_a_file_does_not_have_keeps_its_values() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    let mut staging = shop.before().stage(Aim::More).unwrap();
    let mut writer = staging.table(&people()).unwrap();
    writer
        .row(&row(&["A-1", "Anita", ""]), Some(",2,"))
        .unwrap();
    writer.finish().unwrap();
    let mut inside = staging.lock().unwrap();
    let compared = inside.compare(0).unwrap();
    assert_eq!((compared.blanks, compared.unsaid), (0, 1));
    fill(&mut inside, Blanks::Empty).unwrap();
    inside.finish(&[3]).unwrap().commit().unwrap();
    assert_eq!(shop.people()[0], "A-1|Anita|10.50");
}

#[test]
fn a_changed_table_is_made_again_with_its_rights_and_no_more() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    let reader = shop.database.person("p").user;
    shop.database.run(&format!(
        "GRANT SELECT ON public.people TO {reader} WITH GRANT OPTION; \
         GRANT UPDATE (name, amount) ON public.people TO {reader}; \
         ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON TABLES TO PUBLIC"
    ));
    let rights = "SELECT acl::text FROM (SELECT unnest(relacl) AS acl FROM pg_class WHERE oid = 'public.people'::regclass \
                  UNION ALL SELECT unnest(attacl) FROM pg_attribute WHERE attrelid = 'public.people'::regclass) AS a ORDER BY 1";
    let before = shop.database.texts(rights);
    // The name of the column changes, and another column goes away.
    let mut changed = people();
    changed.columns[1].name = "full name".to_owned();
    changed.columns.pop();
    changed.generated = Some("number".to_owned());
    changed.key.clear();
    let rows = vec![row(&["A-1", "Ana"])];
    shop.replace(&[(changed, rows)]).unwrap();
    let after = shop.database.texts(rights);
    assert_eq!(after.len(), before.len() - 1, "{before:?} {after:?}");
    assert!(
        after.iter().all(|right| before.contains(right)),
        "{before:?} {after:?}"
    );
    let names = "SELECT attname::text FROM pg_attribute WHERE attrelid = 'public.people'::regclass AND attnum > 0 \
                 AND attacl IS NOT NULL";
    assert_eq!(shop.database.texts(names), ["full name"]);
    // A table that was not there takes what the owner of the database wants.
    let owner = "SELECT count(*)::text FROM pg_class WHERE relnamespace = 'public'::regnamespace AND relkind = 'r'";
    assert_eq!(shop.database.texts(owner), ["2"]);
}

#[test]
fn things_of_others_are_named_and_never_go_away() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    shop.database.run(
        "CREATE VIEW public.names AS SELECT name FROM public.people; \
         CREATE TABLE public.\"Visits\" (person text REFERENCES public.people ON DELETE CASCADE); \
         CREATE INDEX by_name ON public.people (name); \
         CREATE POLICY own_rows ON public.people USING (true); \
         CREATE FUNCTION public.nothing() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END'; \
         CREATE TRIGGER watch BEFORE UPDATE ON public.people FOR EACH ROW EXECUTE FUNCTION public.nothing(); \
         ALTER TABLE public.people ADD CHECK (amount >= 0); \
         CREATE FUNCTION public.first(public.people) RETURNS text LANGUAGE sql AS 'SELECT $1.name'",
    );
    let mut inside = shop.inside(Aim::All, &[(people(), three())]).unwrap();
    assert!(inside.fits());
    let others = inside.others().unwrap();
    let found: Vec<_> = others
        .iter()
        .map(|other| (other.kind, other.name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (Kind::Table, "public.\"Visits\""),
            (Kind::View, "public.names"),
            (Kind::Index, "public.by_name"),
            (Kind::Trigger, "watch on public.people"),
            (Kind::Policy, "own_rows on public.people"),
            (Kind::Other, "people_amount_check on public.people"),
            (Kind::Other, "public.first(public.people)"),
        ]
    );
    assert_eq!(inside.make_again(), Err(PostgresError::Needed));
    inside.leave();
    // The rows can change without making the table again.
    shop.replace(&[(people(), vec![row(&["A-1", "Ana", "11.00"])])])
        .unwrap();
    assert_eq!(shop.people(), ["A-1|Ana|11.00"]);
}

#[test]
fn rows_that_others_need_block_the_change() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    shop.database.run(
        "CREATE TABLE public.visits (person text REFERENCES public.people ON DELETE CASCADE); \
         INSERT INTO public.visits VALUES ('A-1'), ('A-3'), ('A-3')",
    );
    let few = vec![row(&["A-1", "Ana", ""])];
    let mut inside = shop.inside(Aim::All, &[(people(), few.clone())]).unwrap();
    let blocked = |rows| Blocked {
        table: "public.visits".to_owned(),
        rows,
    };
    assert_eq!(inside.blocked().unwrap(), [blocked(Some(2))]);
    inside.leave();
    let mut inside = shop.inside(Aim::More, &[(people(), few)]).unwrap();
    assert_eq!(inside.blocked().unwrap(), []);
    inside.leave();
    let all = [(people(), three())];
    let mut inside = shop.inside(Aim::All, &all).unwrap();
    assert_eq!(inside.blocked().unwrap(), []);
    inside.leave();
    assert_eq!(
        shop.database
            .texts("SELECT person FROM public.visits")
            .len(),
        3
    );
}

#[test]
fn a_table_of_others_is_never_touched() {
    let Some(shop) = Shop::new() else { return };
    shop.database
        .run("CREATE VIEW public.people AS SELECT 1 AS one");
    let tables = [(people(), three())];
    let mut inside = shop.inside(Aim::All, &tables).unwrap();
    assert_eq!(inside.taken().unwrap().as_deref(), Some("people"));
    assert_eq!(inside.make_again(), Err(PostgresError::Changed));
    inside.leave();
    shop.database
        .run("DROP VIEW public.people; CREATE TABLE public.datasmith_tables (name text)");
    let mut inside = shop.inside(Aim::All, &tables).unwrap();
    assert_eq!(inside.taken().unwrap().as_deref(), Some("datasmith_tables"));
    inside.leave();
    shop.database.run("DROP TABLE public.datasmith_tables");
    shop.replace(&tables).unwrap();
    // Another project has the same table.
    let other = Shop {
        home: Home {
            schema: "public".to_owned(),
            project: "d0000000000000002".to_owned(),
        },
        ..shop
    };
    let mut inside = other.inside(Aim::All, &tables).unwrap();
    assert_eq!(inside.taken().unwrap().as_deref(), Some("people"));
    assert!(!inside.fits());
    inside.leave();
    assert_eq!(other.people().len(), 3);
}

#[test]
fn a_backup_that_came_back_is_known_again() {
    let Some(shop) = Shop::new() else { return };
    let mark = shop.replace(&[(people(), three())]).unwrap();
    let mut before = shop.before();
    let number = before.number();
    assert!(number.is_some());
    assert_eq!(before.highest("people", "nothing").unwrap(), 0);
    before.leave();
    shop.database.run(
        "ALTER TABLE public.people RENAME TO copy; CREATE TABLE public.people (LIKE public.copy INCLUDING ALL); \
         INSERT INTO public.people SELECT * FROM public.copy; DROP TABLE public.copy; \
         ALTER TABLE public.people RENAME CONSTRAINT people_pkey1 TO people_pkey",
    );
    let before = shop.before();
    assert_eq!(before.number(), number);
    assert_ne!(before.mark(), Some(mark.as_str()));
    before.leave();
    let mut inside = shop.inside(Aim::All, &[(people(), three())]).unwrap();
    assert!(inside.fits());
    assert_eq!(inside.taken().unwrap(), None);
    inside.leave();
    // A table with other columns is not the one of the project.
    shop.database
        .run("DROP TABLE public.people; CREATE TABLE public.people (code text)");
    let mut inside = shop.inside(Aim::All, &[(people(), three())]).unwrap();
    assert_eq!(inside.taken().unwrap().as_deref(), Some("people"));
    inside.leave();
}

#[test]
fn hostile_names_and_values_stay_the_same() {
    let Some(shop) = Shop::new() else { return };
    let name = "order\"; DROP TABLE public.people; --";
    let columns = vec![
        column(1, "select", ColumnType::Text),
        column(2, "a\\'b", ColumnType::Boolean),
        column(3, "día", ColumnType::Date),
        column(4, "at", ColumnType::DateTime),
        column(5, "time", ColumnType::Time),
        column(6, "$1", ColumnType::Decimal { scale: 18 }),
    ];
    let mut own = table(1, name, columns, vec![]);
    own.generated = Some("user".to_owned());
    own.comment = Some("it's \\ \"it\"".to_owned());
    let texts = [
        "\\N",
        "false",
        "2026-01-31",
        "2026-01-31T13:05:00",
        "13:05:00",
        "12345678901234567890.123456789012345678",
    ];
    let rows = vec![
        row(&texts),
        row(&["a\tb\r\n\\.\n'ñ", "true", "", "", "", ""]),
        vec![None; 6],
    ];
    shop.replace(&[(own.clone(), rows.clone())]).unwrap();
    let mut before = shop.before();
    let mut files = Prints::new(&own, &[]);
    let mut wanted = Vec::new();
    for (row, number) in rows.iter().zip(1..) {
        wanted.push((number, files.row(row).unwrap().to_vec()));
    }
    let mut found = Vec::new();
    let keep = |number, bytes: &[u8]| -> Result<(), PostgresError> {
        found.push((number, bytes.to_vec()));
        Ok(())
    };
    before.rows(&own, &[], keep).unwrap();
    assert_eq!(found, wanted);
    assert_eq!(before.highest(name, "user").unwrap(), 3);
    let mut kept = Vec::new();
    let is_there = before.keys(name, &[("select", ColumnType::Text)], |cells| {
        kept.push(cells[0].map(str::to_owned));
        Ok::<_, PostgresError>(())
    });
    assert!(is_there.unwrap());
    assert_eq!(kept.iter().flatten().count(), 2);
    assert!(kept.contains(&Some("a\tb\r\n\\.\n'ñ".to_owned())));
    let has = before.keys(name, &[("select", MONEY)], |_| Ok::<_, PostgresError>(()));
    assert!(!has.unwrap());
}

#[test]
fn a_text_with_a_zero_byte_names_its_column() {
    let Some(shop) = Shop::new() else { return };
    let rows = vec![row(&["A-1", "An\0a", ""])];
    let refused = shop.inside(Aim::All, &[(people(), rows)]).err();
    assert_eq!(refused, Some(PostgresError::Zero(ColumnId(2))));
}

#[test]
fn more_rows_than_one_part_arrive() {
    let Some(shop) = Shop::new() else { return };
    let long = "x".repeat(900);
    let codes: Vec<String> = (0..12_000).map(|code| format!("{code:05}")).collect();
    let rows: Vec<Row<'_>> = codes
        .iter()
        .map(|code| row(&[code, &long, "1.00"]))
        .collect();
    let mut own = people();
    own.generated = Some("number".to_owned());
    own.key.clear();
    shop.replace(&[(own.clone(), rows)]).unwrap();
    let mut next = 1;
    let see = |number, _: &[u8]| -> Result<(), PostgresError> {
        assert_eq!(number, next);
        next += 1;
        Ok(())
    };
    shop.before().rows(&own, &[], see).unwrap();
    assert_eq!(next, 12_001);
}

#[test]
fn two_runs_at_the_same_time_do_not_mix() {
    let Some(shop) = Shop::new() else { return };
    let tables = [(people(), three())];
    shop.replace(&tables).unwrap();
    let first = shop.inside(Aim::All, &tables).unwrap();
    assert_eq!(
        shop.inside(Aim::All, &tables).err(),
        Some(PostgresError::InUse)
    );
    first.leave();
    // Somebody changes a row between the first look and the lock.
    let mut staging = shop.before().stage(Aim::All).unwrap();
    staging.table(&people()).unwrap().finish().unwrap();
    shop.database
        .run("DELETE FROM public.people WHERE code = 'A-3'");
    assert_eq!(staging.lock().err(), Some(PostgresError::InUse));
    assert_eq!(shop.people().len(), 2);
}

#[test]
fn a_schema_that_is_missing_is_made_by_one_run_and_stays_out_when_it_fails() {
    let Some(mut shop) = Shop::new() else { return };
    shop.home.schema = "a \"new\" one".to_owned();
    let tables = [(people(), three())];
    let schemas = "SELECT nspname::text FROM pg_namespace WHERE nspname LIKE 'a %'";
    let first = shop.inside(Aim::All, &tables).unwrap();
    assert_eq!(
        shop.inside(Aim::All, &tables).err(),
        Some(PostgresError::InUse)
    );
    first.leave();
    assert!(shop.database.texts(schemas).is_empty());
    let mark = shop.replace(&tables).unwrap();
    assert_eq!(shop.database.texts(schemas), [shop.home.schema.as_str()]);
    assert_eq!(shop.before().mark(), Some(&*mark));
}

#[test]
fn a_user_who_does_not_own_the_tables_can_only_change_rows() {
    let Some(mut shop) = Shop::new() else { return };
    let tables = [(people(), three())];
    shop.replace(&tables).unwrap();
    let person = shop.database.person("p");
    let user = person.user.clone();
    shop.server = person;
    shop.password = Password::new("p".to_owned());
    let run = |sql: &str| shop.database.run(sql);
    run(&format!("GRANT USAGE, CREATE ON SCHEMA public TO {user}"));
    assert_eq!(
        Before::new(shop.session(), shop.home.clone()).err(),
        Some(PostgresError::Denied)
    );
    run(&format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {user}"
    ));
    shop.replace(&[(people(), vec![row(&["A-1", "Ana", ""])])])
        .unwrap();
    let mut changed = people();
    changed.columns.pop();
    let refused = shop.replace(&[(changed, vec![row(&["A-1", "Ana"])])]);
    assert_eq!(refused, Err(PostgresError::Denied));
    assert_eq!(shop.people(), ["A-1|Ana|-"]);
}

#[test]
fn a_connection_that_ends_before_the_end_changes_nothing() {
    let Some(shop) = Shop::new() else { return };
    shop.replace(&[(people(), three())]).unwrap();
    let mut inside = shop.inside(Aim::All, &[(people(), vec![])]).unwrap();
    fill(&mut inside, Blanks::Empty).unwrap();
    let number = inside.number();
    let ready = inside.finish(&[0]).unwrap();
    shop.database.run(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = current_database() \
         AND pid <> pg_backend_pid()",
    );
    assert_eq!(ready.commit().err(), Some(PostgresError::Lost));
    assert_eq!(was_saved(shop.session(), &shop.home, number), Ok(false));
    assert_eq!(shop.people().len(), 3);
}

/// Stands between the program and the server, and can keep the answers for itself.
fn between(server: &Server, is_deaf: Arc<AtomicBool>) -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let there = (server.host.clone(), server.port);
    std::thread::spawn(move || {
        let (near, _) = listener.accept().unwrap();
        let far = TcpStream::connect(there).unwrap();
        let (mut asks, mut takes) = (near.try_clone().unwrap(), far.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut asks, &mut takes));
        let (mut far, mut near) = (far, near);
        let mut part = [0; 4096];
        while let Ok(read) = far.read(&mut part) {
            if read == 0 || is_deaf.load(Ordering::Relaxed) {
                break;
            }
            near.write_all(&part[..read]).unwrap();
        }
        let _ = near.shutdown(Shutdown::Both);
    });
    Server {
        port,
        ..server.clone()
    }
}

#[test]
fn a_connection_that_ends_after_the_end_is_understood() {
    let Some(mut shop) = Shop::new() else { return };
    let is_deaf = Arc::new(AtomicBool::new(false));
    let direct = shop.server.clone();
    shop.server = between(&direct, is_deaf.clone());
    let mut inside = shop.inside(Aim::All, &[(people(), three())]).unwrap();
    inside.make_again().unwrap();
    fill(&mut inside, Blanks::Empty).unwrap();
    let number = inside.number();
    let ready = inside.finish(&[3]).unwrap();
    is_deaf.store(true, Ordering::Relaxed);
    assert_eq!(ready.commit().err(), Some(PostgresError::Lost));
    shop.server = direct;
    assert_eq!(was_saved(shop.session(), &shop.home, number), Ok(true));
    assert_eq!(was_saved(shop.session(), &shop.home, number + 1), Ok(false));
    assert_eq!(shop.people().len(), 3);
}

#[test]
fn a_table_that_the_server_cannot_hold_changes_nothing() {
    let Some(shop) = Shop::new() else { return };
    let name = |place: u32| column(place, &format!("c{place}"), ColumnType::Text);
    let wide = |count: u32| table(1, "wide", (0..count).map(name).collect(), vec![0]);
    let mut too_many = wide(1_598);
    too_many.columns[0].required = true;
    let refused = shop.replace(&[(too_many, vec![])]);
    assert_eq!(refused, Err(PostgresError::TooLarge));
    // Each value is too short to be kept outside of the row.
    let value = "0123456789abcdef";
    let rows = vec![vec![Some(value); 1_000]];
    let refused = shop.replace(&[(wide(1_000), rows)]);
    assert_eq!(refused, Err(PostgresError::TooLarge));
    let tables = "SELECT relname::text FROM pg_class WHERE relnamespace = 'public'::regnamespace";
    assert_eq!(shop.database.texts(tables), Vec::<String>::new());
}
