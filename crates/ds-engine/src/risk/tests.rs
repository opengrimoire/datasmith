use super::*;
use crate::work::tests::Temporary;
use ds_recipe::check::ColumnType::{Date, Integer, Text};

/// Tables of a test. The person of a copy is a small number.
struct Shop(Temporary);

impl Shop {
    /// Runs statements that make tables. A table `t` is original, and a table `c` is its copy.
    fn new(sql: &str) -> Self {
        let shop = Self(Temporary::new());
        shop.work().connection().execute_batch(sql).unwrap();
        shop
    }

    fn work(&self) -> &Work {
        self.0.get()
    }

    fn pair<'a>(columns: &'a [Compared]) -> Pair<'a> {
        Pair {
            before: "t",
            after: "c",
            has_people: true,
            is_copied: true,
            columns,
        }
    }

    fn measure(&self, columns: &[Compared]) -> Risk {
        measure(self.work(), &[Self::pair(columns)], 5).unwrap()
    }
}

/// A column with the same place in both tables.
fn kept(place: usize, class: Class, kind: ColumnType, change: Change) -> Compared {
    Compared {
        id: ColumnId(u32::try_from(place).unwrap()),
        class,
        before: (place, kind),
        after: Some((place, kind, change)),
    }
}

/// A column that the copy does not have.
fn gone(place: usize, class: Class) -> Compared {
    Compared {
        id: ColumnId(u32::try_from(place).unwrap()),
        class,
        before: (place, Text),
        after: None,
    }
}

/// Makes both tables from the same rows. The first column of the rows is the person.
fn same(rows: &str) -> String {
    format!(
        "CREATE TABLE c AS SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS position, \
         CAST(p AS UHUGEINT) AS person, * EXCLUDE (p) FROM ({rows});
         CREATE TABLE t AS SELECT * EXCLUDE (person) FROM c;"
    )
}

const CITY: Compared = Compared {
    id: ColumnId(0),
    class: Class::Describes,
    before: (0, Text),
    after: Some((0, Text, Change::Open)),
};

#[test]
fn a_person_with_many_rows_is_alone_all_the_same() {
    // Person 1 has ten rows, so a count by row finds a group of ten. Six others share one city.
    let shop = Shop::new(&same(
        "SELECT 1 AS p, 'Colima' AS c0 FROM range(10) UNION ALL \
         SELECT r + 2, 'Toluca' FROM range(6) AS s(r)",
    ));
    let risk = shop.measure(&[CITY]);
    assert_eq!((risk.people, risk.alone, risk.few), (7, 1, 1));
    assert_eq!(risk.descriptions, [(0, ColumnId(0))]);
    assert!(risk.events.is_empty());
}

#[test]
fn a_missing_description_is_a_description_too() {
    let shop = Shop::new(&same(
        "SELECT r AS p, CASE WHEN r = 0 THEN NULL ELSE 'Toluca' END AS c0 FROM range(4) AS s(r)",
    ));
    let risk = shop.measure(&[CITY]);
    assert_eq!((risk.alone, risk.few), (1, 4));
}

#[test]
fn a_group_with_one_secret_says_it_about_everybody() {
    // All six people of Toluca have diabetes, and one of them has something more. The group has two different values,
    // so a count of different values by row says that it is safe.
    let shop = Shop::new(&same(
        "SELECT r AS p, 'Toluca' AS c0, 'diabetes' AS c1 FROM range(6) AS s(r) UNION ALL \
         SELECT 0, 'Toluca', 'asthma' UNION ALL \
         SELECT r + 10, 'Colima', CASE WHEN r < 3 THEN 'diabetes' ELSE 'asthma' END FROM range(6) AS s(r)",
    ));
    let illness = kept(1, Class::Sensitive, Text, Change::Open);
    let risk = shop.measure(&[CITY, illness]);
    assert_eq!((risk.few, risk.same_secret), (0, 6));
}

#[test]
fn an_exchanged_secret_that_a_whole_group_still_shows_is_counted() {
    // The exchange gave the six people of Toluca values of each other, so the copy still says the same about all.
    let shop = Shop::new(&same(
        "SELECT r AS p, 'Toluca' AS c0, 'diabetes' AS c1, 500 AS c2 FROM range(6) AS s(r) UNION ALL \
         SELECT r + 10, 'Colima', CASE WHEN r < 3 THEN 'diabetes' ELSE 'asthma' END, 500 FROM range(6) AS s(r)",
    ));
    let exchanged = kept(1, Class::Sensitive, Text, Change::Exchanged);
    assert_eq!(shop.measure(&[CITY, exchanged]).same_secret, 6);
    // An amount that the factor of its person changed says nothing true.
    let scaled = kept(2, Class::Sensitive, Integer, Change::Scaled);
    assert_eq!(shop.measure(&[CITY, scaled]).same_secret, 0);
}

/// Eight people with three visits. Nobody has one of their own days for themselves, but each pair of days is of one
/// person only.
fn visits() -> String {
    "SELECT r AS p, DATE '2026-01-01' + CAST((r * step) % 8 + 10 * step AS INTEGER) AS c0 \
     FROM range(8) AS s(r), (VALUES (0), (1), (2)) AS v(step)"
        .to_owned()
}

#[test]
fn a_few_known_events_find_a_person() {
    let shop = Shop::new(&same(
        "SELECT r AS p, unnest([r // 4, 10 + r % 4, 20]) AS c0 FROM range(8) AS s(r)",
    ));
    let place = kept(0, Class::Describes, Integer, Change::Open);
    let risk = shop.measure(&[place]);
    assert_eq!(risk.events, [(0, ColumnId(0))]);
    assert_eq!(risk.tried, 8);
    // No value alone belongs to one person. All three together do.
    assert_eq!((risk.found[0], risk.found[2]), (0, 8));
}

#[test]
fn what_a_person_bought_is_an_event_also_when_the_column_is_not_about_people() {
    // Eight people buy on the same three days. Only the product and the amount tell them apart.
    let shop = Shop::new(&same(
        "SELECT r AS p, unnest([1, 2, 3]) AS c0, unnest(['a' || (r // 4), 'b' || (r % 4), 'c']) AS c1, \
         unnest([r, 100 + r, 200 + r]) AS c2 FROM range(8) AS s(r)",
    ));
    let day = kept(0, Class::Describes, Integer, Change::Open);
    let product = kept(1, Class::Other, Text, Change::Open);
    assert_eq!(shop.measure(&[day]).found, [0, 0, 0]);
    let risk = shop.measure(&[day, product]);
    assert_eq!(risk.events, [(0, ColumnId(0)), (0, ColumnId(1))]);
    assert_eq!((risk.found[0], risk.found[2]), (0, 8));
    // An amount that nobody else paid is enough alone. A code that only the key gives says nothing.
    let amount = kept(2, Class::Other, Integer, Change::Open);
    assert_eq!(shop.measure(&[day, product, amount]).found[0], 8);
    let secret = kept(2, Class::Other, Integer, Change::Secret);
    assert_eq!(shop.measure(&[day, product, secret]).found[0], 0);
}

#[test]
fn moved_days_still_say_the_days_between_them() {
    // Each person has another offset, but also another number of days between two visits.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS position, p, c0 FROM \
         (SELECT r AS p, DATE '2026-01-01' + CAST(v * (r + 1) AS INTEGER) AS c0 \
         FROM range(8) AS s(r), (VALUES (0), (1)) AS w(v) ORDER BY r, v);
         CREATE TABLE c AS SELECT position, CAST(p AS UHUGEINT) AS person, \
         c0 + CAST(37 * p + 40 AS INTEGER) AS c0 FROM t;",
    );
    let risk = shop.measure(&[kept(0, Class::Describes, Date, Change::Moved)]);
    // One event can be of anybody, because nobody knows the offset.
    assert_eq!(risk.found, [0, 8, 8]);
    assert_eq!(risk.matched, 8);
    assert!(risk.patterns.is_empty());
}

#[test]
fn an_attack_with_the_original_counts_people() {
    let shop = Shop::new(&same(&visits()));
    let risk = shop.measure(&[kept(0, Class::Describes, Date, Change::Open)]);
    assert_eq!(risk.matched, 8);
    let risk = shop.measure(&[kept(0, Class::Describes, Date, Change::Secret)]);
    assert_eq!(risk.matched, 0, "a value that needs the key says nothing");
}

#[test]
fn a_part_of_an_identifier_is_a_leftover() {
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, \
         'GOMA' || (850101 + r * 137) || 'HDFRRL0' || r AS c0, '55 1234 ' || (1000 + r) AS c1 FROM range(8) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position AS UHUGEINT) AS person, \
         'x-' || lower(substr(c0, 1, 10)) || '...' AS c0, \
         CASE WHEN position < 3 THEN 'call (55) 1234-' || right(c1, 4) ELSE 'nothing' END AS c1 FROM t;",
    );
    let columns = [
        gone(0, Class::Identifies),
        gone(1, Class::Identifies),
        Compared {
            id: ColumnId(7),
            class: Class::Other,
            before: (0, Text),
            after: Some((0, Text, Change::Open)),
        },
        Compared {
            id: ColumnId(8),
            class: Class::Other,
            before: (1, Text),
            after: Some((1, Text, Change::Open)),
        },
    ];
    let risk = shop.measure(&columns);
    assert_eq!(
        risk.leftovers,
        [((0, ColumnId(7)), 8), ((0, ColumnId(8)), 3)]
    );
}

#[test]
fn a_short_number_by_chance_is_no_leftover() {
    // Employees have numbers of four digits. One of 100 has an amount with the same digits.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, CAST(1000 + r AS VARCHAR) AS c0 FROM range(100) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position AS UHUGEINT) AS person, \
         CASE WHEN position = 5 THEN '1005' ELSE CAST(7000 + position AS VARCHAR) END AS c0 FROM t;",
    );
    let amount = Compared {
        id: ColumnId(9),
        class: Class::Other,
        before: (0, Text),
        after: Some((0, Text, Change::Open)),
    };
    let columns = [gone(0, Class::Identifies), amount];
    assert!(shop.measure(&columns).leftovers.is_empty());
    let sql = "UPDATE c SET c0 = (SELECT t.c0 FROM t WHERE t.position = c.position)";
    shop.work().connection().execute_batch(sql).unwrap();
    assert_eq!(shop.measure(&columns).leftovers, [((0, ColumnId(9)), 100)]);
}

#[test]
fn an_identifier_in_a_table_about_nobody_is_a_leftover() {
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, 'Beatriz Olmedo ' || r AS c0 FROM range(3) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position AS UHUGEINT) AS person FROM t;
         CREATE TABLE branches AS SELECT CAST(0 AS UBIGINT) AS position, 'Beatríz Olmedo 1' AS c0;
         CREATE TABLE copied AS SELECT position, CAST(0 AS UHUGEINT) AS person, c0 FROM branches;",
    );
    let people = [gone(0, Class::Identifies)];
    let manager = [kept(0, Class::Other, Text, Change::Open)];
    let branches = Pair {
        before: "branches",
        after: "copied",
        has_people: false,
        is_copied: true,
        columns: &manager,
    };
    let risk = measure(shop.work(), &[Shop::pair(&people), branches], 5).unwrap();
    assert_eq!(risk.leftovers, [((1, ColumnId(0)), 1)]);
    let names = ["Branch", "Sales of beatriz olmedo 2", "2026"];
    let said = say_an_identifier(shop.work(), &[Shop::pair(&people)], &names).unwrap();
    assert_eq!(said, [false, true, false]);
}

#[test]
fn one_offset_or_factor_for_everybody_is_a_pattern() {
    let sql = |days: &str, factor: &str| {
        format!(
            "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, r // 3 AS p, \
             DATE '2026-01-01' + CAST(r * r % 50 AS INTEGER) AS c0, CAST(100 + r AS INTEGER) AS c1 FROM range(30) AS s(r);
             CREATE TABLE c AS SELECT position, CAST(p AS UHUGEINT) AS person, \
             c0 + CAST({days} AS INTEGER) AS c0, CAST(c1 * {factor} AS INTEGER) AS c1 FROM t;"
        )
    };
    let columns = [
        kept(0, Class::Describes, Date, Change::Moved),
        kept(1, Class::Other, Integer, Change::Scaled),
    ];
    let both = [(0, ColumnId(0)), (0, ColumnId(1))];
    // One person has another offset, which hides nothing for the others.
    let bad = Shop::new(&sql("CASE WHEN p = 0 THEN 90 ELSE -11 END", "3"));
    assert_eq!(bad.measure(&columns).patterns, both);
    let good = Shop::new(&sql("31 + p * 7", "(3 + p)"));
    assert!(good.measure(&columns).patterns.is_empty());
}

#[test]
fn a_column_that_says_when_a_moved_date_was_is_found() {
    // 12 people with one visit each month. The file has the month, the folio grows, and the city says nothing.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(p * 12 + m AS UBIGINT) AS position, p, \
         DATE '2026-01-01' + CAST(m * 30 + p AS INTEGER) AS c0, 'ventas-' || (m + 1) || '.csv' AS c1, \
         m * 100 + p AS c2, CASE WHEN p % 2 = 0 THEN 'Tepic' ELSE 'Colima' END AS c3 \
         FROM range(12) AS s(p), range(12) AS w(m);
         CREATE TABLE c AS SELECT position, CAST(p AS UHUGEINT) AS person, \
         c0 + CAST(37 * p + 40 AS INTEGER) AS c0, c1, c2, c3 FROM t;",
    );
    let columns = |file: Change| {
        [
            kept(0, Class::Describes, Date, Change::Moved),
            kept(1, Class::Other, Text, file),
            kept(2, Class::Other, Integer, Change::Open),
            kept(3, Class::Describes, Text, Change::Open),
        ]
    };
    let date = ColumnId(0);
    let both = [((0, ColumnId(1)), date), ((0, ColumnId(2)), date)];
    assert_eq!(shop.measure(&columns(Change::Open)).telling, both);
    // Nobody can read the month in a token.
    assert_eq!(shop.measure(&columns(Change::Secret)).telling, both[1..]);
}

#[test]
fn nothing_of_the_measurement_stays() {
    let shop = Shop::new(&same(&visits()));
    shop.measure(&[kept(0, Class::Identifies, Date, Change::Secret)]);
    let count: u64 = shop
        .work()
        .connection()
        .query_row(
            "SELECT count(*) FROM duckdb_tables() WHERE table_name LIKE 'r!_%' ESCAPE '!'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn the_descriptions_have_the_value_of_the_copy_and_the_one_of_the_original() {
    // Four people with two rows each. The copy has the year of birth in place of the day.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, \
         CASE WHEN r < 6 THEN 'Toluca' ELSE 'Colima' END AS c0, \
         DATE '1990-06-01' + CAST((r // 4) * 200 AS INTEGER) AS c1, 'k' || (r // 2) AS c2 \
         FROM range(8) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position // 2 AS UHUGEINT) AS person, c0, \
         CAST(date_trunc('year', c1) AS DATE) AS c1, c2 FROM t;",
    );
    let birth = kept(1, Class::Describes, Date, Change::Open);
    let columns = [CITY, birth];
    let pairs = [Shop::pair(&columns)];
    let told = descriptions(shop.work(), &pairs, 10).unwrap().unwrap();
    assert_eq!(told.columns, [(0, ColumnId(0)), (0, ColumnId(1))]);
    let said = |now: &str, old: &str| (Some(now.to_owned()), Some(old.to_owned()));
    let row = |city: &str, day: &str, people| {
        let values = vec![said(city, city), said("1990-01-01", day)];
        (values, people)
    };
    let mut rows = told.rows;
    rows.sort();
    let mut right = [
        row("Toluca", "1990-06-01", 2),
        row("Toluca", "1990-12-18", 1),
        row("Colima", "1990-12-18", 1),
    ];
    right.sort();
    assert_eq!(rows, right);
    // More different descriptions than the search can hold.
    assert_eq!(descriptions(shop.work(), &pairs, 2).unwrap(), None);

    // A value that the copy keeps secret comes without its original.
    let columns = [kept(2, Class::Describes, Text, Change::Secret)];
    let told = descriptions(shop.work(), &[Shop::pair(&columns)], 10)
        .unwrap()
        .unwrap();
    let mut rows = told.rows;
    rows.sort();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0], (vec![(Some("k0".to_owned()), None)], 1));
}

#[test]
fn the_people_of_small_groups_leave_with_all_their_rows_and_what_refers_to_them() {
    // Six people in one city and person 6 alone in another. Each person has two visits, and each visit has a note in a
    // table that is not about people.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, \
         CASE WHEN r < 6 THEN 'Toluca' ELSE 'Colima' END AS c0, r AS c1 FROM range(7) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position AS UHUGEINT) AS person, c0, c1 FROM t;
         CREATE TABLE tv AS SELECT CAST(r AS UBIGINT) AS position, r // 2 AS c0, r AS c1 FROM range(14) AS s(r);
         CREATE TABLE cv AS SELECT position, CAST(c0 AS UHUGEINT) AS person, c0, c1 FROM tv;
         CREATE TABLE tn AS SELECT CAST(r AS UBIGINT) AS position, r AS c0 FROM range(15) AS s(r);
         CREATE TABLE cn AS SELECT position, CAST(position AS UHUGEINT) AS person, \
         CASE WHEN c0 < 14 THEN c0 END AS c0 FROM tn;",
    );
    let people = [CITY, kept(1, Class::Other, Integer, Change::Open)];
    let numbers = [
        kept(0, Class::Other, Integer, Change::Open),
        kept(1, Class::Other, Integer, Change::Open),
    ];
    let pair = |before, after, has_people, columns| Pair {
        before,
        after,
        has_people,
        is_copied: true,
        columns,
    };
    let pairs = [
        pair("t", "c", true, &people[..]),
        pair("tv", "cv", true, &numbers[..]),
        pair("tn", "cn", false, &numbers[..1]),
    ];
    let tie = |from, to, key| Tie {
        from,
        columns: vec![0],
        to,
        key: vec![key],
    };
    let ties = [tie(2, 1, 1), tie(1, 0, 1)];
    let left = leave_out(shop.work(), &pairs, 5, &ties).unwrap();
    // The last note refers to nothing, and it stays.
    assert_eq!((left.people, left.rows), (1, vec![1, 2, 2]));
    let count = |sql: &str| -> u64 {
        let connection = shop.work().connection();
        connection.query_row(sql, [], |row| row.get(0)).unwrap()
    };
    assert_eq!(count("SELECT count(*) FROM c WHERE c0 = 'Colima'"), 0);
    assert_eq!(count("SELECT count(*) FROM cv WHERE c0 = 6"), 0);
    assert_eq!(count("SELECT count(*) FROM cn"), 13);
    let risk = measure(shop.work(), &pairs, 5).unwrap();
    assert_eq!((risk.people, risk.few), (6, 0));
    // Nobody is in a small group now, so nothing more goes.
    let again = leave_out(shop.work(), &pairs, 5, &ties).unwrap();
    assert_eq!((again.people, again.rows), (0, vec![0, 0, 0]));
}

#[test]
fn the_columns_of_a_copy_stand_beside_the_original_ones() {
    // Eight rows. The copy has a code for the client, the amount of each row is 10% higher, the minutes stayed, and
    // one row has no amount in both.
    let shop = Shop::new(
        "CREATE TABLE t AS SELECT CAST(r AS UBIGINT) AS position, 'client ' || (r // 2) AS c0, \
         CASE WHEN r = 7 THEN NULL ELSE CAST(100 * (r + 1) AS BIGINT) END AS c1, \
         CAST(10 * (r + 1) AS BIGINT) AS c2, 'note' AS c3 FROM range(8) AS s(r);
         CREATE TABLE c AS SELECT position, CAST(position // 2 AS UHUGEINT) AS person, \
         'k' || (position // 2) AS c0, CAST(c1 * 1.1 AS BIGINT) AS c1, c2 FROM t;",
    );
    let columns = [
        kept(0, Class::Identifies, Text, Change::Secret),
        kept(1, Class::Describes, Integer, Change::Scaled),
        kept(2, Class::Other, Integer, Change::Open),
        gone(3, Class::FreeText),
    ];
    let found = still(shop.work(), &[Shop::pair(&columns)]).unwrap();
    let sites: Vec<Site> = found.columns.iter().map(|column| column.site).collect();
    assert_eq!(
        sites,
        [(0, ColumnId(0)), (0, ColumnId(1)), (0, ColumnId(2))]
    );
    let [client, amount, minutes] = &found.columns[..] else {
        panic!("three columns");
    };
    assert_eq!((client.filled, client.different), ((8, 8), (4, 4)));
    assert_eq!((client.average, client.spread), (None, None));
    assert_eq!((amount.filled, amount.different), ((7, 7), (7, 7)));
    let (before, now) = amount.average.unwrap();
    assert!((before - 400.0).abs() < 1e-9 && (now - 440.0).abs() < 1e-9);
    assert_eq!(minutes.average, Some((45.0, 45.0)));
    assert_eq!(
        minutes.spread.map(|(before, now)| before == now),
        Some(true)
    );
    // The amounts and the minutes go together as before.
    let [related] = &found.related[..] else {
        panic!("one pair");
    };
    assert_eq!(
        (related.one, related.other),
        ((0, ColumnId(1)), (0, ColumnId(2)))
    );
    assert!((related.together.0 - 1.0).abs() < 1e-9 && (related.together.1 - 1.0).abs() < 1e-9);

    // A table that stays at home has nothing to compare.
    let mut home = Shop::pair(&columns);
    home.is_copied = false;
    assert_eq!(still(shop.work(), &[home]).unwrap(), Use::default());
}
