//! The names of the columns that the app makes for the lists of a file, such as the number of a row or its place.

use crate::files::LoadedLink;
use crate::propose::{Added, Chosen, Draft};
use ds_import::json::{PLACE, ROW, VALUE};
use ds_recipe::ids::ColumnId;
use ds_recipe::names::Names;
use ds_recipe::recipe::{FileFormat, Input, InputColumn, Recipe};
use ds_recipe::words::words;
use std::collections::BTreeMap;

/// How the made columns are called, in the language of the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListNames {
    /// What names a row.
    pub id: String,
    /// The place of a row in its list.
    pub place: String,
    /// A value that is alone in a list.
    pub value: String,
}

impl Default for ListNames {
    fn default() -> Self {
        Self {
            id: "id".to_owned(),
            place: "place".to_owned(),
            value: "value".to_owned(),
        }
    }
}

impl Draft {
    /// Gives the made columns of the new tables names that say what they have. The columns of the file keep theirs.
    pub fn name_lists(
        &self,
        recipe: &mut Recipe,
        chosen: &[Chosen],
        added: &Added,
        names: &ListNames,
    ) {
        // Every column of another file has a name of its own.
        if !matches!(self.format, FileFormat::Json { .. }) {
            return;
        }
        let table_of = |sheet: &str| {
            let mut pairs = added.tables.iter().zip(chosen);
            let is_it = |chosen: &Chosen| {
                let draft = self.tables.get(chosen.table);
                draft
                    .is_some_and(|draft| draft.loaded.sheet.as_deref().unwrap_or_default() == sheet)
            };
            let ((id, _, _), _) = pairs.find(|(_, chosen)| is_it(chosen))?;
            let table = recipe.tables.iter().find(|table| table.id == *id)?;
            Some(table.name.clone())
        };
        let mut found = Vec::new();
        for ((id, area, _), chosen) in added.tables.iter().zip(chosen) {
            let Some(draft) = self.tables.get(chosen.table) else {
                continue;
            };
            let mut areas = recipe.sources.iter().flat_map(|source| &source.areas);
            let Some(area) = areas.find(|known| known.id == *area) else {
                continue;
            };
            let loaded = &draft.loaded;
            let made = self.places(loaded).into_iter().enumerate();
            let made = made.filter_map(|(column, place)| {
                let mut links = loaded.links.references.iter();
                let link = links.find(|link| link.columns == [place]);
                let name = match (link, loaded.columns.get(place)?.as_str()) {
                    (Some(link), _) => name_of_link(link, table_of(&link.sheet), names)?,
                    (None, ROW) => names.id.clone(),
                    (None, PLACE) => names.place.clone(),
                    (None, VALUE) => names.value.clone(),
                    (None, _) => return None,
                };
                let column = area.columns.get(column)?;
                Some((column.id, (loaded.columns[place].clone(), name)))
            });
            let made: BTreeMap<ColumnId, (String, String)> = made.collect();
            found.push((*id, made));
        }
        for (id, made) in found {
            let table = recipe.tables.iter_mut().find(|table| table.id == id);
            let Some(Input::Areas { columns, .. }) = table.map(|table| &mut table.input) else {
                continue;
            };
            // A column that was there has another name already.
            let name = |column: &InputColumn| {
                let mut made = column.from.iter().filter_map(|id| made.get(id));
                let (header, name) = made.next()?;
                (column.name == *header).then(|| name.clone())
            };
            let mut used = Names::default();
            let others = columns.iter().filter(|column| name(column).is_none());
            others.for_each(|column| used.take(&column.name));
            for column in columns {
                if let Some(name) = name(column) {
                    column.name = used.make(&name);
                }
            }
        }
    }
}

/// What a column is called that refers to another table: `orders id`, or the name of the other column when that says
/// more than one word, such as `customer code`.
fn name_of_link(link: &LoadedLink, table: Option<String>, names: &ListNames) -> Option<String> {
    let [to] = &link.to[..] else {
        return None;
    };
    let to = if to == ROW { &names.id } else { to };
    if words(to).len() > 1 {
        return Some(to.clone());
    }
    let table = table.unwrap_or_else(|| link.sheet.clone());
    Some(format!("{table} {to}"))
}
