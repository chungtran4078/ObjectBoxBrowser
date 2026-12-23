//! Lookup indexes for joins. SQLite builds automatic indexes for its own tables only.
use obx_reader::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Sorted (value hash, object ID) pairs. SQLite checks every match again, so hash collisions
/// only cost time.
pub(crate) type Index = Vec<(u64, i64)>;
/// (entity position, property position)
pub(crate) type Key = (usize, usize);

const ENTRY_BYTES: usize = size_of::<(u64, i64)>();

/// Integers and floats that SQLite treats as equal must get the same hash.
pub(crate) fn hash(value: &Value) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    match value {
        Value::Int(i) => (0u8, (*i as f64 + 0.0).to_bits()).hash(&mut hasher),
        Value::Real(f) => (0u8, (f + 0.0).to_bits()).hash(&mut hasher),
        Value::Text(t) => (1u8, t).hash(&mut hasher),
        _ => return None,
    }
    Some(hasher.finish())
}

#[derive(Clone)]
enum Entry {
    Ready(Arc<Index>),
    /// Remembered, so that a join does not try to build the index for every row.
    TooBig,
}

#[derive(Default)]
struct State {
    entries: HashMap<Key, (Entry, u64)>,
    building: HashMap<Key, Arc<Mutex<()>>>,
    clock: u64,
    bytes: usize,
}

/// Indexes shared by all connections of an open file, limited to a total size.
pub(crate) struct Cache {
    budget: usize,
    state: Mutex<State>,
}

impl Cache {
    pub fn new(budget: usize) -> Self {
        Cache { budget, state: Mutex::default() }
    }

    fn find(&self, key: Key) -> Option<Entry> {
        let mut state = self.state.lock().unwrap();
        state.clock += 1;
        let now = state.clock;
        let (entry, used) = state.entries.get_mut(&key)?;
        *used = now;
        Some(entry.clone())
    }

    /// Returns the index, or None if it cannot fit the budget. `build` gets the maximum number of
    /// entries and returns None when there are more.
    pub fn get<E>(
        &self,
        key: Key,
        build: impl FnOnce(usize) -> Result<Option<Index>, E>,
    ) -> Result<Option<Arc<Index>>, E> {
        let ready = |entry| match entry {
            Entry::Ready(index) => Some(index),
            Entry::TooBig => None,
        };
        if let Some(entry) = self.find(key) {
            return Ok(ready(entry));
        }
        // Two connections that need the same index wait for one build. Others are not blocked.
        let gate = self.state.lock().unwrap().building.entry(key).or_default().clone();
        let _building = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = self.find(key) {
            return Ok(ready(entry));
        }
        let entry = match build(self.budget / ENTRY_BYTES)? {
            Some(mut index) => {
                index.sort_unstable();
                index.shrink_to_fit();
                Entry::Ready(Arc::new(index))
            }
            None => Entry::TooBig,
        };
        self.insert(key, entry.clone());
        Ok(ready(entry))
    }

    fn insert(&self, key: Key, entry: Entry) {
        let size = |entry: &Entry| match entry {
            Entry::Ready(index) => index.len() * ENTRY_BYTES,
            Entry::TooBig => 0,
        };
        let mut state = self.state.lock().unwrap();
        state.bytes += size(&entry);
        state.clock += 1;
        let now = state.clock;
        state.entries.insert(key, (entry, now));
        state.building.remove(&key);
        while state.bytes > self.budget {
            let candidates = state.entries.iter().filter(|(k, (e, _))| **k != key && size(e) > 0);
            let Some(oldest) = candidates.min_by_key(|(_, (_, used))| *used).map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((entry, _)) = state.entries.remove(&oldest) {
                state.bytes -= size(&entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    fn build(entries: usize) -> impl FnOnce(usize) -> Result<Option<Index>, Infallible> {
        move |max| Ok((entries <= max).then(|| (0..entries as i64).map(|i| (0, i)).collect()))
    }

    #[test]
    fn equal_numbers_share_a_hash() {
        assert_eq!(hash(&Value::Int(3)), hash(&Value::Real(3.0)));
        assert_eq!(hash(&Value::Int(0)), hash(&Value::Real(-0.0)));
        assert_ne!(hash(&Value::Int(3)), hash(&Value::Text(b"3")));
        assert_eq!(hash(&Value::Null), None);
    }

    #[test]
    fn evicts_the_least_recently_used_index() {
        let cache = Cache::new(10 * ENTRY_BYTES);
        let never = |_| -> Result<_, Infallible> { panic!("must be cached") };
        cache.get((0, 0), build(4)).unwrap().unwrap();
        cache.get((0, 1), build(4)).unwrap().unwrap();
        cache.get((0, 0), never).unwrap().unwrap();
        cache.get((0, 2), build(4)).unwrap().unwrap();
        cache.get((0, 0), never).unwrap().unwrap();
        cache.get((0, 2), never).unwrap().unwrap();
        let mut rebuilt = false;
        let again = |max| {
            rebuilt = true;
            build(4)(max)
        };
        cache.get((0, 1), again).unwrap().unwrap();
        assert!(rebuilt);
    }

    #[test]
    fn remembers_indexes_that_do_not_fit() {
        let cache = Cache::new(10 * ENTRY_BYTES);
        assert!(cache.get((0, 0), build(11)).unwrap().is_none());
        let never = |_| -> Result<_, Infallible> { panic!("must be remembered") };
        assert!(cache.get((0, 0), never).unwrap().is_none());
    }
}
