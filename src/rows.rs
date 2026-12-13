//! An ordered set of row numbers with indexed access for virtual lists.
//! A Fenwick tree over 64-bit words keeps updates and lookup logarithmic
//! without allocating a node for each row or moving rows after a toggle.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Rows {
    words: Vec<u64>,
    counts: Vec<usize>,
    len: usize,
}

impl Rows {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn set(&mut self, row: usize, present: bool) {
        let word = row / 64;
        if word >= self.words.len() {
            if !present {
                return;
            }
            let capacity = (word + 1).next_power_of_two();
            // The final count of each new power-of-two prefix covers all old rows.
            let mut size = self.words.len().max(1);
            self.words.resize(capacity, 0);
            self.counts.resize(capacity + 1, 0);
            while size <= capacity {
                self.counts[size] = self.len;
                size *= 2;
            }
        }
        let bit = 1 << (row % 64);
        if (self.words[word] & bit != 0) == present {
            return;
        }
        self.words[word] ^= bit;
        let delta = if present { 1 } else { -1 };
        self.len = self.len.checked_add_signed(delta).unwrap();
        let mut i = word + 1;
        while i < self.counts.len() {
            self.counts[i] = self.counts[i].checked_add_signed(delta).unwrap();
            i += i.isolate_lowest_one();
        }
    }

    /// The zero-based nth member, in display order.
    pub fn get(&self, mut n: usize) -> Option<usize> {
        if n >= self.len {
            return None;
        }
        let mut word = 0;
        let mut step = self.words.len() / 2;
        while step > 0 {
            let count = self.counts[word + step];
            if count <= n {
                word += step;
                n -= count;
            }
            step /= 2;
        }
        let mut mask = self.words[word];
        for _ in 0..n {
            mask &= mask - 1;
        }
        Some(word * 64 + mask.trailing_zeros() as usize)
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        let first = self.get(0).map_or(0, |row| row / 64);
        self.words
            .iter()
            .copied()
            .enumerate()
            .skip(first)
            .flat_map(|(i, mut bits)| {
                std::iter::from_fn(move || {
                    if bits == 0 {
                        return None;
                    }
                    let bit = bits.trailing_zeros();
                    bits &= bits - 1;
                    Some(i * 64 + bit as usize)
                })
            })
            .take(self.len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lookup_matches_ordered_iteration_after_growth_and_removals() {
        let mut rows = Rows::default();
        let mut expected = std::collections::BTreeSet::new();
        let mut random = fastrand::Rng::with_seed(876);
        for i in 0..6000 {
            let row = random.usize(0..=i);
            let add = random.bool();
            rows.set(row, add);
            if add {
                expected.insert(row);
            } else {
                expected.remove(&row);
            }
            if i % 100 == 0 {
                assert!(rows.iter().eq(expected.iter().copied()));
                assert_eq!(rows.len(), expected.len());
                for (n, &r) in expected.iter().enumerate() {
                    assert_eq!(rows.get(n), Some(r));
                }
                assert_eq!(rows.get(rows.len()), None);
            }
        }
    }
}
