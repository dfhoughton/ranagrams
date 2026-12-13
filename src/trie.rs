//! Efficient representation of word lists.

use crate::util::{CharCount, CharSet, ToDo, Translator};
use parking_lot::RwLock;
use rand::seq::SliceRandom;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::Arc;

/// The cached result of extracting words from a `CharCount`: pairs of a word
/// (in numeric representation) and the residual `CharCount`.
pub type WordList = Arc<Vec<(Arc<Vec<usize>>, Arc<CharCount>)>>;

/// The magical boundary between words and numbers, a `Trie` wraps a `TrieNode`
/// and various things used for stringification, destringification, and various
/// caches and denormalizations.
///
/// The cache is held behind an `Arc`, so cloning a `Trie` shares the cache
/// instead of deep-copying it.
#[derive(Clone)]
pub struct Trie {
    pub root: TrieNode,
    pub translator: Translator,
    pub cache: Arc<RwLock<HashMap<Arc<CharCount>, WordList>>>,
    pub use_cache: bool,
    pub shuffle: bool,
    empty_list: WordList,
}

impl Trie {
    pub fn new(root: TrieNode, translator: Translator, use_cache: bool, shuffle: bool) -> Trie {
        Trie {
            root,
            translator,
            use_cache,
            shuffle,
            cache: Arc::new(RwLock::new(HashMap::new())),
            empty_list: Arc::new(Vec::new()),
        }
    }
    // for comparing two sort keys
    fn compare_words(a: &[usize], b: &[usize]) -> Ordering {
        for (i, count) in a.iter().enumerate() {
            match b.get(i) {
                None => return Ordering::Greater,
                Some(&count2) => match count.cmp(&count2) {
                    Ordering::Equal => continue,
                    other => return other,
                },
            }
        }
        a.len().cmp(&b.len())
    }
    /// Removes the given word from the trie.
    pub fn remove(&mut self, word: &[usize]) {
        match self.root.clone().remove(word) {
            Some(n) => self.root = n,
            None => self.root = TrieNode::empty(),
        }
    }
    /// Produces the words, in their numeric representation, extractable from
    /// a `CharCount` along with the residual `CharCount`s remaining after their
    /// extraction. More precisely, it is those words sorting at or above the
    /// order of the given sort key. The sort key ensures that only one
    /// permutation of a given anagram is produced.
    pub fn words_for(
        &self,
        cc: Arc<CharCount>,
        sort_key: &[usize],
        all_words: bool,
    ) -> Vec<(Arc<Vec<usize>>, Arc<CharCount>)> {
        let list = if self.use_cache {
            let hashed = if !cc.hashed() {
                let mut owned = (*cc).clone();
                owned.calculate_hash();
                Arc::new(owned)
            } else {
                cc.clone()
            };
            let cached = { self.cache.read().get(&hashed).cloned() };
            match cached {
                Some(list) => list,
                None => {
                    let list = self.non_caching_words_for(&cc, sort_key, all_words);
                    self.cache.write().insert(hashed, list.clone());
                    list
                }
            }
        } else {
            self.non_caching_words_for(&cc, sort_key, all_words)
        };
        let start = Trie::index(sort_key, &list);
        let mut filtered: Vec<(Arc<Vec<usize>>, Arc<CharCount>)> =
            Vec::with_capacity(list.len() - start);
        for (word, counts) in &list[start..] {
            filtered.push((word.clone(), counts.clone()));
        }
        if self.shuffle {
            filtered.shuffle(&mut rand::rng());
        }
        filtered
    }
    // a repeated bit factored out of words_for (necessary after adding caching)
    fn non_caching_words_for(
        &self,
        cc: &CharCount,
        sort_key: &[usize],
        all_words: bool,
    ) -> WordList {
        let mut paired = vec![];
        let mut state = WalkState {
            seed: Vec::with_capacity(cc.sum),
            set: cc.to_set(),
            sort_key,
            words: &mut paired,
        };
        Trie::walk(&self.root, cc, 0, !self.use_cache, &mut state);
        let all_used = state.set.is_empty();
        if all_words || all_used {
            Arc::new(
                paired
                    .into_iter()
                    .map(|(k, v)| (Arc::new(k), Arc::new(v)))
                    .collect(),
            )
        } else {
            // there was some character for which we could find no use
            // it therefore won't be possible to find a use for this character with smaller
            // character counts
            self.empty_list.clone()
        }
    }
    // create a new Trie containing only the words present in the given character count
    pub fn optimize(self, cc: CharCount) -> Trie {
        let mut tnb = TrieNodeBuilder::new();
        let no_key: &[usize] = &[];
        for (word, _) in self.words_for(Arc::new(cc), no_key, true) {
            tnb.add(&word);
        }
        Trie::new(tnb.build(), self.translator, self.use_cache, self.shuffle)
    }
    /// Convert a `ToDo`'s linked list of words in numeric representation
    /// to a single `String` representing an anagram.
    pub fn stringify(&self, todo: &ToDo) -> String {
        let mut s = String::new();
        for (i, w) in todo.words().iter().enumerate() {
            if let Some(word) = self.translator.etalsnart(w.as_slice()) {
                if i > 0 {
                    s.push(' ');
                }
                s.push_str(&word);
            }
        }
        s
    }
    // walk the trie, extending an extraction as far as possible from the given
    // `TrieNode`
    fn walk(node: &TrieNode, cc: &CharCount, level: usize, sort: bool, state: &mut WalkState<'_>) {
        if node.terminal && !state.seed.is_empty() {
            state.words.push((state.seed.clone(), cc.clone()));
            state.set.remove(&state.seed);
        }
        if cc.is_empty() {
            return;
        }
        let (start, sorting, sort_char) = if !sort || level >= state.sort_key.len() {
            (cc.first, false, 0)
        } else {
            let sort_char = state.sort_key[level];
            let start = if sort_char < cc.first {
                cc.first
            } else {
                sort_char
            };
            (start, true, sort_char)
        };
        let first_child = node
            .children
            .partition_point(|(c, _)| (*c as usize) < start);
        for &(c, ref child) in &node.children[first_child..] {
            let c = c as usize;
            if c >= cc.last {
                break;
            }
            if !cc.has(c) {
                continue;
            }
            let mut characters_remaining = cc.clone();
            characters_remaining.decrement(c);
            state.seed.push(c);
            Trie::walk(
                child,
                &characters_remaining,
                level + 1,
                sorting && c == sort_char,
                state,
            );
            state.seed.pop();
        }
    }
    // binary search for the first entry of `sorted_list` whose key is >= `key`
    fn index(key: &[usize], sorted_list: &[(Arc<Vec<usize>>, Arc<CharCount>)]) -> usize {
        if sorted_list.is_empty() {
            return 0;
        }
        let mut start = 0;
        let mut end = sorted_list.len();
        while end - start > 1 {
            let middle = start + (end - start) / 2;
            match Trie::compare_words(&sorted_list[middle].0, key) {
                Ordering::Less => start = middle,
                Ordering::Greater => end = middle,
                Ordering::Equal => return middle,
            }
        }
        match Trie::compare_words(key, &sorted_list[start].0) {
            Ordering::Less | Ordering::Equal => start,
            Ordering::Greater => end,
        }
    }
}

/// Mutable state threaded through [`Trie::walk`].
struct WalkState<'a> {
    seed: Vec<usize>,
    set: CharSet,
    sort_key: &'a [usize],
    words: &'a mut Vec<(Vec<usize>, CharCount)>,
}

/// A node in a trie (re`trie`val tree) representing a word list. A `TrieNode`
/// contains a boolean indicating whether it is the end of a word and a sorted
/// array of `(character index, child)` pairs holding exactly the children that
/// exist. This keeps nodes compact and cache-friendly even when the alphabet
/// is large and most slots would be empty in a flat array.
#[derive(PartialEq, Eq, Debug, Clone)]
pub struct TrieNode {
    pub terminal: bool,
    children: Box<[(u32, TrieNode)]>,
}

impl TrieNode {
    pub fn empty() -> TrieNode {
        TrieNode {
            terminal: false,
            children: Box::default(),
        }
    }
    pub fn contains(&self, word: &[usize]) -> bool {
        match word.split_first() {
            None => self.terminal,
            Some((&c, rest)) => self.get(c).is_some_and(|child| child.contains(rest)),
        }
    }
    fn remove(mut self, word: &[usize]) -> Option<TrieNode> {
        if !self.contains(word) {
            return Some(self);
        }
        match word.split_first() {
            None => {
                if self.children.is_empty() {
                    None
                } else {
                    self.terminal = false;
                    Some(self)
                }
            }
            Some((&i, rest)) => {
                let pos = self
                    .children
                    .binary_search_by_key(&(i as u32), |(c, _)| *c)
                    .expect("contains() guarantees the child exists");
                let child = self.children[pos].1.clone();
                match child.remove(rest) {
                    None => {
                        if self.children.len() == 1 {
                            if self.terminal {
                                self.children = Box::default();
                                Some(self)
                            } else {
                                None
                            }
                        } else {
                            let mut v = std::mem::take(&mut self.children).into_vec();
                            v.remove(pos);
                            self.children = v.into_boxed_slice();
                            Some(self)
                        }
                    }
                    Some(n) => {
                        self.children[pos].1 = n;
                        Some(self)
                    }
                }
            }
        }
    }
    pub fn size(&self) -> usize {
        size_of::<TrieNode>()
            + self
                .children
                .iter()
                .map(|(_, c)| size_of::<(u32, TrieNode)>() + c.size())
                .sum::<usize>()
    }
    pub fn get(&self, i: usize) -> Option<&TrieNode> {
        self.children
            .binary_search_by_key(&(i as u32), |(c, _)| *c)
            .ok()
            .map(|pos| &self.children[pos].1)
    }
}

/// A disposable stage that launches a `TrieNode`. `TrieNodeBuilder`s maintain
/// a mutable state and functionality that are not necessary for a completed
/// `TrieNode`. The builder uses the same compact sorted-pairs layout as the
/// finished node, so `build` can convert without repacking.
#[derive(Clone)]
pub struct TrieNodeBuilder {
    terminal: bool,
    children: Vec<(u32, TrieNodeBuilder)>,
}

impl Default for TrieNodeBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl TrieNodeBuilder {
    /// Begins a builder for a `TrieNode`. The initial state of a
    /// `TrieNodeBuilder` represents an empty, non-terminal `TrieNode`.
    pub fn new() -> TrieNodeBuilder {
        TrieNodeBuilder {
            terminal: false,
            children: vec![],
        }
    }
    /// Recursively compiles a `TrieNode` representing the state of this
    /// `TrieNodeBuilder` and its children.
    pub fn build(self) -> TrieNode {
        let children = self
            .children
            .into_iter()
            .map(|(i, c)| (i, c.build()))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        TrieNode {
            terminal: self.terminal,
            children,
        }
    }
    fn get(&mut self, i: u32) -> &mut TrieNodeBuilder {
        match self.children.binary_search_by_key(&i, |(c, _)| *c) {
            Ok(pos) => &mut self.children[pos].1,
            Err(pos) => {
                self.children.insert(pos, (i, TrieNodeBuilder::new()));
                &mut self.children[pos].1
            }
        }
    }
    /// Adds a word to the trie.
    pub fn add(&mut self, word: &[usize]) {
        match word.split_first() {
            None => self.terminal = true,
            Some((&c, rest)) => self.get(c as u32).add(rest),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::normalize;

    fn trie_from(words: &[&str]) -> Trie {
        let translator = Translator::new(normalize, words.iter().copied());
        let mut b = TrieNodeBuilder::new();
        for w in words {
            b.add(&translator.translate(w).unwrap());
        }
        Trie::new(b.build(), translator, false, false)
    }

    fn word(trie: &Trie, w: &str) -> Vec<usize> {
        trie.translator.translate(w).unwrap()
    }

    #[test]
    fn trie_contains_what_was_added() {
        let t = trie_from(&["cat", "car", "cart", "dog"]);
        assert!(t.root.contains(&word(&t, "cat")));
        assert!(t.root.contains(&word(&t, "cart")));
        assert!(!t.root.contains(&word(&t, "ca")));
        assert!(!t.root.contains(&word(&t, "act")));
    }

    #[test]
    fn trie_remove_deletes_words() {
        let mut t = trie_from(&["cat", "car", "cart", "dog"]);
        t.remove(&word(&t, "car"));
        assert!(!t.root.contains(&word(&t, "car")));
        assert!(t.root.contains(&word(&t, "cart"))); // "car" prefix remains via "cart"
        assert!(t.root.contains(&word(&t, "cat")));
        t.remove(&word(&t, "cart"));
        assert!(!t.root.contains(&word(&t, "cart")));
        t.remove(&word(&t, "cat"));
        assert!(!t.root.contains(&word(&t, "cat")));
        assert!(t.root.contains(&word(&t, "dog")));
    }

    #[test]
    fn words_for_finds_extractable_words() {
        let t = trie_from(&["a", "at", "ta", "eat", "tea"]);
        let cc = Arc::new(t.translator.count("eat").unwrap());
        let found = t.words_for(cc, &[], true);
        let mut words: Vec<String> = found
            .iter()
            .map(|(w, _)| t.translator.etalsnart(w).unwrap())
            .collect();
        words.sort();
        assert_eq!(words, vec!["a", "at", "eat", "ta", "tea"]);
    }

    #[test]
    fn words_for_respects_sort_key() {
        let t = trie_from(&["a", "at", "ta", "eat", "tea"]);
        let cc = Arc::new(t.translator.count("eat").unwrap());
        let all = t.words_for(cc.clone(), &[], true);
        let key = all[0].0.clone(); // smallest word as sort key
        let rest = t.words_for(cc, &key, true);
        assert_eq!(rest.len(), all.len());
    }

    #[test]
    fn optimize_keeps_only_relevant_words() {
        let t = trie_from(&["cat", "dog", "act"]);
        let cc = t.translator.count("cat").unwrap();
        let opt = t.optimize(cc);
        assert!(opt.root.contains(&word(&opt, "cat")));
        assert!(opt.root.contains(&word(&opt, "act")));
        assert!(!opt.root.contains(&word(&opt, "dog")));
    }

    #[test]
    fn cache_is_shared_between_clones() {
        let t = trie_from(&["cat", "act"]);
        let cc = Arc::new(t.translator.count("cat").unwrap());
        let t_cached = Trie::new(t.root.clone(), t.translator.clone(), true, false);
        let _ = t_cached.words_for(cc.clone(), &[], true);
        let clone = t_cached.clone();
        // the clone must share the cache with the original
        assert!(Arc::ptr_eq(&t_cached.cache, &clone.cache));
        let again = clone.words_for(cc, &[], true);
        assert_eq!(again.len(), 2);
    }

    #[test]
    fn large_alphabet_still_works() {
        // more than 64 distinct characters exercises indices beyond a u64 mask
        let chars: Vec<String> = (0..201u32)
            .map(|i| char::from_u32(0x4E00 + i).unwrap().to_string())
            .collect();
        let refs: Vec<&str> = chars.iter().map(|s| s.as_str()).collect();
        let translator = Translator::new(normalize, refs.into_iter());
        let mut b = TrieNodeBuilder::new();
        // add all but the last character as words
        for w in &chars[..200] {
            b.add(&translator.translate(w).unwrap());
        }
        let t = Trie::new(b.build(), translator.clone(), false, false);
        for w in &chars[..200] {
            assert!(t.root.contains(&translator.translate(w).unwrap()));
        }
        // the last character is in the alphabet but was never added
        let idx = translator.translate(&chars[200]).unwrap();
        assert!(!t.root.contains(&idx));
    }
}
