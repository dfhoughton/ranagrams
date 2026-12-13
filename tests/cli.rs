//! Integration tests: run the actual `rana` binary against small word lists
//! (plus regression tests against the bundled English word list).
//!
//! All expected outputs were verified against the reference implementation.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output};

fn rana() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rana"))
}

/// Write a word list to a unique temp file and return its path.
fn wordlist(name: &str, words: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rana-test-{}-{name}.txt", std::process::id()));
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(words.as_bytes()).unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    rana().args(args).output().unwrap()
}

fn stdout_lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect()
}

fn sorted_stdout(output: &Output) -> Vec<String> {
    let mut lines = stdout_lines(output);
    lines.sort();
    lines
}

fn dict_arg(path: &std::path::Path) -> String {
    path.to_str().unwrap().to_string()
}

/// a, at, ta, e + the 3-letter words
const SMALL_DICT: &str = "a\nat\nta\ne\neat\nate\neta\ntea\ntae\n";
const EAT_ANAGRAMS: [&str; 7] = ["ate", "e at", "e ta", "eat", "eta", "tae", "tea"];

#[test]
fn anagrams_of_eat() {
    let dict = wordlist("eat", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "eat"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(sorted_stdout(&out), EAT_ANAGRAMS);
}

#[test]
fn words_in_lists_composable_words() {
    let dict = wordlist("words", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-w", "eat"]);
    assert!(out.status.success());
    assert_eq!(
        sorted_stdout(&out),
        vec!["a", "at", "ate", "e", "eat", "eta", "ta", "tae", "tea"]
    );
}

#[test]
fn words_in_strict_excludes_unusable_words() {
    // every word below is composable from "abc", but no complete anagram
    // exists, so --strict must list nothing
    let dict = wordlist("strict", "ab\nbc\nac\n");
    let out = run(&["-d", &dict_arg(&dict), "-w", "abc"]);
    assert!(out.status.success());
    assert_eq!(sorted_stdout(&out), vec!["ab", "ac", "bc"]);
    let out = run(&["-d", &dict_arg(&dict), "-w", "--strict", "abc"]);
    assert!(out.status.success());
    assert!(stdout_lines(&out).is_empty());
}

#[test]
fn words_in_strict_keeps_usable_words() {
    let dict = wordlist("strict2", "ab\nba\nc\nabc\n");
    let out = run(&["-d", &dict_arg(&dict), "-w", "--strict", "abc"]);
    assert!(out.status.success());
    assert_eq!(sorted_stdout(&out), vec!["ab", "abc", "ba", "c"]);
}

#[test]
fn prove_emits_proof_phrases() {
    let dict = wordlist("prove", "ab\nba\nc\nabc\n");
    let out = run(&["-d", &dict_arg(&dict), "-w", "--prove", "abc"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        stdout_lines(&out),
        vec![
            "ab", "\tab c", "abc", "\tabc ", "ba", "\tba c", "c", "\tba c"
        ]
    );
}

#[test]
fn include_restricts_to_anagrams_containing_word() {
    let dict = wordlist("include", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-i", "at", "eat"]);
    assert!(out.status.success());
    assert_eq!(sorted_stdout(&out), vec!["at e"]);
}

#[test]
fn exclude_removes_words() {
    let dict = wordlist("exclude", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-x", "tea", "-x", "tae", "eat"]);
    assert!(out.status.success());
    assert_eq!(
        sorted_stdout(&out),
        vec!["ate", "e at", "e ta", "eat", "eta"]
    );
}

#[test]
fn limit_caps_output() {
    let dict = wordlist("limit", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-l", "2", "eat"]);
    assert!(out.status.success());
    assert_eq!(stdout_lines(&out).len(), 2);
}

#[test]
fn minimum_word_length_filters() {
    let dict = wordlist("min", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-m", "3", "eat"]);
    assert!(out.status.success());
    assert_eq!(sorted_stdout(&out), vec!["ate", "eat", "eta", "tae", "tea"]);
    // a dict with at least one long word, so the alphabet is non-empty
    let dict4 = wordlist("min4", "ab\nbc\nac\neast\n");
    let out = run(&["-d", &dict_arg(&dict4), "-m", "4", "eat"]);
    assert!(out.status.success());
    assert!(stdout_lines(&out).is_empty());
}

#[test]
fn minimum_word_length_rejects_zero() {
    let dict = wordlist("min0", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "-m", "0", "eat"]);
    assert!(!out.status.success());
}

#[test]
fn single_and_multi_thread_give_same_results() {
    let dict = wordlist("threads", SMALL_DICT);
    let one = run(&["-d", &dict_arg(&dict), "-t", "1", "eat"]);
    let many = run(&["-d", &dict_arg(&dict), "-t", "8", "eat"]);
    assert!(one.status.success() && many.status.success());
    assert_eq!(sorted_stdout(&one), sorted_stdout(&many));
}

#[test]
fn unknown_character_is_an_error() {
    let dict = wordlist("unknown", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "eatz"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("not present in any word in dictionary"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("eat-->z"), "stderr: {stderr}");
}

#[test]
fn missing_dictionary_is_an_error() {
    let out = run(&["-d", "/nonexistent/dictionary.txt", "eat"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("could not read dictionary"));
}

#[test]
fn no_cache_mode_matches_cached_mode() {
    let dict = wordlist("cache", SMALL_DICT);
    let cached = run(&["-d", &dict_arg(&dict), "eat"]);
    let nocache = run(&["-d", &dict_arg(&dict), "-C", "eat"]);
    assert!(cached.status.success() && nocache.status.success());
    assert_eq!(sorted_stdout(&cached), sorted_stdout(&nocache));
}

#[test]
fn random_mode_produces_same_set() {
    let dict = wordlist("random", SMALL_DICT);
    let plain = run(&["-d", &dict_arg(&dict), "eat"]);
    let rand = run(&["-d", &dict_arg(&dict), "-r", "eat"]);
    assert!(plain.status.success() && rand.status.success());
    assert_eq!(sorted_stdout(&plain), sorted_stdout(&rand));
}

#[test]
fn ribbit_and_long_help_succeed() {
    let ribbit = run(&["--ribbit"]);
    assert!(ribbit.status.success());
    assert!(!ribbit.stdout.is_empty());
    let long_help = run(&["--help-long"]);
    assert!(long_help.status.success());
    assert!(String::from_utf8_lossy(&long_help.stdout).contains("Rana generates"));
}

#[test]
fn normalization_ignores_case_and_punctuation() {
    let dict = wordlist("norm", SMALL_DICT);
    let out = run(&["-d", &dict_arg(&dict), "E A-T!"]);
    assert!(out.status.success());
    assert_eq!(sorted_stdout(&out), EAT_ANAGRAMS);
}

/// Regression test against the bundled English word list: "rotten apple"
/// produces exactly 2695 anagrams.
#[test]
fn english_wordlist_rotten_apple() {
    let dict = concat!(env!("CARGO_MANIFEST_DIR"), "/wordlists/english.txt");
    let out = run(&["-d", dict, "rotten apple"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout_lines(&out).len(), 2695);
}

/// The classic: "eleven plus two" anagrams to "twelve plus one" among 3911 others.
#[test]
fn english_wordlist_eleven_plus_two() {
    let dict = concat!(env!("CARGO_MANIFEST_DIR"), "/wordlists/english.txt");
    let out = run(&["-d", dict, "eleven plus two"]);
    assert!(out.status.success());
    let lines = stdout_lines(&out);
    assert_eq!(lines.len(), 3912);
    assert!(lines.iter().any(|l| l == "plus one twelve"));
}
