//! Undo and redo. A state of the project is its recipe, because a value never changes under its id.

use ds_recipe::recipe::Recipe;
use std::sync::Arc;

/// States that can be undone. The oldest ones are forgotten.
const MOST: usize = 200;

/// The current recipe, with the ones before and after it.
#[derive(Clone, Debug)]
pub struct History {
    before: Vec<Arc<Recipe>>,
    now: Arc<Recipe>,
    after: Vec<Arc<Recipe>>,
}

impl History {
    /// Starts with a recipe.
    #[must_use]
    pub fn new(recipe: Recipe) -> Self {
        Self {
            before: Vec::new(),
            now: Arc::new(recipe),
            after: Vec::new(),
        }
    }

    /// The current recipe.
    #[must_use]
    pub const fn now(&self) -> &Arc<Recipe> {
        &self.now
    }

    /// True when there is something to undo.
    #[must_use]
    pub const fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    /// True when there is something to redo.
    #[must_use]
    pub const fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }

    /// Adds a new state. What was undone cannot come back after it.
    pub fn add(&mut self, recipe: Recipe) {
        if *self.now == recipe {
            return;
        }
        let old = std::mem::replace(&mut self.now, Arc::new(recipe));
        self.before.push(old);
        self.after.clear();
        if self.before.len() > MOST {
            self.before.remove(0);
        }
    }

    /// Goes one state back.
    pub fn undo(&mut self) -> bool {
        Self::step(&mut self.before, &mut self.now, &mut self.after)
    }

    /// Goes one state forward again.
    pub fn redo(&mut self) -> bool {
        Self::step(&mut self.after, &mut self.now, &mut self.before)
    }

    fn step(from: &mut Vec<Arc<Recipe>>, now: &mut Arc<Recipe>, to: &mut Vec<Arc<Recipe>>) -> bool {
        let Some(mut next) = from.pop() else {
            return false;
        };
        // An id that was given stays used, also when the step that got it was undone.
        if next.next_id < now.next_id {
            Arc::make_mut(&mut next).next_id = now.next_id;
        }
        to.push(std::mem::replace(now, next));
        true
    }

    /// All states, to know which values are still needed.
    pub fn states(&self) -> impl Iterator<Item = &Recipe> {
        self.before
            .iter()
            .chain(std::iter::once(&self.now))
            .chain(&self.after)
            .map(AsRef::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::{History, MOST};
    use ds_recipe::ids::ProjectId;
    use ds_recipe::recipe::Recipe;

    fn named(history: &History, name: &str) -> Recipe {
        let mut recipe = Recipe::clone(history.now());
        name.clone_into(&mut recipe.name);
        recipe
    }

    #[test]
    fn undo_and_redo_give_the_same_states() {
        let mut history = History::new(Recipe::new(ProjectId(1), "a".to_owned()));
        assert!(!history.undo() && !history.redo());
        history.add(named(&history, "b"));
        history.add(named(&history, "b"));
        history.add(named(&history, "c"));
        assert!(history.undo() && history.undo() && !history.can_undo());
        assert_eq!(history.now().name, "a");
        assert!(history.redo());
        assert_eq!(history.now().name, "b");
        history.add(named(&history, "d"));
        assert!(!history.can_redo());
        assert!(history.undo());
        assert_eq!(history.now().name, "b");
    }

    #[test]
    fn an_id_is_not_given_two_times() {
        let mut history = History::new(Recipe::new(ProjectId(1), "a".to_owned()));
        let mut recipe = named(&history, "b");
        assert_eq!(recipe.take_id(), 1);
        history.add(recipe);
        history.undo();
        assert_eq!(history.now().next_id, 2);
    }

    #[test]
    fn it_forgets_the_oldest_states() {
        let mut history = History::new(Recipe::new(ProjectId(1), "0".to_owned()));
        for index in 1..=MOST + 5 {
            history.add(named(&history, &index.to_string()));
        }
        while history.undo() {}
        assert_eq!(history.now().name, "5");
    }
}
