//! The result cache of `PyCalls` (feature 021, research R-06), one per registered function.
//!
//! Entries are keyed by the exact bits of the explicit arguments, and carry the reads the call
//! made through element views. A lookup re-reads those through the current `Reader` and hits
//! only if every value is unchanged, so a cached result is the one the function would give.
//!
//! **Locking invariant**: the `Mutex` around a `Cache` is never held while calling Python,
//! taking the interpreter lock, or calling the `Reader`. Re-reading can evaluate other bound
//! properties, which may call Python on this same thread, and so come back here.

use fairyflow_core::ElementId;
use fairyflow_core::Reader;
use fairyflow_core::expr::{EvalValue, Problem};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Entries kept per function in the editor.
pub const CAPACITY: usize = 4096;

/// A value as the cache compares it: exact bits, elements by id.
#[derive(Debug, Clone, PartialEq)]
pub enum Bits {
    Number(u64),
    Point(u64, u64),
    Color([u8; 4]),
    Bool(bool),
    Str(String),
    Element(Option<ElementId>),
    /// Anything else a read can give (a part or a box); compared by its debug form.
    Other(String),
}

pub fn bits(value: &EvalValue, reader: &dyn Reader) -> Bits {
    match value {
        EvalValue::Number(n) => Bits::Number(n.to_bits()),
        EvalValue::Point(x, y) => Bits::Point(x.to_bits(), y.to_bits()),
        EvalValue::Color(c) => Bits::Color(c.rgba8()),
        EvalValue::Bool(b) => Bits::Bool(*b),
        EvalValue::Str(s) => Bits::Str(s.clone()),
        EvalValue::Element(index) => Bits::Element(reader.id(*index)),
        other => Bits::Other(format!("{other:?}")),
    }
}

/// What a view read.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadWhat {
    Member(String, Vec<EvalValue>),
    Children,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Value(Bits),
    /// Ids, names and visibility of the children, in order.
    Children(Vec<(ElementId, String, bool)>),
    /// The read failed (for example with a cycle); a changed outcome is a miss.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordedRead {
    /// The element read; `None` is the slide.
    pub element: Option<ElementId>,
    pub what: ReadWhat,
    pub seen: Seen,
}

impl RecordedRead {
    /// Reads it again. `Ok(true)` when it gives what it gave before.
    fn holds(&self, reader: &mut dyn Reader) -> Result<bool, Problem> {
        let Some(index) = reader.index_of(self.element.as_ref()) else {
            return Ok(false);
        };
        match &self.what {
            ReadWhat::Member(name, args) => match reader.member(index, name, args) {
                Ok(value) => Ok(self.seen == Seen::Value(bits(&value, reader))),
                Err(Problem::Cycle) => Err(Problem::Cycle),
                Err(_) => Ok(self.seen == Seen::Failed),
            },
            ReadWhat::Children => match reader.children(index) {
                Ok(children) => {
                    let now: Vec<_> = children
                        .into_iter()
                        .map(|c| (c.id, c.name, c.visible))
                        .collect();
                    Ok(self.seen == Seen::Children(now))
                }
                Err(Problem::Cycle) => Err(Problem::Cycle),
                Err(_) => Ok(self.seen == Seen::Failed),
            },
        }
    }
}

pub struct Entry {
    key: Vec<Bits>,
    reads: Vec<RecordedRead>,
    result: EvalValue,
}

#[derive(Default)]
struct FunctionCache {
    /// Newest first.
    entries: VecDeque<Arc<Entry>>,
    calls: u64,
    hits: u64,
}

#[derive(Default)]
pub struct Cache {
    functions: HashMap<String, FunctionCache>,
    /// Set during a bake: no limit, trimmed afterwards.
    unbounded: bool,
}

/// What a lookup found, taken out of the lock to be checked.
pub struct Candidates(Vec<Arc<Entry>>);

impl Cache {
    pub fn candidates(&mut self, name: &str, key: &[Bits]) -> Candidates {
        Candidates(
            self.functions
                .get(name)
                .map(|f| f.entries.iter().filter(|e| e.key == key).cloned().collect())
                .unwrap_or_default(),
        )
    }

    /// Records a hit on `entry`: it becomes the newest.
    pub fn hit(&mut self, name: &str, entry: &Arc<Entry>) {
        let f = self.functions.entry(name.to_string()).or_default();
        f.hits += 1;
        if let Some(at) = f.entries.iter().position(|e| Arc::ptr_eq(e, entry)) {
            let found = f.entries.remove(at).expect("position is in range");
            f.entries.push_front(found);
        }
    }

    pub fn insert(
        &mut self,
        name: &str,
        key: Vec<Bits>,
        reads: Vec<RecordedRead>,
        result: EvalValue,
    ) {
        let unbounded = self.unbounded;
        let f = self.functions.entry(name.to_string()).or_default();
        f.calls += 1;
        f.entries.push_front(Arc::new(Entry { key, reads, result }));
        if !unbounded {
            f.entries.truncate(CAPACITY);
        }
    }

    /// A call that was made but not cached (it failed).
    pub fn count_call(&mut self, name: &str) {
        self.functions.entry(name.to_string()).or_default().calls += 1;
    }

    /// Forgets a function's entries and counts, as when it is registered again (FR-021).
    pub fn clear(&mut self, name: &str) {
        self.functions.remove(name);
    }

    pub fn set_unbounded(&mut self, on: bool) {
        self.unbounded = on;
        if !on {
            for f in self.functions.values_mut() {
                f.entries.truncate(CAPACITY);
            }
        }
    }

    /// `(name, calls, hits)` for every function seen.
    pub fn stats(&self) -> Vec<(String, u64, u64)> {
        let mut all: Vec<_> = self
            .functions
            .iter()
            .map(|(n, f)| (n.clone(), f.calls, f.hits))
            .collect();
        all.sort();
        all
    }

    #[cfg(test)]
    pub fn len(&self, name: &str) -> usize {
        self.functions.get(name).map_or(0, |f| f.entries.len())
    }
}

impl Candidates {
    /// The first candidate whose reads all still hold, and its result. Call without the lock.
    pub fn verify(
        self,
        reader: &mut dyn Reader,
    ) -> Result<Option<(Arc<Entry>, EvalValue)>, Problem> {
        for entry in self.0 {
            let mut all = true;
            for read in &entry.reads {
                if !read.holds(reader)? {
                    all = false;
                    break;
                }
            }
            if all {
                let result = entry.result.clone();
                return Ok(Some((entry, result)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: f64) -> Vec<Bits> {
        vec![Bits::Number(n.to_bits())]
    }

    #[test]
    fn the_least_recently_used_entry_goes_first_and_a_bake_lifts_the_limit() {
        let mut cache = Cache::default();
        for i in 0..(CAPACITY + 10) {
            cache.insert("f", key(i as f64), Vec::new(), EvalValue::Number(0.0));
        }
        assert_eq!(cache.len("f"), CAPACITY);
        // The oldest are gone, the newest stay.
        assert!(cache.candidates("f", &key(0.0)).0.is_empty());
        assert_eq!(
            cache.candidates("f", &key((CAPACITY + 9) as f64)).0.len(),
            1
        );
        // Using an old entry makes it the newest.
        let old = cache.candidates("f", &key(10.0)).0[0].clone();
        cache.hit("f", &old);
        cache.insert("f", key(-1.0), Vec::new(), EvalValue::Number(0.0));
        assert_eq!(cache.candidates("f", &key(10.0)).0.len(), 1);
        assert!(cache.candidates("f", &key(11.0)).0.is_empty());

        cache.set_unbounded(true);
        for i in 0..100 {
            cache.insert(
                "f",
                key(1e6 + f64::from(i)),
                Vec::new(),
                EvalValue::Number(0.0),
            );
        }
        assert_eq!(cache.len("f"), CAPACITY + 100 - 0);
        cache.set_unbounded(false);
        assert_eq!(cache.len("f"), CAPACITY);
        // The most recent survive the trim.
        assert_eq!(cache.candidates("f", &key(1e6 + 99.0)).0.len(), 1);
    }

    #[test]
    fn zero_and_negative_zero_are_different_keys() {
        let mut cache = Cache::default();
        cache.insert("f", key(0.0), Vec::new(), EvalValue::Number(1.0));
        assert_eq!(cache.candidates("f", &key(0.0)).0.len(), 1);
        assert!(cache.candidates("f", &key(-0.0)).0.is_empty());
        let nan = f64::NAN;
        cache.insert("f", key(nan), Vec::new(), EvalValue::Number(2.0));
        assert_eq!(cache.candidates("f", &key(nan)).0.len(), 1);
    }

    #[test]
    fn clearing_forgets_entries_and_counts() {
        let mut cache = Cache::default();
        cache.insert("f", key(1.0), Vec::new(), EvalValue::Number(1.0));
        cache.clear("f");
        assert_eq!(cache.len("f"), 0);
        assert!(cache.stats().is_empty());
    }
}
