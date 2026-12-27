//! What the databases and the JSON files of a project say about the keys and the relations of its tables. It is only
//! evidence: the rows decide if it is true.

use crate::files::FoundArea;
use crate::tables::Areas;
use ds_recipe::ids::{AreaId, ColumnId, TableId};
use ds_recipe::recipe::{Area, Input, InputColumn, Recipe, Source, Table};
use serde::Serialize;

/// Columns that a file declares as a reference to another table.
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

/// The rows that a table of the recipe has from one table of a file.
struct Part<'a> {
    table: TableId,
    columns: &'a [InputColumn],
    source: &'a Source,
    area: &'a Area,
    found: &'a FoundArea,
}

impl<'a> Part<'a> {
    /// All parts of a table. Empty when one of them is not there.
    fn all(recipe: &'a Recipe, areas: &'a Areas, table: &'a Table) -> Vec<Self> {
        let Input::Areas {
            areas: ids,
            columns,
        } = &table.input
        else {
            return Vec::new();
        };
        let part = |id: &AreaId| {
            let (source, area) = area(recipe, *id)?;
            Some(Self {
                table: table.id,
                columns,
                source,
                area,
                found: areas.files.get(id)?,
            })
        };
        let parts: Option<Vec<Self>> = ids.iter().map(part).collect();
        parts.unwrap_or_default()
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

/// The columns that the files declare as the key of a table. Empty when there are none, or when the files do not say
/// the same.
pub(crate) fn key(recipe: &Recipe, areas: &Areas, table: &Table) -> Vec<ColumnId> {
    let parts = Part::all(recipe, areas, table).into_iter();
    let mut keys = parts.map(|part| part.columns(&part.found.loaded.links.key));
    let first = keys.next().flatten().unwrap_or_default();
    if keys.all(|key| key.as_ref() == Some(&first)) {
        first
    } else {
        Vec::new()
    }
}

/// The references between the tables of the recipe that all files of a table declare.
pub(crate) fn references(recipe: &Recipe, areas: &Areas) -> Vec<DeclaredReference> {
    let tables = recipe.tables.iter();
    let tables: Vec<Vec<Part<'_>>> = tables
        .map(|table| Part::all(recipe, areas, table))
        .collect();
    let of_part = |from: &Part<'_>| -> Vec<DeclaredReference> {
        let links = from.found.loaded.links.references.iter();
        let found = links.filter_map(|link| {
            let to = tables.iter().flatten().find(|other| {
                other.source.id == from.source.id
                    && other.found.loaded.sheet.as_deref().unwrap_or_default() == link.sheet
            })?;
            Some(DeclaredReference {
                table: from.table,
                columns: from.columns(&link.columns)?,
                to: to.table,
                key: to.named(&link.to)?,
            })
        });
        found.collect()
    };
    let of_table = |parts: &Vec<Part<'_>>| {
        let mut parts = parts.iter().map(of_part);
        let mut found = parts.next().unwrap_or_default();
        for other in parts {
            found.retain(|reference| other.contains(reference));
        }
        found
    };
    tables.iter().flat_map(of_table).collect()
}
