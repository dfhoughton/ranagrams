//! Collection of structs mediating between words and tries and representing
//! intermediate states in the discovery of anagrams.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A set-ish representation of the characters in a `CharCount`. A `CharSet`
/// is a record of the *types* of characters present without regard to their
/// count.
#[derive(Debug, Clone)]
pub struct CharSet {
    chars: Vec<bool>,
    count: usize,
}

impl CharSet {
    pub fn new(chars: &[usize]) -> CharSet {
        let mut contained = vec![false; chars.len()];
        let mut count = 0;
        for (i, &c) in chars.iter().enumerate() {
            if c > 0 {
                contained[i] = true;
                count += 1;
            }
        }
        CharSet {
            chars: contained,
            count,
        }
    }
    pub fn remove(&mut self, word: &[usize]) {
        if word.is_empty() && self.is_empty() {
            return;
        }
        for &c in word {
            if c < self.chars.len() && self.chars[c] {
                self.chars[c] = false;
                self.count -= 1;
            }
            if self.is_empty() {
                break;
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// The fundamental representation of the undigested bit of a phrase in
/// anagram calculation, a `CharCount` keeps track of the characters still
/// looking for a foster word. To accelerate processing, they also cache
/// the first character offset with a non-zero count, the last such offset,
/// the sum of their counts, and a 128-bit checksum used for hashing and
/// fast equality checks.
///
/// The cached hash is a polynomial hash over the per-character counts. It is
/// only a fast path: [`PartialEq`] still verifies the full counts when two
/// hashes agree, so hash collisions can never produce a false equality.
#[derive(Clone, Debug)]
pub struct CharCount {
    pub counts: Vec<usize>, // TODO pub only for debugging purposes
    pub sum: usize,
    pub first: usize, // lowest index with any characters
    pub last: usize,  // highest index (+1) with any characters
    hash: Option<u128>,
}

impl PartialEq for CharCount {
    fn eq(&self, other: &Self) -> bool {
        if let (Some(a), Some(b)) = (self.hash, other.hash) {
            if a != b {
                return false;
            }
        }
        self.sum == other.sum
            && self.first == other.first
            && self.last == other.last
            && self.counts == other.counts
    }
}

impl Eq for CharCount {}

impl Hash for CharCount {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Invariant: every `CharCount` used as a cache key is hashed first
        // (see `Trie::words_for`), so hashed values hash in O(1). Unhashed
        // values fall back to hashing the full counts so that equality and
        // hashing remain consistent.
        match self.hash {
            Some(h) => state.write_u128(h),
            None => self.counts.hash(state),
        }
    }
}

impl CharCount {
    pub fn hashed(&self) -> bool {
        self.hash.is_some()
    }
    /// Calculate the hash: a polynomial (FNV-style) rolling hash over the
    /// per-character counts, mixing in each index so that counts at
    /// different positions cannot collide by digit carry-over.
    pub fn calculate_hash(&mut self) {
        if self.hash.is_some() {
            return; // already calculated
        }
        const P: u128 = 0x0000_0100_0000_01b3; // FNV prime
        const Q: u128 = 0x9e37_79b9_7f4a_7c15; // golden ratio, 128-bit
        let mut h: u128 = 0xcbf2_9ce4_8422_2325; // FNV offset basis
        for (i, &c) in self.counts.iter().enumerate() {
            h = h
                .wrapping_mul(P)
                .wrapping_add((i as u128).wrapping_mul(Q) ^ (c as u128));
        }
        self.hash = Some(h);
    }
    pub fn decrement(&mut self, i: usize) {
        // SAFETY: callers only decrement indices for which `has(i)` holds,
        // so `i < self.counts.len()`.
        unsafe {
            *self.counts.get_unchecked_mut(i) -= 1;
        }
        self.sum -= 1;
        if self.sum == 0 {
            self.first = 0;
            self.last = 1;
        } else if self.first + 1 != self.last {
            if self.sum == 1 {
                for j in self.first..self.last {
                    if self.counts[j] > 0 {
                        self.first = j;
                        self.last = j + 1;
                        break;
                    }
                }
            } else if i == self.first {
                for j in self.first..self.last {
                    if self.counts[j] > 0 {
                        self.first = j;
                        break;
                    }
                }
            } else if i + 1 == self.last {
                for j in (self.first..self.last).rev() {
                    if self.counts[j] > 0 {
                        self.last = j + 1;
                        break;
                    }
                }
            }
        }
    }
    pub fn add(&mut self, word: &[usize]) -> bool {
        for &i in word {
            if i >= self.counts.len() {
                return false;
            }
            self.counts[i] += 1;
            self.sum += 1;
        }
        true
    }
    pub fn subtract(&mut self, word: &[usize]) -> Option<(usize, Vec<usize>)> {
        for (idx, &i) in word.iter().enumerate() {
            if i >= self.counts.len() || self.counts[i] == 0 {
                return Some((idx, word.to_vec()));
            }
            self.counts[i] -= 1;
            self.sum -= 1;
        }
        None
    }
    pub fn set_limits(&mut self) {
        let mut looking_for_first = true;
        let mut first = 0;
        let mut last = 0;
        for (i, &c) in self.counts.iter().enumerate() {
            if c > 0 {
                last = i;
                if looking_for_first {
                    first = i;
                    looking_for_first = false;
                }
            }
        }
        self.first = first;
        self.last = last + 1;
    }
    pub fn increment(&mut self, i: usize) {
        // SAFETY: callers only increment indices below the alphabet size.
        unsafe {
            *self.counts.get_unchecked_mut(i) += 1;
        }
        if self.sum == 0 {
            self.first = i;
            self.last = i + 1;
        } else if i < self.first {
            self.first = i;
        } else if i >= self.last {
            self.last = i + 1;
        }
        self.sum += 1;
    }
    pub fn has(&self, i: usize) -> bool {
        i < self.counts.len() && self.counts[i] > 0
    }
    pub fn to_set(&self) -> CharSet {
        CharSet::new(&self.counts)
    }
    pub fn is_empty(&self) -> bool {
        self.sum == 0
    }
}

/// A `Translator` converts between alphabetic and numeric representations of
/// words. For anagram calculation words are treated as pure numeric sequences.
/// The translator converts back and forth and also keeps track of character
/// frequencies in order to produce a dense trie representation of a word list.
#[derive(Clone)]
pub struct Translator {
    map: HashMap<char, usize>,
    map_back: HashMap<usize, char>,
    pub normalizer: fn(&str) -> String,
}

impl Translator {
    pub fn new<'a, I: Iterator<Item = &'a str>>(
        normalizer: fn(&str) -> String,
        i: I,
    ) -> Translator {
        let mut count_map: HashMap<char, usize> = HashMap::new();
        for word in i {
            for c in normalizer(word).chars() {
                *count_map.entry(c).or_insert(0) += 1;
            }
        }
        let mut counts: Vec<(char, usize)> = count_map.into_iter().collect();
        // Sort by descending frequency, breaking ties by character so the
        // index assignment is deterministic across runs.
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let map: HashMap<char, usize> = counts
            .into_iter()
            .enumerate()
            .map(|(i, (c, _))| (c, i))
            .collect();
        let map_back = map.iter().map(|(&c, &i)| (i, c)).collect();
        Translator {
            normalizer,
            map,
            map_back,
        }
    }
    pub fn alphabet_size(&self) -> usize {
        self.map.len()
    }
    pub fn count(&self, word: &str) -> Option<CharCount> {
        let mut cc = CharCount {
            counts: vec![0; self.map.len()],
            sum: 0,
            first: 0,
            last: 1,
            hash: None,
        };
        for c in word.chars() {
            if let Some(&i) = self.map.get(&c) {
                cc.increment(i);
            } else {
                return None;
            }
        }
        Some(cc)
    }
    pub fn snrt(&self, i: &usize) -> Option<&char> {
        self.map_back.get(i)
    }
    pub fn etalsnart(&self, ints: &[usize]) -> Option<String> {
        let mut word = String::new();
        for i in ints {
            if let Some(&c) = self.map_back.get(i) {
                word.push(c);
            } else {
                return None;
            }
        }
        Some(word)
    }
    pub fn translate(&self, word: &str) -> Option<Vec<usize>> {
        let normalized = (self.normalizer)(word);
        let mut translation = Vec::with_capacity(normalized.len());
        for c in normalized.chars() {
            match self.map.get(&c) {
                Some(&i) => translation.push(i),
                None => return None,
            }
        }
        Some(translation)
    }
    /// For construction of an error message when translate fails.
    pub fn unfamiliar_character(&self, word: &str) -> (String, String) {
        let mut s1 = String::new();
        let mut s2 = String::new();
        let mut broken = false;
        for c in (self.normalizer)(word).chars() {
            if broken {
                s2.push(c);
            } else {
                match self.map.get(&c) {
                    Some(_) => s1.push(c),
                    None => {
                        broken = true;
                        s2.push(c);
                    }
                }
            }
        }
        (s1, s2)
    }
}

/// A function that strips away characters of no interest -- spaces and
/// punctuation characters, generally -- and removes unimportant distinctions
/// like case. If one wishes to convert this code to a new alphabet this is
/// likely the only thing that needs fixing.
pub fn normalize(word: &str) -> String {
    word.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect()
}

/// The representation of a partially processed phrase working its way through
/// anagram discovery. `ToDo`s are a linked list keeping track of words already
/// found plus a `CharCount` keeping track of the characters yet to be
/// processed.
#[derive(Debug)]
pub struct ToDo {
    parent: Option<Arc<ToDo>>,
    pub word: Arc<Vec<usize>>,
    pub undone: Arc<CharCount>,
}

impl ToDo {
    pub fn new(parent: Arc<ToDo>, word: Arc<Vec<usize>>, undone: Arc<CharCount>) -> ToDo {
        ToDo {
            parent: Some(parent),
            word,
            undone,
        }
    }
    pub fn seed(undone: CharCount) -> ToDo {
        ToDo {
            parent: None,
            word: Arc::new(Vec::new()),
            undone: Arc::new(undone),
        }
    }
    /// The words found so far, starting from the most recently discovered one
    /// and walking back to the seed (whose word is empty and therefore
    /// skipped). Arcs are shared, so this does not clone the words themselves.
    pub fn words(&self) -> Vec<Arc<Vec<usize>>> {
        let mut words = Vec::new();
        let mut current = Some(self);
        while let Some(todo) = current {
            if !todo.word.is_empty() {
                words.push(todo.word.clone());
            }
            current = todo.parent.as_deref();
        }
        words
    }
    pub fn done(&self) -> bool {
        self.undone.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn translator() -> Translator {
        Translator::new(normalize, ["cat", "dog", "act", "god"].into_iter())
    }

    #[test]
    fn normalize_strips_and_lowercases() {
        assert_eq!(normalize(" C-a-T "), "cat");
        assert_eq!(normalize("..."), "");
        assert_eq!(normalize("Élan"), "élan");
    }

    #[test]
    fn translator_round_trips() {
        let t = translator();
        let n = t.translate("Cat").unwrap();
        assert_eq!(t.etalsnart(&n).unwrap(), "cat");
        assert!(t.translate("cat!").is_some());
        assert!(t.translate("catz").is_none());
        assert_eq!(t.alphabet_size(), 6); // a, c, d, g, o, t
    }

    #[test]
    fn unfamiliar_character_splits_word() {
        let t = translator();
        let (good, bad) = t.unfamiliar_character("catz");
        assert_eq!(good, "cat");
        assert_eq!(bad, "z");
    }

    #[test]
    fn char_count_add_subtract() {
        let t = translator();
        let mut cc = t.count("").unwrap();
        assert!(cc.is_empty());
        assert!(cc.add(&t.translate("cat").unwrap()));
        assert!(cc.add(&t.translate("dog").unwrap()));
        assert_eq!(cc.sum, 6);
        cc.set_limits();
        assert!(cc.subtract(&t.translate("cat").unwrap()).is_none());
        assert_eq!(cc.sum, 3);
        // subtracting something unavailable reports the position
        let bad = cc.subtract(&t.translate("cat").unwrap());
        assert!(bad.is_some());
    }

    #[test]
    fn char_count_hash_equality_is_sound() {
        let t = translator();
        let mut a = t.count("catdog").unwrap();
        let mut b = t.count("dogcat").unwrap();
        a.calculate_hash();
        b.calculate_hash();
        // equal multisets hash and compare equal
        assert_eq!(a, b);
        // different multisets must never compare equal, even if a (weak)
        // hash collided -- here just check they differ
        let mut c = t.count("cat").unwrap();
        c.calculate_hash();
        assert_ne!(a, c);
    }

    #[test]
    fn char_count_decrement_tracks_limits() {
        let t = translator();
        let mut cc = t.count("aatt").unwrap();
        cc.set_limits();
        let first = cc.first;
        cc.decrement(first);
        cc.decrement(first);
        assert!(!cc.has(first));
        assert!(cc.sum == 2);
    }

    #[test]
    fn char_set_tracks_presence() {
        let mut set = CharSet::new(&[1, 0, 2]);
        assert!(!set.is_empty());
        set.remove(&[0]);
        assert!(!set.is_empty());
        set.remove(&[2, 0]);
        assert!(set.is_empty());
    }

    #[test]
    fn todo_words_walks_chain_leaf_first() {
        let cc = translator().count("").unwrap();
        let seed = Arc::new(ToDo::seed(cc));
        let w1 = Arc::new(vec![0usize]);
        let t1 = Arc::new(ToDo::new(
            seed.clone(),
            w1.clone(),
            Arc::new(translator().count("").unwrap()),
        ));
        let w2 = Arc::new(vec![1usize]);
        let t2 = ToDo::new(
            t1.clone(),
            w2.clone(),
            Arc::new(translator().count("").unwrap()),
        );
        let words = t2.words();
        assert_eq!(words.len(), 2);
        assert!(Arc::ptr_eq(&words[0], &w2)); // most recent first
        assert!(Arc::ptr_eq(&words[1], &w1));
        assert!(t2.done());
    }
}
