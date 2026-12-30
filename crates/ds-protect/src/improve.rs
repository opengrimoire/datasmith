//! The search for the smallest loss that makes every group of people large enough.
//!
//! Each column that describes a person has a ladder. Its first step is the column as the copy has it now. Each next
//! step only puts groups of the step before together, and on the last step the column says nothing. A point is one
//! step for each column. A point that is not lower in any column never has more people in small groups, so every point
//! under a failed one fails too.
//!
//! This is the search over the whole lattice of El Emam and others, "A globally optimal k-anonymity method for the
//! de-identification of health data" (2009), with the loss that they recommend: the non-uniform entropy. The same value
//! always becomes the same value, because a column has one method.

use std::collections::{BTreeMap, HashMap};

/// The descriptions that a search can look at, over all its tries.
pub const WORK: u64 = 60_000_000;
/// The points of a lattice that is searched completely.
const POINTS: usize = 50_000;
/// The points that the complete search can try.
const TRIES: usize = 1_500;

/// The steps of one column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ladder {
    /// For each step, the group of each value.
    steps: Vec<Vec<u32>>,
}

impl Ladder {
    /// A ladder with its first step: the group of each value as the copy has it now.
    #[must_use]
    pub fn new(now: Vec<u32>) -> Self {
        Self { steps: vec![now] }
    }

    /// Adds a step, and says whether it did. A step that divides a group of the last one is not a step up, and a step
    /// that changes nothing is none.
    pub fn add(&mut self, step: Vec<u32>) -> bool {
        let Some(last) = self.steps.last() else {
            return false;
        };
        if last.len() != step.len() {
            return false;
        }
        let mut above: HashMap<u32, u32> = HashMap::new();
        let mut is_new = false;
        for (under, over) in last.iter().zip(&step) {
            if *above.entry(*under).or_insert(*over) != *over {
                return false;
            }
        }
        let mut groups: HashMap<u32, u32> = HashMap::new();
        for (under, over) in &above {
            is_new |= *groups.entry(*over).or_insert(*under) != *under;
        }
        if is_new {
            self.steps.push(step);
        }
        is_new
    }

    /// The number of its steps.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.steps.len()
    }

    /// True when it has no step. A ladder always has its first one.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    fn group(&self, step: usize, value: u32) -> u32 {
        let groups = self.steps.get(step);
        let group = groups.and_then(|groups| groups.get(usize::try_from(value).ok()?));
        group.copied().unwrap_or(u32::MAX)
    }

    /// What each step loses: for each person, the binary logarithm of how many times more people have their group than
    /// had it on the first step. `people` has the people of each value. The groups are added in their order, so the
    /// same descriptions always give the same number.
    fn lost(&self, people: &[u64]) -> Vec<f64> {
        let sizes = |step: usize| {
            let mut sizes: BTreeMap<u32, u64> = BTreeMap::new();
            for (value, count) in (0..).zip(people) {
                *sizes.entry(self.group(step, value)).or_default() += count;
            }
            sizes
        };
        let first = sizes(0);
        let steps = 0..self.steps.len();
        steps
            .map(|step| {
                let now = sizes(step);
                let mut above: HashMap<u32, u32> = HashMap::new();
                for value in (0..).take(people.len()) {
                    above.insert(self.group(0, value), self.group(step, value));
                }
                let lost = first.iter().filter(|(_, count)| **count > 0);
                lost.map(|(group, &count)| {
                    let whole = above.get(group).and_then(|over| now.get(over));
                    let whole = whole.copied().unwrap_or(count);
                    count as f64 * (whole as f64 / count as f64).log2()
                })
                .sum()
            })
            .collect()
    }
}

/// A change that the search offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// The step of each column.
    pub steps: Vec<usize>,
    /// The people that are still in a small group.
    pub small: u64,
    /// What it loses: for each column the part of what it said, from 0 to 1, and all columns together.
    pub loss: f64,
}

/// What a search found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// All people.
    pub people: u64,
    /// The people in a small group now.
    pub now: u64,
    /// The people in a small group when only one column goes to one of its steps, for each column and step. A step that
    /// the search could not try has none.
    pub alone: Vec<Vec<Option<u64>>>,
    /// What each step of each column loses, from 0 for the first step to 1 for the last one.
    pub losses: Vec<Vec<f64>>,
    /// The smallest loss with nobody in a small group. There is none when the last steps do not reach it either.
    pub whole: Option<Offer>,
    /// The smallest loss when some people can be left out. There is one only when it loses less than the other.
    pub nearly: Option<Offer>,
    /// False when the search ended before it tried everything, so a smaller loss can exist.
    pub is_complete: bool,
}

/// Looks for the smallest loss. A row has the value of each column and the number of people with this description.
/// A group of fewer people than `group` is small. `can_leave` people can be left out of the copy.
#[must_use]
pub fn search(ladders: &[Ladder], rows: &[(Vec<u32>, u64)], group: u64, can_leave: u64) -> Found {
    let mut search = Search::new(ladders, rows, group, WORK);
    search.find(can_leave)
}

struct Search<'a> {
    ladders: &'a [Ladder],
    rows: &'a [(Vec<u32>, u64)],
    group: u64,
    /// The loss of each step of each column, from 0 to 1.
    losses: Vec<Vec<f64>>,
    known: HashMap<Vec<usize>, u64>,
    work: u64,
    is_complete: bool,
}

impl<'a> Search<'a> {
    fn new(ladders: &'a [Ladder], rows: &'a [(Vec<u32>, u64)], group: u64, work: u64) -> Self {
        let losses = ladders.iter().enumerate().map(|(column, ladder)| {
            let mut people: Vec<u64> = Vec::new();
            for (values, count) in rows {
                let value = values.get(column).copied().unwrap_or(0);
                let value = usize::try_from(value).unwrap_or(usize::MAX);
                if people.len() <= value {
                    people.resize(value.saturating_add(1), 0);
                }
                if let Some(known) = people.get_mut(value) {
                    *known += count;
                }
            }
            let lost = ladder.lost(&people);
            let most = lost.last().copied().unwrap_or(0.0);
            let part = |lost: f64| if most > 0.0 { lost / most } else { 0.0 };
            lost.into_iter().map(part).collect()
        });
        Self {
            ladders,
            rows,
            group,
            losses: losses.collect(),
            known: HashMap::new(),
            work,
            is_complete: true,
        }
    }

    fn find(&mut self, can_leave: u64) -> Found {
        let people = self.rows.iter().map(|(_, count)| count).sum();
        let first = vec![0; self.ladders.len()];
        let now = self.small(&first).unwrap_or(people);
        let mut alone = Vec::with_capacity(self.ladders.len());
        for (column, ladder) in self.ladders.iter().enumerate() {
            let steps = (0..ladder.len()).map(|step| {
                let mut point = first.clone();
                point[column] = step;
                self.small(&point)
            });
            alone.push(steps.collect());
        }
        let whole = self.least(0);
        let nearly = match can_leave {
            0 => None,
            _ => self.least(can_leave),
        };
        let is_lighter = |nearly: &Offer| {
            let whole = whole.as_ref();
            whole.is_none_or(|whole| nearly.loss < whole.loss && nearly.small > 0)
        };
        Found {
            people,
            now,
            alone,
            losses: self.losses.clone(),
            nearly: nearly.filter(is_lighter),
            whole,
            is_complete: self.is_complete,
        }
    }

    /// The people in small groups at a point, or `None` when the search has no work left.
    fn small(&mut self, point: &[usize]) -> Option<u64> {
        if let Some(known) = self.known.get(point) {
            return Some(*known);
        }
        let cost = u64::try_from(self.rows.len()).unwrap_or(u64::MAX).max(1);
        if self.work < cost {
            self.is_complete = false;
            return None;
        }
        self.work -= cost;
        let mut sizes: HashMap<Vec<u32>, u64> = HashMap::with_capacity(self.rows.len());
        let mut groups = Vec::with_capacity(point.len());
        for (values, count) in self.rows {
            groups.clear();
            let columns = self.ladders.iter().zip(point).zip(values);
            groups.extend(columns.map(|((ladder, step), value)| ladder.group(*step, *value)));
            match sizes.get_mut(&groups) {
                Some(size) => *size += count,
                None => {
                    sizes.insert(groups.clone(), *count);
                }
            }
        }
        let small = sizes.values().filter(|size| **size < self.group).sum();
        self.known.insert(point.to_vec(), small);
        Some(small)
    }

    fn loss(&self, point: &[usize]) -> f64 {
        let columns = self.losses.iter().zip(point);
        columns
            .map(|(losses, step)| losses.get(*step).copied().unwrap_or(1.0))
            .sum()
    }

    /// The smallest loss that leaves at most `allowed` people in small groups.
    fn least(&mut self, allowed: u64) -> Option<Offer> {
        let reached = self.climb(allowed)?;
        let reached = self.descend(reached, allowed);
        let best = self.lower(&reached, allowed).unwrap_or(reached);
        Some(Offer {
            small: self.small(&best)?,
            loss: self.loss(&best),
            steps: best,
        })
    }

    /// Goes up from the first steps, each time by the step that takes the most people out of small groups for its loss.
    fn climb(&mut self, allowed: u64) -> Option<Vec<usize>> {
        let mut point = vec![0; self.ladders.len()];
        let mut small = self.small(&point)?;
        while small > allowed {
            let mut best: Option<((f64, f64), usize, u64)> = None;
            for column in 0..point.len() {
                let step = point[column] + 1;
                if step >= self.ladders[column].len() {
                    continue;
                }
                point[column] = step;
                let after = self.small(&point);
                point[column] = step - 1;
                let after = after?;
                let losses = &self.losses[column];
                let price = (losses[step] - losses[step - 1]).max(f64::EPSILON);
                let worth = (small.saturating_sub(after) as f64 / price, -price);
                let is_better = best.as_ref().is_none_or(|(known, ..)| {
                    worth
                        .0
                        .total_cmp(&known.0)
                        .then(worth.1.total_cmp(&known.1))
                        .is_gt()
                });
                if is_better {
                    best = Some((worth, column, after));
                }
            }
            let (_, column, after) = best?;
            point[column] += 1;
            small = after;
        }
        Some(point)
    }

    /// Takes back every step that was not needed, the ones with the largest loss first.
    fn descend(&mut self, mut point: Vec<usize>, allowed: u64) -> Vec<usize> {
        loop {
            let mut columns: Vec<usize> = (0..point.len())
                .filter(|&column| point[column] > 0)
                .collect();
            let saved = |column: &usize| {
                let (losses, step) = (&self.losses[*column], point[*column]);
                losses[step] - losses[step - 1]
            };
            columns.sort_by(|left, right| saved(right).total_cmp(&saved(left)));
            let mut is_lower = false;
            for column in columns {
                point[column] -= 1;
                if self.small(&point).is_some_and(|small| small <= allowed) {
                    is_lower = true;
                } else {
                    point[column] += 1;
                }
            }
            if !is_lower {
                return point;
            }
        }
    }

    /// Tries every point that loses less than a known one, from the smallest loss. The first one that reaches the group
    /// size has the smallest loss of all. `None` when no point is better, or the lattice is too large to try.
    fn lower(&mut self, reached: &[usize], allowed: u64) -> Option<Vec<usize>> {
        let sizes: Vec<usize> = self.ladders.iter().map(Ladder::len).collect();
        let all = sizes
            .iter()
            .try_fold(1_usize, |all, size| all.checked_mul(*size));
        if all.is_none_or(|all| all > POINTS) {
            self.is_complete = false;
            return None;
        }
        let limit = self.loss(reached);
        let mut points: Vec<(f64, Vec<usize>)> = Vec::new();
        let mut point = vec![0; sizes.len()];
        loop {
            let loss = self.loss(&point);
            if loss < limit {
                points.push((loss, point.clone()));
            }
            let mut column = 0;
            while let Some(step) = point.get_mut(column) {
                *step += 1;
                if *step < sizes[column] {
                    break;
                }
                *step = 0;
                column += 1;
            }
            if column == point.len() {
                break;
            }
        }
        points.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
        let mut failed: Vec<Vec<usize>> = Vec::new();
        for (_, point) in points {
            let is_under =
                |over: &Vec<usize>| point.iter().zip(over).all(|(own, over)| own <= over);
            if failed.iter().any(is_under) {
                continue;
            }
            if failed.len() >= TRIES {
                self.is_complete = false;
                return None;
            }
            match self.small(&point) {
                Some(small) if small <= allowed => return Some(point),
                Some(_) => failed.push(point),
                None => return None,
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Ladder, Search, WORK, search};

    fn ladder(steps: &[&[u32]]) -> Ladder {
        let mut ladder = Ladder::new(steps[0].to_vec());
        for step in &steps[1..] {
            assert!(ladder.add(step.to_vec()), "{step:?}");
        }
        ladder
    }

    #[test]
    fn a_step_only_puts_groups_together() {
        let mut ladder = Ladder::new(vec![0, 0, 1, 2]);
        // It divides the first group.
        assert!(!ladder.add(vec![0, 1, 1, 1]));
        // It changes only the names of the groups.
        assert!(!ladder.add(vec![7, 7, 8, 9]));
        assert!(!ladder.add(vec![0, 0, 0]));
        assert!(ladder.add(vec![0, 0, 0, 2]));
        assert!(ladder.add(vec![0, 0, 0, 0]));
        assert_eq!(ladder.len(), 3);
    }

    #[test]
    fn the_loss_is_the_one_of_the_method_that_it_follows() {
        // The example of the article: without the gender, 50 and 950 people lose 286, and 500 and 500 lose 1,000.
        let gender = ladder(&[&[0, 1], &[0, 0]]);
        let rounded = |people: &[u64]| gender.lost(people)[1].round();
        assert_eq!(gender.lost(&[50, 950])[0], 0.0);
        assert_eq!(rounded(&[50, 950]), 286.0);
        assert_eq!(rounded(&[500, 500]), 1_000.0);
    }

    /// Ages from 0 to 7 in groups of one, two, four and all, and four cities with two regions.
    fn ladders() -> Vec<Ladder> {
        let age = ladder(&[
            &[0, 1, 2, 3, 4, 5, 6, 7],
            &[0, 0, 1, 1, 2, 2, 3, 3],
            &[0, 0, 0, 0, 1, 1, 1, 1],
            &[0; 8],
        ]);
        let city = ladder(&[&[0, 1, 2, 3], &[0, 0, 1, 1], &[0; 4]]);
        vec![age, city]
    }

    /// Descriptions with a number of people that follows from their place, so that no two tests need a file.
    fn rows(seed: u64, most: u64) -> Vec<(Vec<u32>, u64)> {
        let mut rows = Vec::new();
        let mut state = seed;
        for age in 0..8 {
            for city in 0..4 {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let people = (state >> 33) % (most + 1);
                if people > 0 {
                    rows.push((vec![age, city], people));
                }
            }
        }
        rows
    }

    #[test]
    fn the_offer_has_the_smallest_loss_of_all_points_that_reach_the_group_size() {
        let ladders = ladders();
        for seed in 0..40 {
            let rows = rows(seed, 4);
            let found = search(&ladders, &rows, 3, 2);
            assert!(found.is_complete);
            let mut all = Search::new(&ladders, &rows, 3, WORK);
            let mut best: [Option<f64>; 2] = [None, None];
            for age in 0..4 {
                for city in 0..3 {
                    let point = [age, city];
                    let (small, loss) = (all.small(&point).unwrap(), all.loss(&point));
                    for (allowed, best) in [0, 2].into_iter().zip(&mut best) {
                        if small <= allowed && best.is_none_or(|best| loss < best) {
                            *best = Some(loss);
                        }
                    }
                }
            }
            let whole = found
                .whole
                .as_ref()
                .expect("the last steps always reach it");
            assert_eq!((whole.small, Some(whole.loss)), (0, best[0]), "seed {seed}");
            match &found.nearly {
                Some(nearly) => {
                    assert_eq!(Some(nearly.loss), best[1], "seed {seed}");
                    assert!(nearly.small > 0 && nearly.small <= 2 && nearly.loss < whole.loss);
                }
                // Leaving people out is offered only when it loses less.
                None => assert!(
                    best[1] >= best[0] || all.small(&[0, 0]) == Some(0),
                    "seed {seed}"
                ),
            }
            assert_eq!(found.alone[0][0], Some(found.now));
            assert_eq!(found.alone.iter().map(Vec::len).collect::<Vec<_>>(), [4, 3]);
        }
    }

    #[test]
    fn one_person_far_from_the_others_is_left_out_and_the_others_keep_their_ages() {
        let ladders = ladders();
        // Ten people for each age up to 3 in the first city, and one person of age 7 in the last city.
        let mut rows: Vec<(Vec<u32>, u64)> = (0..4).map(|age| (vec![age, 0], 10)).collect();
        rows.push((vec![7, 3], 1));
        let found = search(&ladders, &rows, 5, 1);
        assert_eq!((found.people, found.now), (41, 1));
        let whole = found.whole.expect("without both columns it is reached");
        assert_eq!((whole.steps, whole.small), (vec![3, 2], 0));
        let nearly = found.nearly.expect("it loses nothing");
        assert_eq!(
            (nearly.steps, nearly.small, nearly.loss),
            (vec![0, 0], 1, 0.0)
        );
        // Each column alone does not help the person.
        assert_eq!(found.alone[0], [Some(1), Some(1), Some(1), Some(1)]);
    }

    #[test]
    fn fewer_people_than_a_group_have_no_solution() {
        let rows = vec![(vec![0, 0], 2), (vec![5, 2], 1)];
        let found = search(&ladders(), &rows, 5, 0);
        assert_eq!((found.now, found.whole, found.nearly), (3, None, None));
        assert!(found.is_complete);
    }

    #[test]
    fn a_search_without_work_left_says_that_it_is_not_complete() {
        let (ladders, rows) = (ladders(), rows(3, 4));
        let mut search = Search::new(&ladders, &rows, 3, 40);
        let found = search.find(0);
        assert!(!found.is_complete);
        assert_eq!(found.whole, None);
        assert_eq!(found.alone[1][2], None);
    }
}
