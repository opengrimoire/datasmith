//! What a table and its columns say about people. It is the same for all protected copies.

use crate::edit::NotThere;
use crate::ids::{ColumnId, RelationId, TableId};
use crate::recipe::{Key, Recipe, Table};
use serde::{Deserialize, Serialize};

/// What a person confirmed about a table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct About {
    /// Who each row is about, or `None` when nobody said it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    /// The confirmed columns. A column that is not here is not confirmed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<ColumnAbout>,
    /// Numbers that come from other numbers of the same row. A copy calculates them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Linked>,
}

impl About {
    /// True when nobody said anything.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.who.is_none() && self.columns.is_empty() && self.links.is_empty()
    }

    /// Forgets what is about columns that went away.
    pub fn keep(&mut self, stays: impl Fn(ColumnId) -> bool) {
        if matches!(self.who, Some(Who::Column { column }) if !stays(column)) {
            self.who = None;
        }
        self.columns.retain(|about| stays(about.column));
        self.links
            .retain(|link| stays(link.result) && link.parts.iter().all(|&part| stays(part)));
    }

    /// Takes what is about these columns to another table, which has a copy of them. The person is asked again there.
    #[must_use]
    pub fn of_columns(&self, stays: impl Fn(ColumnId) -> bool) -> Self {
        let mut other = Self {
            who: None,
            ..self.clone()
        };
        other.keep(stays);
        other
    }

    /// What is confirmed about a column.
    #[must_use]
    pub fn of(&self, column: ColumnId) -> Option<&ColumnAbout> {
        self.columns.iter().find(|about| about.column == column)
    }
}

/// Who a row is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Who {
    /// The person whose identifier is in this column.
    Column {
        /// The column.
        column: ColumnId,
    },
    /// The same person as the row of another table.
    Through {
        /// The relation to that table.
        relation: RelationId,
    },
    /// Not a person.
    Nobody {},
}

/// A number that comes from other ones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Linked {
    /// The column that is calculated.
    pub result: ColumnId,
    /// The columns that it comes from.
    pub parts: Vec<ColumnId>,
    /// How.
    pub how: How,
}

/// A simple calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// All parts together, such as an amount and its tax.
    Sum,
    /// One part times the other, such as a quantity and a price.
    Product,
}

/// What is confirmed about one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColumnAbout {
    /// The column.
    pub column: ColumnId,
    /// What it says about a person.
    pub class: Class,
    /// Which identifier it has, for a column that identifies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<Identifier>,
}

/// What a column says about a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Class {
    /// It says who the person is: a name, an email, an account.
    Identifies,
    /// It describes the person: a birth date, a postal code, a job.
    Describes,
    /// It can hurt the person: health, religion, salary.
    Sensitive,
    /// Text that somebody wrote, where anything can be.
    FreeText,
    /// It is not about a person.
    Other,
}

/// A kind of identifier. The same kind has the same tokens in all tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Identifier {
    /// The Mexican population code.
    Curp,
    /// The Mexican tax code.
    Rfc,
    /// The Mexican number of social security.
    Nss,
    /// A Mexican bank account.
    Clabe,
    /// An international bank account.
    Iban,
    /// The number of a bank card.
    Card,
    /// An email address.
    Email,
    /// A phone number.
    Phone,
    /// The address of a computer.
    Ip,
    /// A point on the map.
    Coordinates,
    /// The name of a person.
    Name,
    /// Only the first name.
    FirstName,
    /// Only the last name or names.
    Surname,
    /// The name of a company.
    Company,
    /// A street with its number.
    Address,
    /// A number or code that somebody else gives, for example of a client.
    Code,
}

/// Where the person of a table is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Person {
    /// Behind these relations, in this column of the last table. There are none when the table has the column itself.
    Known {
        /// The relations, in the order to follow them.
        way: Vec<RelationId>,
        /// The table with the identifier.
        table: TableId,
        /// The identifier.
        column: ColumnId,
    },
    /// The rows are not about people.
    Nobody,
}

impl Recipe {
    /// Who the rows of a table are about, or `None` when nobody confirmed it. An answer whose column or relation went
    /// away is no answer.
    #[must_use]
    pub fn person_of(&self, table: TableId) -> Option<Person> {
        let mut way = Vec::new();
        let mut table = table;
        // Relations never make a circle, but this recipe can wait for a check.
        while way.len() <= self.relations.len() {
            let found = self.tables.iter().find(|known| known.id == table)?;
            match found.about.who? {
                Who::Column { column } => return Some(Person::Known { way, table, column }),
                Who::Nobody {} => return way.is_empty().then_some(Person::Nobody),
                Who::Through { relation } => {
                    let known = self.relations.iter().find(|known| known.id == relation);
                    table = known.filter(|known| known.from == table)?.to;
                    way.push(relation);
                }
            }
        }
        None
    }

    /// The column that a value comes from: a column that refers to the key of another table has its values, and so the
    /// same secret codes.
    #[must_use]
    pub fn home_of_key(&self, table: TableId, column: ColumnId) -> (TableId, ColumnId) {
        let mut home = (table, column);
        for _ in 0..=self.relations.len() {
            let next = self.relations.iter().find_map(|relation| {
                let place = relation.columns.iter().position(|&own| own == home.1)?;
                if relation.from != home.0 {
                    return None;
                }
                let to = self.tables.iter().find(|known| known.id == relation.to)?;
                Some((to.id, *key_of(to).get(place)?))
            });
            match next {
                Some(next) => home = next,
                None => break,
            }
        }
        home
    }

    /// Says who the rows of a table are about.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_who(&mut self, table: TableId, who: Option<Who>) -> Result<(), NotThere> {
        self.table_mut(table)?.about.who = who;
        Ok(())
    }

    /// Confirms what a column says about a person.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn confirm(&mut self, table: TableId, about: ColumnAbout) -> Result<(), NotThere> {
        let columns = &mut self.table_mut(table)?.about.columns;
        match columns
            .iter_mut()
            .find(|known| known.column == about.column)
        {
            Some(known) => *known = about,
            None => columns.push(about),
        }
        Ok(())
    }

    /// Says which numbers of a table come from others.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_links(&mut self, table: TableId, links: Vec<Linked>) -> Result<(), NotThere> {
        self.table_mut(table)?.about.links = links;
        Ok(())
    }
}

/// The columns of the key of a table.
fn key_of(table: &Table) -> &[ColumnId] {
    match &table.key {
        Some(Key::Columns { columns }) => columns,
        Some(Key::Generated { column }) => std::slice::from_ref(&column.id),
        None => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::{Class, ColumnAbout, How, Linked, Person, Who};
    use crate::check::check;
    use crate::check::tests::orders;
    use crate::copies::{CopiedColumn, CopyKey, Language, Method, ProtectedCopy, Receiver};
    use crate::ids::{ColumnId, CopyId, RelationId, TableId};
    use crate::recipe::{Destination, Recipe, Way};

    /// Orders whose client columns have a table of their own.
    fn split() -> (Recipe, TableId, TableId, ColumnId, ColumnId) {
        let mut recipe = orders();
        let checked = check(&recipe).expect("a good recipe");
        let table = recipe.tables[0].id;
        let columns: Vec<ColumnId> = checked.tables[&table]
            .last
            .iter()
            .map(|column| column.id)
            .collect();
        recipe.tables[0].key = None;
        let (key, moved) = (columns[0], columns[1]);
        for column in [key, moved] {
            let about = ColumnAbout {
                column,
                class: Class::Identifies,
                identifier: None,
            };
            recipe.confirm(table, about).unwrap();
        }
        let copied = |column| CopiedColumn {
            table,
            column,
            method: Method::Token {},
        };
        let id = CopyId(recipe.take_id());
        recipe.copies.push(ProtectedCopy {
            id,
            name: "Copy".to_owned(),
            receiver: Receiver::Team,
            group: 5,
            language: Language::En,
            key: CopyKey::Once {},
            columns: vec![copied(key), copied(moved)],
            destination: Destination::Sqlite { way: Way::Replace },
            leaves_out: false,
            accepted: None,
        });
        let link = Linked {
            result: moved,
            parts: vec![key],
            how: How::Sum,
        };
        recipe.set_links(table, vec![link]).unwrap();
        let new = recipe
            .split(table, "Clients".to_owned(), vec![key], vec![moved])
            .unwrap();
        (recipe, table, new, key, moved)
    }

    fn copied(recipe: &Recipe, table: TableId) -> Vec<ColumnId> {
        let columns = recipe.copies[0].columns.iter();
        let mut there: Vec<ColumnId> = columns
            .filter(|copied| copied.table == table)
            .map(|copied| copied.column)
            .collect();
        there.sort_unstable();
        there
    }

    #[test]
    fn a_split_takes_what_is_known_about_its_columns() {
        let (mut recipe, table, new, key, moved) = split();
        check(&recipe).expect("the recipe stays good");
        assert_eq!(copied(&recipe, table), [key]);
        assert_eq!(copied(&recipe, new), [key, moved]);
        let about = |recipe: &Recipe, table: TableId| {
            let found = recipe.tables.iter().find(|known| known.id == table);
            found.unwrap().about.clone()
        };
        assert!(about(&recipe, table).of(moved).is_none());
        assert!(about(&recipe, new).of(moved).is_some());
        // The parts of the link are in two tables now.
        assert_eq!(about(&recipe, table).links, []);

        let step = recipe.tables[0].steps.last().unwrap().id;
        recipe.unite_split(table, step).unwrap();
        assert_eq!(copied(&recipe, table), [key, moved]);
        assert!(about(&recipe, table).of(moved).is_some());
        check(&recipe).expect("the recipe stays good");
    }

    #[test]
    fn a_person_can_be_behind_a_relation() {
        let (mut recipe, table, new, key, _) = split();
        let relation = recipe.relations.last().unwrap().id;
        assert_eq!(recipe.person_of(table), None);
        recipe
            .set_who(table, Some(Who::Through { relation }))
            .unwrap();
        assert_eq!(recipe.person_of(table), None, "the other table is open");
        recipe
            .set_who(new, Some(Who::Column { column: key }))
            .unwrap();
        let person = Person::Known {
            way: vec![relation],
            table: new,
            column: key,
        };
        assert_eq!(recipe.person_of(table), Some(person));
        assert_eq!(recipe.home_of_key(table, key), (new, key));
        recipe.set_who(new, Some(Who::Nobody {})).unwrap();
        assert_eq!(recipe.person_of(new), Some(Person::Nobody));
        assert_eq!(recipe.person_of(table), None, "the answers disagree");
        let relation = RelationId(99_999);
        recipe
            .set_who(table, Some(Who::Through { relation }))
            .unwrap();
        assert_eq!(recipe.person_of(table), None, "the relation is gone");
    }

    #[test]
    fn a_strange_copy_is_refused() {
        let refused = |change: &dyn Fn(&mut ProtectedCopy)| {
            let (mut recipe, ..) = split();
            change(&mut recipe.copies[0]);
            check(&recipe).is_err()
        };
        assert!(!refused(&|_| {}));
        assert!(refused(&|copy| copy.group = 1));
        assert!(refused(&|copy| copy.name = String::new()));
        assert!(refused(&|copy| copy.id = CopyId(1_000_000)));
        assert!(refused(&|copy| copy.columns.push(copy.columns[0].clone())));
        let range = |size: &str| Method::Range {
            size: size.to_owned(),
            least: None,
            most: None,
        };
        for size in ["0", "-5", "", "five", "1e3", "05"] {
            assert!(
                refused(&|copy| copy.columns[0].method = range(size)),
                "{size}"
            );
        }
        assert!(!refused(&|copy| copy.columns[0].method = range("0.5")));
        assert!(refused(
            &|copy| copy.columns[0].method = Method::Start { letters: 0 }
        ));
    }

    #[test]
    fn a_recipe_with_a_copy_stays_the_same_in_its_file() {
        let (recipe, ..) = split();
        let text = serde_json::to_string(&recipe).unwrap();
        assert_eq!(serde_json::from_str::<Recipe>(&text).unwrap(), recipe);
    }
}
