//! What the databases of a project say about the keys and the relations of its tables. It is only evidence: the rows
//! decide if it is true.

use crate::files::FoundArea;
use crate::tables::Areas;
use ds_recipe::ids::{AreaId, ColumnId, TableId};
use ds_recipe::recipe::{Area, Input, InputColumn, Recipe, Source, Table};
use serde::Serialize;

/// Columns that a database declares as a reference to another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct DeclaredReference {
    /// The table with the columns.
    pub table: TableId,
    /// The columns.
    pub columns: Vec<ColumnId>,
    /// The other table.
    pub to: TableId,
    /// Its columns, in the same order.
    pub key: Vec<ColumnId>,
}

/// A table of the recipe that has the rows of one table of a file and no others. With the rows of two tables, what each
/// one says about its key is no longer true.
struct Alone<'a> {
    table: TableId,
    columns: &'a [InputColumn],
    source: &'a Source,
    area: &'a Area,
    found: &'a FoundArea,
}

impl<'a> Alone<'a> {
    fn of(recipe: &'a Recipe, areas: &'a Areas, table: &'a Table) -> Option<Self> {
        let Input::Areas {
            areas: ids,
            columns,
        } = &table.input
        else {
            return None;
        };
        let [id] = ids.as_slice() else {
            return None;
        };
        let (source, area) = area(recipe, *id)?;
        Some(Self {
            table: table.id,
            columns,
            source,
            area,
            found: areas.files.get(id)?,
        })
    }

    /// The columns of the table for some places of the file. Nothing when the table does not have all of them.
    fn columns(&self, places: &[usize]) -> Option<Vec<ColumnId>> {
        let column = |place: &usize| {
            let mut known = self.area.columns.iter().zip(&self.found.places);
            let (column, _) = known.find(|(_, found)| **found == Some(*place))?;
            let mut columns = self.columns.iter();
            let column = columns.find(|own| own.from.contains(&column.id))?;
            Some(column.id)
        };
        places.iter().map(column).collect()
    }

    /// The same for headers of the file.
    fn named(&self, headers: &[String]) -> Option<Vec<ColumnId>> {
        let known = &self.found.loaded.columns;
        let place = |header| known.iter().position(|known| known == header);
        let places: Option<Vec<usize>> = headers.iter().map(place).collect();
        self.columns(&places?)
    }
}

fn area(recipe: &Recipe, id: AreaId) -> Option<(&Source, &Area)> {
    let areas = recipe.sources.iter();
    let mut areas = areas.flat_map(|source| source.areas.iter().map(move |area| (source, area)));
    areas.find(|(_, area)| area.id == id)
}

/// The columns that a database declares as the key of a table. Empty when there are none.
pub(crate) fn key(recipe: &Recipe, areas: &Areas, table: &Table) -> Vec<ColumnId> {
    let alone = Alone::of(recipe, areas, table);
    let key = alone.and_then(|alone| alone.columns(&alone.found.loaded.links.key));
    key.unwrap_or_default()
}

/// The references that the databases declare between the tables of the recipe.
pub(crate) fn references(recipe: &Recipe, areas: &Areas) -> Vec<DeclaredReference> {
    let tables = recipe.tables.iter();
    let tables: Vec<Alone<'_>> = tables
        .filter_map(|table| Alone::of(recipe, areas, table))
        .collect();
    let mut found = Vec::new();
    for from in &tables {
        for link in &from.found.loaded.links.references {
            let mut others = tables.iter();
            let to = others.find(|other| {
                other.source.id == from.source.id
                    && other.found.loaded.sheet.as_deref() == Some(link.sheet.as_str())
            });
            let Some(to) = to else {
                continue;
            };
            if let (Some(columns), Some(key)) = (from.columns(&link.columns), to.named(&link.to)) {
                found.push(DeclaredReference {
                    table: from.table,
                    columns,
                    to: to.table,
                    key,
                });
            }
        }
    }
    found
}
