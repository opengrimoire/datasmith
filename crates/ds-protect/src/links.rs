//! Simple relations between the numbers of a row, such as quantity by price is the total.

use crate::number::Exact;
use ds_recipe::about::How;

/// Rows that must show a relation before it is offered.
const LEAST_ROWS: usize = 10;
/// Of the rows with all numbers, the part in percent where it must be true.
const LEAST_PERCENT: usize = 95;
/// Columns with numbers that are compared. More would take too long, and hardly any table has them.
const MOST_COLUMNS: usize = 30;
/// Parts of a sum.
const MOST_PARTS: usize = 3;

/// A relation between columns, by their place in the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The column that is calculated.
    pub result: usize,
    /// The columns that it comes from.
    pub parts: Vec<usize>,
    /// How.
    pub how: How,
    /// Rows where it is true, and rows with all numbers.
    pub rows: (usize, usize),
}

/// The result of some parts with the decimals of its column, or `None` when a part has no number or it is too large.
#[must_use]
pub fn calculate(how: How, parts: &[Option<Exact>], scale: u32) -> Option<Exact> {
    let mut parts = parts.iter().copied();
    let first = parts.next()??;
    let all = parts.try_fold(first, |all, part| match how {
        How::Sum => all.plus(part?),
        How::Product => all.times(part?),
    });
    all?.rounded(scale)
}

/// The relations that nearly all rows show. Each column is the result of at most one.
///
/// `scales` has the decimals of each column, and `rows` some rows of the table.
#[must_use]
pub fn find(scales: &[u32], rows: &[Vec<Option<Exact>>]) -> Vec<Found> {
    let count = scales.len().min(MOST_COLUMNS);
    let mut found: Vec<Found> = Vec::new();
    for result in 0..count {
        let others: Vec<usize> = (0..count).filter(|&other| other != result).collect();
        let best = choices(&others)
            .into_iter()
            .filter(|(_, parts)| !is_circle(&found, result, parts))
            .filter_map(|(how, parts)| proven(scales, rows, result, parts, how))
            .max_by_key(|relation| (relation.rows.0, usize::MAX - relation.parts.len()));
        found.extend(best);
    }
    found
}

/// All products of two columns, and all sums of two or three.
fn choices(columns: &[usize]) -> Vec<(How, Vec<usize>)> {
    let mut all = Vec::new();
    for (place, &one) in columns.iter().enumerate() {
        for (next, &two) in columns.iter().enumerate().skip(place + 1) {
            all.push((How::Product, vec![one, two]));
            all.push((How::Sum, vec![one, two]));
            let more = columns.iter().skip(next + 1);
            all.extend(more.map(|&three| (How::Sum, vec![one, two, three])));
        }
    }
    debug_assert!(all.iter().all(|(_, parts)| parts.len() <= MOST_PARTS));
    all
}

/// True when a part is calculated from the result, directly or through others.
fn is_circle(found: &[Found], result: usize, parts: &[usize]) -> bool {
    let mut open = parts.to_vec();
    while let Some(part) = open.pop() {
        if part == result {
            return true;
        }
        let before = found.iter().filter(|relation| relation.result == part);
        open.extend(before.flat_map(|relation| relation.parts.iter().copied()));
    }
    false
}

fn proven(
    scales: &[u32],
    rows: &[Vec<Option<Exact>>],
    result: usize,
    parts: Vec<usize>,
    how: How,
) -> Option<Found> {
    let scale = *scales.get(result)?;
    let at = |row: &[Option<Exact>], column: usize| row.get(column).copied().flatten();
    let (mut right, mut all, mut speaks) = (0, 0, 0);
    for row in rows {
        let values: Vec<Option<Exact>> = parts.iter().map(|&part| at(row, part)).collect();
        let (Some(expected), true) = (at(row, result), values.iter().all(Option::is_some)) else {
            continue;
        };
        all += 1;
        if !calculate(how, &values, scale).is_some_and(|value| value.is(expected)) {
            // Most wrong relations end here after a few rows.
            if (all - right) * 100 > rows.len() * (100 - LEAST_PERCENT) {
                return None;
            }
            continue;
        }
        right += 1;
        // A zero in a sum and a one in a product say nothing: 0 + 5 = 5.
        let empty = i128::from(how == How::Product);
        let says = |value: &Exact| {
            !value.is(Exact {
                units: empty,
                scale: 0,
            }) && value.units != 0
        };
        speaks += usize::from(values.iter().flatten().all(says));
    }
    (speaks >= LEAST_ROWS && right * 100 >= all * LEAST_PERCENT).then_some(Found {
        result,
        parts,
        how,
        rows: (right, all),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(make: impl Fn(i128) -> Vec<(i128, u32)>) -> Vec<Vec<Option<Exact>>> {
        let exact = |(units, scale)| Some(Exact { units, scale });
        (1..=40)
            .map(|row| make(row).into_iter().map(exact).collect())
            .collect()
    }

    #[test]
    fn a_product_and_a_sum_that_use_each_other_are_found() {
        // Quantity, price, amount, tax (16%), total.
        let rows = rows(|row| {
            let (quantity, price) = (row % 7 + 2, 1_050 + row * row % 311);
            let amount = quantity * price;
            let tax = (amount * 16 + 50) / 100;
            vec![
                (quantity, 0),
                (price, 2),
                (amount, 2),
                (tax, 2),
                (amount + tax, 2),
            ]
        });
        let found = find(&[0, 2, 2, 2, 2], &rows);
        let has = |result, parts: &[usize], how| {
            found.iter().any(|relation| {
                relation.result == result && relation.parts == parts && relation.how == how
            })
        };
        assert!(has(2, &[0, 1], How::Product), "{found:?}");
        assert!(has(4, &[2, 3], How::Sum), "{found:?}");
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn numbers_without_a_relation_give_none() {
        let rows = rows(|row| vec![(row * 37 % 101, 0), (row * 53 % 97, 0), (row * 71 % 89, 0)]);
        assert_eq!(find(&[0, 0, 0], &rows), Vec::new());
    }

    #[test]
    fn a_column_that_is_always_zero_says_nothing() {
        let rows = rows(|row| vec![(row * 3, 0), (0, 0), (row * 3, 0)]);
        assert_eq!(find(&[0, 0, 0], &rows), Vec::new());
    }

    #[test]
    fn a_few_wrong_rows_do_not_hide_a_relation() {
        let rows = rows(|row| {
            vec![
                (row, 0),
                (row * 5 % 13 + 2, 0),
                (row + row * 5 % 13 + 2 + row / 40, 0),
            ]
        });
        let found = find(&[0, 0, 0], &rows);
        assert_eq!(found.first().map(|relation| relation.rows), Some((39, 40)));
    }
}
