//! `ranagrams` -- anagram discovery.
//!
//! - [`cli`]: command-line interface (clap derive).
//! - [`app`]: application logic tying everything together.
//! - [`trie`]: compact trie representation of the dictionary.
//! - [`util`]: character counts, translation between words and numbers, and
//!   the `ToDo` work items.
//! - [`factory`]: the thread pool that parallelizes the search.

pub mod app;
pub mod cli;
pub mod factory;
pub mod trie;
pub mod util;
