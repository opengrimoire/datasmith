//! Changes of the tables of a database: which ones there are, how their rows are named and how they refer to each other.
//!
//! A change can make another part impossible, so check the recipe again before you keep it.

use crate::check::{Checked, ColumnType, columns_of};
use crate::copies::CopiedColumn;
use crate::edit::NotThere;
use crate::ids::{ColumnId, RelationId, StepId, TableId};
use crate::recipe::{
    Action, Blanks, Conflicts, Destination, Existing, FilesFormat, Input, Key, Misfits, Note,
    Others, Recipe, Relation, Step, Table, TypeChoice, Way, WithoutPartner,
};
use std::collections::BTreeSet;

impl Recipe {
    /// Moves columns to a table of their own, with one row for each value of the key. The first table keeps the key, and
    /// a relation goes from there to the new one. The relations of the moved columns move with them.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table, a list is empty, or a moved column names the rows of the table.
    pub fn split(
        &mut self,
        table: TableId,
        name: String,
        key: Vec<ColumnId>,
        columns: Vec<ColumnId>,
    ) -> Result<TableId, NotThere> {
        let own = self.table_mut(table)?;
        let is_key = matches!(&own.key, Some(Key::Columns { columns: own }) if own.iter().any(|id| columns.contains(id)));
        let is_twice = columns.iter().any(|column| key.contains(column));
        if key.is_empty() || columns.is_empty() || is_key || is_twice {
            return Err(NotThere);
        }
        let into = TableId(self.take_id());
        let step = StepId(self.take_id());
        let id = RelationId(self.take_id());
        let own = self.table_mut(table)?;
        let (moved, stay) = std::mem::take(&mut own.required)
            .into_iter()
            .partition(|column| columns.contains(column));
        own.required = stay;
        let (notes, stay) = std::mem::take(&mut own.notes)
            .into_iter()
            .partition(|note| note.column.is_some_and(|column| columns.contains(&column)));
        own.notes = stay;
        let is_moved = |column: ColumnId| columns.contains(&column);
        let about = own
            .about
            .of_columns(|column| is_moved(column) || key.contains(&column));
        own.about.keep(|column| !is_moved(column));
        own.steps.push(Step {
            id: step,
            off: false,
            open: false,
            action: Action::Split {
                into,
                key: key.clone(),
                columns: columns.clone(),
                conflicts: None,
            },
        });
        let mut required = key.clone();
        required.extend::<Vec<ColumnId>>(moved);
        for relation in &mut self.relations {
            if relation.from == table && moves(relation, &key, &columns) {
                relation.from = into;
            }
        }
        self.tables.push(Table {
            id: into,
            name,
            input: Input::Split { table, step },
            steps: Vec::new(),
            key: Some(Key::Columns {
                columns: key.clone(),
            }),
            required,
            notes,
            refused: Vec::new(),
            existing: Existing::default(),
            about,
        });
        for copy in &mut self.copies {
            let there = copy.columns.iter().filter(|copied| copied.table == table);
            let mut keys: Vec<CopiedColumn> = there
                .filter(|copied| key.contains(&copied.column))
                .cloned()
                .collect();
            for copied in &mut keys {
                copied.table = into;
            }
            for copied in &mut copy.columns {
                if copied.table == table && columns.contains(&copied.column) {
                    copied.table = into;
                }
            }
            copy.columns.extend(keys);
        }
        self.relations.push(Relation {
            id,
            from: table,
            columns: key,
            to: into,
            without_partner: None,
        });
        Ok(into)
    }

    /// Puts the columns of a table that a split made back where they were. The steps, the relations and the splits of
    /// that table go away with it. Returns the steps that went away.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step, or it is another kind of step.
    pub fn unite_split(&mut self, table: TableId, step: StepId) -> Result<Vec<StepId>, NotThere> {
        let own = self.table_mut(table)?;
        let known = own.steps.iter().find(|known| known.id == step);
        let Action::Split {
            into, key, columns, ..
        } = &known.ok_or(NotThere)?.action
        else {
            return Err(NotThere);
        };
        let (into, key, columns) = (*into, key.clone(), columns.clone());
        let mut gone = Vec::new();
        // The columns that went further come back first.
        while let Some(step) = self.split_of(into) {
            gone.extend(self.unite_split(into, step)?);
        }
        let own = self.table_mut(table)?;
        own.steps.retain(|known| known.id != step);
        gone.push(step);
        let Some(other) = self.tables.iter().position(|known| known.id == into) else {
            return Ok(gone);
        };
        let other = self.tables.remove(other);
        gone.extend(other.steps.iter().map(|step| step.id));
        let own = self.table_mut(table)?;
        let back = |column: &ColumnId| columns.contains(column);
        own.required
            .extend(other.required.iter().filter(|id| back(id)));
        let notes = other.notes.into_iter();
        own.notes
            .extend(notes.filter(|note| note.column.as_ref().is_some_and(back)));
        let about = other.about.of_columns(|column| back(&column));
        own.about.columns.extend(about.columns);
        own.about.links.extend(about.links);
        for copy in &mut self.copies {
            for copied in &mut copy.columns {
                if copied.table == into && back(&copied.column) {
                    copied.table = table;
                }
            }
        }
        self.relations.retain_mut(|relation| {
            if relation.from == into && moves(relation, &key, &columns) {
                relation.from = table;
            }
            relation.to != into && relation.from != into
        });
        gone.extend(self.forget_table(into, &other.steps));
        Ok(gone)
    }

    /// Says that the values of some columns are the key of rows in another table. The same relation is there one time.
    ///
    /// # Errors
    ///
    /// When the recipe does not have one of the tables.
    pub fn relate(
        &mut self,
        from: TableId,
        columns: Vec<ColumnId>,
        to: TableId,
    ) -> Result<RelationId, NotThere> {
        self.table_mut(from)?;
        self.table_mut(to)?;
        let is_same =
            |known: &&Relation| known.from == from && known.to == to && known.columns == columns;
        if let Some(known) = self.relations.iter().find(is_same) {
            return Ok(known.id);
        }
        let id = RelationId(self.take_id());
        self.relations.push(Relation {
            id,
            from,
            columns,
            to,
            without_partner: None,
        });
        Ok(id)
    }

    /// Relates two tables as [`Self::relate`] does, when one can have as whole numbers what the other has as texts. What
    /// names a thing is a text, so the numbers become texts. A key that changes takes the columns that already refer to
    /// it with it.
    ///
    /// `checked` has the types from before.
    ///
    /// # Errors
    ///
    /// When the recipe does not have one of the tables.
    pub fn relate_as_text(
        &mut self,
        checked: &Checked,
        from: TableId,
        columns: Vec<ColumnId>,
        to: TableId,
    ) -> Result<RelationId, NotThere> {
        let id = self.relate(from, columns, to)?;
        let mut texts = BTreeSet::new();
        while let Some((table, column)) = self.number_of_text(checked, id, &texts) {
            self.set_type(table, column, TypeChoice::Text {}, Misfits::SetAside)?;
            texts.insert(column);
        }
        Ok(id)
    }

    /// The next column with whole numbers whose partner is a text, in a relation or in another one of the columns that
    /// became texts.
    fn number_of_text(
        &self,
        checked: &Checked,
        relation: RelationId,
        texts: &BTreeSet<ColumnId>,
    ) -> Option<(TableId, ColumnId)> {
        let kind = |(table, column): (TableId, ColumnId)| {
            if texts.contains(&column) {
                return Some(ColumnType::Text);
            }
            let mut columns = checked.tables.get(&table)?.last.iter();
            match columns.find(|known| known.id == column)?.kind {
                ColumnType::Raw => Some(ColumnType::Text),
                kind => Some(kind),
            }
        };
        self.relations.iter().find_map(|known| {
            let target = self.tables.iter().find(|table| table.id == known.to)?;
            let Some(Key::Columns { columns: key }) = &target.key else {
                return None;
            };
            known.columns.iter().zip(key).find_map(|(&own, &other)| {
                let changes =
                    known.id == relation || texts.contains(&own) || texts.contains(&other);
                let (own, other) = ((known.from, own), (known.to, other));
                match (kind(own)?, kind(other)?) {
                    (ColumnType::Integer, ColumnType::Text) if changes => Some(own),
                    (ColumnType::Text, ColumnType::Integer) if changes => Some(other),
                    _ => None,
                }
            })
        })
    }

    /// Takes a relation away. The tables and their columns stay.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the relation.
    pub fn unrelate(&mut self, relation: RelationId) -> Result<(), NotThere> {
        let place = self.relations.iter().position(|known| known.id == relation);
        self.relations.remove(place.ok_or(NotThere)?);
        Ok(())
    }

    /// Says what happens to rows that refer to nothing.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the relation.
    pub fn set_without_partner(
        &mut self,
        relation: RelationId,
        choice: WithoutPartner,
    ) -> Result<(), NotThere> {
        let mut relations = self.relations.iter_mut();
        let known = relations.find(|known| known.id == relation);
        known.ok_or(NotThere)?.without_partner = Some(choice);
        Ok(())
    }

    /// What a run does with the rows that the destination has.
    #[must_use]
    pub fn way(&self) -> Way {
        match self.destination {
            Some(Destination::Sqlite { way } | Destination::Postgres { way }) => way,
            Some(Destination::Files { .. }) | None => Way::default(),
        }
    }

    /// The kind of files that a run writes. `None` for a database.
    #[must_use]
    pub const fn files(&self) -> Option<FilesFormat> {
        match self.destination {
            Some(Destination::Files { format }) => Some(format),
            Some(Destination::Sqlite { .. } | Destination::Postgres { .. }) | None => None,
        }
    }

    /// True when the tables go to a server.
    #[must_use]
    pub const fn is_on_server(&self) -> bool {
        matches!(self.destination, Some(Destination::Postgres { .. }))
    }

    /// Says what a run does with the rows that the destination has. Without a destination, the recipe gets a database in
    /// one file.
    ///
    /// # Errors
    ///
    /// When the destination is files, which have only one way.
    pub fn set_way(&mut self, way: Way) -> Result<(), NotThere> {
        self.set_destination(match self.destination {
            Some(Destination::Files { .. }) => return Err(NotThere),
            Some(Destination::Postgres { .. }) => Destination::Postgres { way },
            Some(Destination::Sqlite { .. }) | None => Destination::Sqlite { way },
        });
        Ok(())
    }

    /// Says where the tables go. What a person said about the rows of each table was an answer about another
    /// destination or another way, so it goes away.
    pub fn set_destination(&mut self, chosen: Destination) {
        let usual = Destination::Sqlite {
            way: Way::default(),
        };
        if self.destination.unwrap_or(usual) != chosen {
            for table in &mut self.tables {
                table.existing = Existing::default();
            }
        }
        self.destination = Some(chosen);
    }

    /// Says in the words of a person what a table or one of its columns means. An empty text removes it.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_note(
        &mut self,
        table: TableId,
        column: Option<ColumnId>,
        text: &str,
    ) -> Result<(), NotThere> {
        let notes = &mut self.table_mut(table)?.notes;
        let text = text.trim().to_owned();
        let known = notes.iter().position(|note| note.column == column);
        match (known, text.is_empty()) {
            (Some(place), true) => {
                notes.remove(place);
            }
            (Some(place), false) => notes[place].text = text,
            (None, true) => {}
            (None, false) => notes.push(Note { column, text }),
        }
        Ok(())
    }

    /// Says what happens with a row of the database when the files have other values for its key.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_others(&mut self, table: TableId, choice: Others) -> Result<(), NotThere> {
        self.table_mut(table)?.existing.others = Some(choice);
        Ok(())
    }

    /// Says what happens with a value of the database when the cell of the files is empty.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_blanks(&mut self, table: TableId, choice: Blanks) -> Result<(), NotThere> {
        self.table_mut(table)?.existing.blanks = Some(choice);
        Ok(())
    }

    /// Says what happens when one key has different values in the columns that a split moves.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step, or it is another kind of step.
    pub fn set_conflicts(
        &mut self,
        table: TableId,
        step: StepId,
        choice: Conflicts,
    ) -> Result<(), NotThere> {
        match &mut self.step_mut(table, step)?.action {
            Action::Split { conflicts, .. } => {
                *conflicts = Some(choice);
                Ok(())
            }
            _ => Err(NotThere),
        }
    }

    /// The table where a column of a table gets its values. A split only moves columns, so what a person says about
    /// their values must happen before it: the split compares them.
    #[must_use]
    pub fn home(&self, table: TableId, column: ColumnId) -> TableId {
        let mut home = table;
        // A table comes from one that was there before, so this ends. The limit is for a recipe with a circle.
        for _ in 0..self.tables.len() {
            let known = self.tables.iter().find(|known| known.id == home);
            let Some(Input::Split { table, step }) = known.map(|known| &known.input) else {
                break;
            };
            let mut splits = self.tables.iter().filter(|known| known.id == *table);
            let action = splits.find_map(|known| {
                let step = known.steps.iter().find(|known| known.id == *step)?;
                Some(&step.action)
            });
            if !action.is_some_and(|action| columns_of(action).contains(&column)) {
                break;
            }
            home = *table;
        }
        home
    }

    /// The first split of a table.
    fn split_of(&self, table: TableId) -> Option<StepId> {
        let table = self.tables.iter().find(|known| known.id == table)?;
        let mut steps = table.steps.iter();
        let split = steps.find(|step| matches!(step.action, Action::Split { .. }));
        split.map(|step| step.id)
    }

    /// Takes the splits away that lost their key or all of their columns.
    pub(crate) fn unite_empty(&mut self, gone: &impl Fn(&ColumnId) -> bool) -> Vec<StepId> {
        let mut removed = Vec::new();
        loop {
            let is_empty = |step: &&Step| match &step.action {
                Action::Split { key, columns, .. } => columns.is_empty() || key.iter().any(gone),
                _ => false,
            };
            let mut found = self.tables.iter().filter_map(|table| {
                let step = table.steps.iter().find(is_empty)?;
                Some((table.id, step.id))
            });
            let Some((table, step)) = found.next() else {
                return removed;
            };
            match self.unite_split(table, step) {
                Ok(steps) => removed.extend(steps),
                Err(NotThere) => return removed,
            }
        }
    }
}

/// True when a relation goes with the columns that a split moves. The columns of the key are in both tables.
fn moves(relation: &Relation, key: &[ColumnId], columns: &[ColumnId]) -> bool {
    let is_moved = |id: &ColumnId| columns.contains(id);
    let mut all = relation.columns.iter();
    all.all(|id| is_moved(id) || key.contains(id)) && relation.columns.iter().any(is_moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::tests::orders;
    use crate::check::{Checked, Place, Reason, check};
    use crate::ids::ValueId;
    use crate::reading::number::Mark;
    use crate::recipe::{Match, Misfits, NewColumn, Taken, TypeChoice};

    const ORDERS: TableId = TableId(10);
    const ORDER: ColumnId = ColumnId(11);
    const CUSTOMER: ColumnId = ColumnId(12);
    const CITY: ColumnId = ColumnId(13);
    const AMOUNT: ColumnId = ColumnId(14);

    #[test]
    fn a_person_writes_changes_and_removes_what_a_column_means() {
        let mut recipe = flat();
        let says = |recipe: &Recipe| recipe.tables[0].meaning(Some(CITY)).to_owned();
        recipe
            .set_note(ORDERS, Some(CITY), " Where it goes ")
            .expect("a table");
        assert_eq!(says(&recipe), "Where it goes");
        assert_eq!(recipe.tables[0].meaning(None), "");
        recipe
            .set_note(ORDERS, Some(CITY), "Where it ends")
            .expect("a table");
        assert_eq!(says(&recipe), "Where it ends");
        recipe.set_note(ORDERS, Some(CITY), "  ").expect("a table");
        assert_eq!(recipe.tables[0].notes, []);
    }

    /// Orders in one table.
    fn flat() -> Recipe {
        let mut recipe = orders();
        recipe.relations.clear();
        recipe.tables.retain(|table| table.id == ORDERS);
        recipe.tables[0].steps.pop();
        recipe
    }

    fn checked(recipe: &Recipe) -> Checked {
        let checked = check(recipe).expect("the recipe has no faults");
        assert_eq!(checked.broken, []);
        checked
    }

    fn names(recipe: &Recipe) -> Vec<String> {
        let checked = checked(recipe);
        let tables = recipe.tables.iter().map(|table| {
            let columns = checked.tables[&table.id].last.iter();
            let columns: Vec<&str> = columns.map(|column| column.name.as_str()).collect();
            format!("{}: {}", table.name, columns.join(" "))
        });
        tables.collect()
    }

    fn relations(recipe: &Recipe) -> Vec<(u32, u32, u32)> {
        let relations = recipe.relations.iter();
        relations
            .map(|known| (known.from.0, known.columns[0].0, known.to.0))
            .collect()
    }

    fn split(recipe: &mut Recipe, name: &str, key: ColumnId, column: ColumnId) -> TableId {
        recipe
            .split(ORDERS, name.to_owned(), vec![key], vec![column])
            .expect("the columns are there")
    }

    #[test]
    fn a_split_and_its_way_back_are_one_change_each() {
        let mut recipe = flat();
        let before = recipe.clone();
        recipe.tables[0].required.push(CITY);
        let customers = split(&mut recipe, "customers", CUSTOMER, CITY);
        assert_eq!(
            names(&recipe),
            ["orders: order customer amount", "customers: customer city"]
        );
        assert_eq!(relations(&recipe), [(ORDERS.0, CUSTOMER.0, customers.0)]);
        assert_eq!(recipe.tables[1].required, [CUSTOMER, CITY]);
        assert_eq!(recipe.tables[0].required, []);
        let step = recipe.tables[0].steps[1].id;
        let removed = recipe.remove_step(ORDERS, step).expect("a step");
        assert_eq!(removed, []);
        assert_eq!(recipe.tables[0].required, [CITY]);
        recipe.tables[0].required.clear();
        assert_eq!(recipe.tables, before.tables);
        assert_eq!(recipe.relations, []);
        // The key of a table stays there.
        let key = recipe.split(ORDERS, "x".to_owned(), vec![CUSTOMER], vec![ORDER]);
        assert_eq!(key, Err(NotThere));
    }

    #[test]
    fn a_relation_goes_with_its_column() {
        let mut recipe = flat();
        let cities = split(&mut recipe, "cities", CITY, AMOUNT);
        let customers = split(&mut recipe, "customers", CUSTOMER, CITY);
        assert_eq!(
            names(&recipe),
            [
                "orders: order customer",
                "cities: city amount",
                "customers: customer city"
            ]
        );
        assert_eq!(
            relations(&recipe),
            [
                (customers.0, CITY.0, cities.0),
                (ORDERS.0, CUSTOMER.0, customers.0)
            ]
        );
        let order = checked(&recipe).by_relation;
        assert_eq!(order, [cities, customers, ORDERS]);
        let step = recipe.tables[0].steps[2].id;
        recipe.remove_step(ORDERS, step).expect("a step");
        assert_eq!(relations(&recipe), [(ORDERS.0, CITY.0, cities.0)]);
        checked(&recipe);
    }

    #[test]
    fn a_table_that_goes_away_takes_what_needs_it() {
        let mut recipe = flat();
        let customers = split(&mut recipe, "customers", CUSTOMER, AMOUNT);
        // A split of the new table, and a column there that another table takes.
        let copied = NewColumn {
            id: ColumnId(recipe.take_id()),
            name: "copy".to_owned(),
        };
        let action = Action::Copy {
            column: AMOUNT,
            to: copied.clone(),
        };
        recipe.add_step(customers, action).expect("a table");
        let amounts = recipe.split(
            customers,
            "amounts".to_owned(),
            vec![AMOUNT],
            vec![copied.id],
        );
        assert_eq!(names(&recipe).len(), 3);
        let mut other = flat().tables.remove(0);
        other.id = TableId(recipe.take_id());
        other.name = "other".to_owned();
        other.input = Input::Areas {
            areas: vec![recipe.sources[0].areas[0].id],
            columns: vec![crate::recipe::InputColumn {
                id: ColumnId(recipe.take_id()),
                name: "who".to_owned(),
                from: vec![ColumnId(4)],
            }],
        };
        let Input::Areas { columns, .. } = &other.input else {
            return;
        };
        let own = columns[0].id;
        (other.steps, other.key) = (Vec::new(), None);
        let other_id = other.id;
        recipe.tables.push(other);
        let action = Action::Lookup {
            table: customers,
            pairs: vec![Match {
                own,
                other: CUSTOMER,
            }],
            take: vec![Taken {
                from: AMOUNT,
                to: NewColumn {
                    id: ColumnId(recipe.take_id()),
                    name: "amount".to_owned(),
                },
            }],
        };
        recipe.add_step(other_id, action).expect("a table");
        checked(&recipe);
        let step = recipe.tables[0].steps[1].id;
        let removed = recipe.remove_step(ORDERS, step).expect("a step");
        assert_eq!(removed.len(), 3, "the inner split, the copy and the lookup");
        assert_eq!(
            names(&recipe),
            ["orders: order customer city amount", "other: who"]
        );
        assert!(amounts.is_ok() && recipe.relations.is_empty());
    }

    #[test]
    fn what_is_said_about_values_happens_before_the_split() {
        let mut recipe = flat();
        split(&mut recipe, "cities", CITY, AMOUNT);
        let customers = split(&mut recipe, "customers", CUSTOMER, CITY);
        assert_eq!(recipe.home(customers, CITY), ORDERS);
        let integer = TypeChoice::Integer {
            mark: Mark::Point,
            unit: None,
        };
        let typed = recipe.set_type(customers, CITY, integer, Misfits::SetAside);
        let missing = recipe.set_missing(customers, CITY, Some(ValueId(0)));
        let pairs = recipe.replace(customers, CITY, ValueId(0));
        let clean = recipe.add_step(
            customers,
            Action::Fill {
                columns: vec![CITY],
            },
        );
        let added = [typed.ok(), missing.ok().flatten(), pairs.ok(), clean.ok()];
        let steps = &recipe.tables[0].steps;
        let place = |id| steps.iter().position(|step| Some(step.id) == id);
        assert!(
            added
                .iter()
                .all(|id| place(*id).is_some_and(|place| place < 5)),
            "{steps:?}"
        );
        checked(&recipe);
        // The name is only the one of that table.
        recipe
            .rename(customers, CITY, "town".to_owned())
            .expect("a table");
        assert_eq!(names(&recipe)[2], "customers: customer town");
    }

    #[test]
    fn a_split_without_its_columns_goes_away() {
        let mut recipe = flat();
        let to = NewColumn {
            id: ColumnId(recipe.take_id()),
            name: "copy".to_owned(),
        };
        let id = to.id;
        let copy = recipe.add_step(ORDERS, Action::Copy { column: CITY, to });
        split(&mut recipe, "customers", CUSTOMER, id);
        checked(&recipe);
        let removed = recipe.remove_step(ORDERS, copy.expect("a table"));
        assert_eq!(removed.map(|steps| steps.len()), Ok(1));
        assert_eq!(names(&recipe), ["orders: order customer city amount"]);
    }

    #[test]
    fn a_choice_that_breaks_a_key_waits() {
        let mut recipe = flat();
        let cities = split(&mut recipe, "cities", CITY, AMOUNT);
        let relation = recipe.relations[0].id;
        let at = |recipe: &Recipe| check(recipe).expect("no faults").broken;
        recipe
            .set_without_partner(relation, WithoutPartner::Empty)
            .expect("a relation");
        assert_eq!(at(&recipe), []);
        recipe.tables[0].required.push(CITY);
        let fault = |reason| crate::check::Fault {
            place: Place::Relation(relation),
            reason,
        };
        assert_eq!(at(&recipe), [fault(Reason::Partner)]);
        recipe
            .set_without_partner(relation, WithoutPartner::Add)
            .expect("a relation");
        assert_eq!(at(&recipe), []);
        recipe.tables[1].required.push(AMOUNT);
        assert_eq!(at(&recipe), [fault(Reason::Partner)]);
        // Two tables that refer to each other cannot be saved in any order.
        recipe.relate(cities, vec![CITY], cities).expect("tables");
        let faults = check(&recipe).expect_err("a circle");
        assert!(faults.iter().all(|fault| fault.reason == Reason::Circle));
    }

    #[test]
    fn another_way_forgets_the_answers_of_the_old_one() {
        let mut recipe = flat();
        let table = recipe.tables[0].id;
        recipe.set_way(Way::Add).expect("a database");
        recipe.set_others(table, Others::Keep).expect("a table");
        recipe.set_blanks(table, Blanks::Empty).expect("a table");
        recipe.set_way(Way::Add).expect("a database");
        assert!(!recipe.tables[0].existing.is_open());
        recipe.set_way(Way::Update).expect("a database");
        assert!(recipe.tables[0].existing.is_open());
        let expected = Destination::Sqlite { way: Way::Update };
        assert_eq!(recipe.destination, Some(expected));
    }

    #[test]
    fn a_server_stays_a_server_with_another_way() {
        let mut recipe = flat();
        recipe.set_destination(Destination::Postgres { way: Way::Replace });
        recipe.set_way(Way::Add).expect("a database");
        assert!(recipe.is_on_server());
        assert_eq!(recipe.way(), Way::Add);
        let text = serde_json::to_string(&recipe.destination).expect("a destination");
        assert_eq!(text, r#"{"type":"postgres","way":"add"}"#);
    }

    #[test]
    fn files_have_no_way_and_do_not_become_a_database_alone() {
        let mut recipe = flat();
        let table = recipe.tables[0].id;
        recipe.set_way(Way::Add).expect("a database");
        recipe.set_others(table, Others::Keep).expect("a table");
        let files = Destination::Files {
            format: FilesFormat::Csv,
        };
        recipe.set_destination(files);
        assert!(recipe.tables[0].existing.is_open());
        assert_eq!(recipe.way(), Way::Replace);
        assert_eq!(recipe.files(), Some(FilesFormat::Csv));
        assert_eq!(recipe.set_way(Way::Add), Err(NotThere));
        assert_eq!(recipe.destination, Some(files));
        let text = serde_json::to_string(&files).expect("a text");
        assert_eq!(text, r#"{"type":"files","format":"csv"}"#);
    }
}
