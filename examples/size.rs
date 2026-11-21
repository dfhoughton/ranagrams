//! Prints the in-memory size of the trie built from the bundled English
//! word list -- a quick way to see the effect of the compact trie layout.
//!
//! Run from the repository root with:
//!
//! ```sh
//! cargo run --release --example size
//! ```

use ranagrams::trie::TrieNodeBuilder;
use ranagrams::util::{normalize, Translator};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "wordlists/english.txt".to_string());
    let strings = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("could not read dictionary `{path}`: {e}"));
    let words: Vec<&str> = strings.lines().filter(|w| !w.trim().is_empty()).collect();
    let translator = Translator::new(normalize, words.iter().copied());
    let mut builder = TrieNodeBuilder::new();
    for word in &words {
        builder.add(&translator.translate(word).unwrap());
    }
    let root = builder.build();
    println!(
        "{} words -> trie of {} bytes ({:.1} MB)",
        words.len(),
        root.size(),
        root.size() as f64 / 1048576.0
    );
}
