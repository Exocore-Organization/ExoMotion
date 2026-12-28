use std::collections::VecDeque;

/// Small typed cache for replaceable resources only. Track payload bytes separately
/// from the number of entries so missing artwork and failed decodes are bounded too.
#[derive(Clone)]
pub struct Cache<K, V> {
    entries: VecDeque<(K, V, usize)>,
    bytes: usize,
}

impl<K, V> Default for Cache<K, V> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
}

impl<K: Eq, V> Cache<K, V> {
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let i = self.entries.iter().position(|(k, _, _)| k == key)?;
        if i > 0 {
            let entry = self.entries.remove(i)?;
            self.entries.push_front(entry);
        }
        self.entries.front().map(|(_, v, _)| v)
    }
    pub fn trim(&mut self, count: usize, bytes: usize) {
        while self.entries.len() > count || self.bytes > bytes {
            if let Some((_, _, n)) = self.entries.pop_back() {
                self.bytes -= n;
            }
        }
    }
    pub fn insert(&mut self, key: K, value: V, size: usize, count: usize, bytes: usize) {
        if let Some(i) = self.entries.iter().position(|(k, _, _)| *k == key) {
            self.bytes -= self.entries.remove(i).unwrap().2;
        }
        if size > bytes || count == 0 {
            self.trim(count, bytes);
            return;
        }
        self.trim(count - 1, bytes - size);
        self.entries.push_front((key, value, size));
        self.bytes += size;
    }
}

#[test]
fn lru_is_bounded_by_bytes_and_entry_count() {
    let mut c = Cache::default();
    c.insert(1, 1, 6, 3, 10);
    c.insert(2, 2, 4, 3, 10);
    assert_eq!(c.get(&1), Some(&1));
    c.insert(3, 3, 2, 3, 10);
    assert_eq!(c.get(&2), None);
    assert_eq!(c.bytes(), 8);
    c.insert(1, 4, 1, 3, 10);
    assert_eq!(c.bytes(), 3);
    c.insert(3, 5, usize::MAX, 3, 10);
    assert_eq!(c.get(&3), None);
    assert_eq!(c.get(&1), Some(&4));
    for i in 5..10 {
        c.insert(i, 0, 0, 3, 10);
    }
    assert_eq!(c.entries.len(), 3);
    assert_eq!(c.bytes(), 0);
    c.trim(0, 0);
    assert_eq!(c.entries.len(), 0);
}
