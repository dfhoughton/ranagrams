//! The application logic behind the `rana` binary: building the word trie
//! from the dictionary, and running the various search modes.

use crate::cli::{self, Cli};
use crate::factory::{self, WorkerFun};
use crate::trie::{Trie, TrieNodeBuilder};
use crate::util::{ToDo, Translator, normalize};
use clap::CommandFactory;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// An error that should be reported to the user, exiting with a failure code.
#[derive(Debug)]
pub struct AppError(pub String);

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AppError {}

pub type AppResult<T> = Result<T, AppError>;

/// The default dictionary location: `~/.anagram-dictionary.txt`.
fn default_dictionary() -> Option<String> {
    dirs::home_dir().map(|mut path| {
        path.push(".anagram-dictionary.txt");
        path.to_string_lossy().into_owned()
    })
}

/// Entry point: run the tool with the parsed command line options.
pub fn run(opts: Cli) -> AppResult<ExitCode> {
    if opts.help_long {
        Cli::command().print_help().ok();
        println!("\n\n{}", cli::long_help());
        return Ok(ExitCode::SUCCESS);
    }
    if opts.ribbit {
        println!("\n{}", cli::RIBBIT);
        return Ok(ExitCode::SUCCESS);
    }
    let threads = if opts.set && !opts.strict {
        // only one thread will ever be used
        1
    } else {
        opts.threads
    };
    if threads == 0 {
        return Err(AppError("thread count must be positive".to_string()));
    }
    let use_limit = opts.limit.is_some();
    let limit = opts.limit.unwrap_or(0);
    let min_word_length = opts.min.unwrap_or(1);
    let trie_word_length = if opts.strict || opts.prove {
        1
    } else {
        min_word_length
    };
    let mut trie = make_trie(&opts, trie_word_length)?;

    // create initial character count
    let mut cc = trie
        .translator
        .count(&normalize(""))
        .ok_or_else(|| AppError("no luck with the char count".to_string()))?;
    // add all the words to anagramize
    for word in &opts.phrase {
        if let Some(usizes) = trie.translator.translate(word) {
            if !cc.add(&usizes) {
                return Err(dictionary_error(word, &trie.translator));
            }
        } else {
            return Err(dictionary_error(word, &trie.translator));
        }
    }
    // subtract the words to include
    let prefixed = !opts.include.is_empty();
    let mut prefix = String::new();
    if prefixed {
        for word in &opts.include {
            if let Some(usizes) = trie.translator.translate(word) {
                match cc.subtract(&usizes) {
                    Some((i, copy)) => {
                        let normalized = trie.translator.etalsnart(&copy).unwrap();
                        let good: String = normalized.chars().take(i).collect();
                        let bad: String = normalized.chars().skip(i).collect();
                        return Err(AppError(format!(
                            "attempt to use unavailable character in {normalized}:\n\n\t{good}-->{bad}"
                        )));
                    }
                    None => {
                        prefix.push_str(word);
                        prefix.push(' ');
                    }
                }
            } else {
                return Err(dictionary_error(word, &trie.translator));
            }
        }
    }
    cc.set_limits();
    trie = trie.optimize(cc.clone());

    if opts.set {
        run_set(&opts, trie, cc, min_word_length, threads)
    } else {
        let mode = AnagramMode {
            threads,
            limit: if use_limit { Some(limit) } else { None },
            prefix: &prefix,
        };
        run_anagrams(&mode, trie, cc)
    }
}

/// Parameters for the default anagram-enumeration mode.
struct AnagramMode<'a> {
    threads: usize,
    limit: Option<usize>,
    prefix: &'a str,
}

/// The `--words-in` mode: list words composable from the phrase, optionally
/// restricted to words occurring in some anagram (`--strict`/`--prove`).
fn run_set(
    opts: &Cli,
    mut trie: Trie,
    cc: crate::util::CharCount,
    min_word_length: usize,
    threads: usize,
) -> AppResult<ExitCode> {
    let prove = opts.prove;
    if opts.strict || opts.prove {
        let sort_key: Vec<usize> = Vec::new();
        // find candidate words -- these are embedded in the initial character count and thus
        // are the only ones that might be in an anagram
        let mut found: Vec<String> = trie
            .words_for(Arc::new(cc.clone()), &sort_key, true)
            .into_iter()
            .map(|(chars, _)| trie.translator.etalsnart(&chars).unwrap())
            .collect();
        found.sort();
        let mut cache: HashMap<String, String> = HashMap::new();
        for word in found {
            if word.len() >= min_word_length {
                if cache.contains_key(&word) {
                    println!("{word}");
                    if prove {
                        println!("\t{}", cache.get(&word).unwrap());
                    }
                } else if let Some(usizes) = trie.translator.translate(word.as_str()) {
                    // can we make at least one anagram with the remainder after we subtract this word?
                    let mut cc = cc.clone();
                    cc.subtract(&usizes);
                    let materials = vec![ToDo::seed(cc)];
                    let noah = Arc::new(AnagramFun { root: trie.clone() });
                    let (messages, kill_switch) =
                        factory::manufacture(threads, 3, materials, noah.clone());
                    if let Some(Some(done)) = messages.iter().next() {
                        kill_switch.store(true, Ordering::Relaxed);
                        println!("{word}");
                        let s = if prove {
                            word.clone() + " " + &trie.stringify(&done)
                        } else {
                            trie.stringify(&done)
                        };
                        if prove {
                            println!("\t{s}");
                        } else {
                            // only do this if we're not proving, because we aren't always saving the proof in the cache
                            for ow in words_in_word(&word, noah.clone(), threads)? {
                                if ow.len() >= min_word_length
                                    && ow > word
                                    && !cache.contains_key(&ow)
                                {
                                    cache.insert(ow, s.clone());
                                }
                            }
                        }
                        for other_word in s.as_str().split(' ') {
                            if prove {
                                if other_word.len() >= min_word_length && other_word > &word {
                                    cache.insert(String::from(other_word), s.clone());
                                }
                            } else {
                                for ow in words_in_word(other_word, noah.clone(), threads)? {
                                    if ow.len() >= min_word_length
                                        && ow > word
                                        && !cache.contains_key(&ow)
                                    {
                                        cache.insert(ow, s.clone());
                                    }
                                }
                            }
                        }
                    } else {
                        trie.remove(&usizes);
                    }
                }
            }
        }
    } else {
        let sort_key: Vec<usize> = Vec::new();
        let mut found: Vec<String> = trie
            .words_for(Arc::new(cc), &sort_key, true)
            .into_iter()
            .map(|(chars, _)| trie.translator.etalsnart(&chars).unwrap())
            .collect();
        found.sort();
        for word in found {
            println!("{word}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The default mode: enumerate anagrams of the phrase.
fn run_anagrams(
    mode: &AnagramMode<'_>,
    trie: Trie,
    cc: crate::util::CharCount,
) -> AppResult<ExitCode> {
    let prefixed = !mode.prefix.is_empty();
    let use_limit = mode.limit.is_some();
    let limit = mode.limit.unwrap_or(0);
    let mut count = 0;
    let materials = vec![ToDo::seed(cc)];
    let noah = Arc::new(AnagramFun { root: trie });
    let mine = noah.clone();
    let (messages, kill_switch) = factory::manufacture(mode.threads, 3, materials, noah);
    for m in messages {
        if let Some(todo) = m {
            if prefixed {
                print!("{}", mode.prefix);
            }
            println!("{}", mine.root.stringify(&todo));
            if use_limit {
                count += 1;
                if count == limit {
                    kill_switch.store(true, Ordering::Relaxed);
                    break;
                }
            }
        } else {
            break;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Fetch the anagrams of a word -- useful for --strict and --prove.
fn words_in_word(word: &str, noah: Arc<AnagramFun>, threads: usize) -> AppResult<Vec<String>> {
    let mut cc = noah
        .root
        .translator
        .count(&normalize(""))
        .ok_or_else(|| AppError("no luck with the char count".to_string()))?;
    if let Some(usizes) = noah.root.translator.translate(word) {
        if !cc.add(&usizes) {
            return Err(dictionary_error(word, &noah.root.translator));
        }
    } else {
        return Err(dictionary_error(word, &noah.root.translator));
    }
    cc.set_limits();
    let materials = vec![ToDo::seed(cc)];
    let (messages, _) = factory::manufacture(threads, 3, materials, noah.clone());
    let mut words = vec![];
    for m in messages {
        if let Some(todo) = m {
            for word in todo.words() {
                words.push(noah.root.translator.etalsnart(&word).unwrap());
            }
        } else {
            break;
        }
    }
    Ok(words)
}

fn dictionary_error(word: &str, translator: &Translator) -> AppError {
    let (good, bad) = translator.unfamiliar_character(word);
    AppError(format!(
        "character in {word} not present in any word in dictionary:\n\n\t{good}-->{bad}"
    ))
}

fn make_trie(opts: &Cli, minimum_word_length: usize) -> AppResult<Trie> {
    let dictionary = opts
        .dictionary
        .clone()
        .or_else(default_dictionary)
        .ok_or_else(|| {
            AppError("no dictionary given and no home directory found; pass -d <file>".to_string())
        })?;
    let strings = std::fs::read_to_string(&dictionary)
        .map_err(|why| AppError(format!("could not read dictionary `{dictionary}`: {why}")))?;
    let words: Vec<&str> = strings
        .lines()
        .filter(|w| w.trim().len() >= minimum_word_length)
        .collect();
    let translator = Translator::new(normalize, words.iter().copied());
    let any_excluded = !opts.exclude.is_empty();
    let mut excluded = HashSet::new();
    if any_excluded {
        for word in &opts.exclude {
            match translator.translate(word) {
                Some(translation) => {
                    excluded.insert(translation);
                }
                None => return Err(dictionary_error(word, &translator)),
            }
        }
    }
    let mut t = TrieNodeBuilder::new();
    for word in words {
        let translation = translator.translate(word).unwrap();
        if any_excluded && excluded.contains(&translation) {
            continue;
        }
        t.add(&translation);
    }
    let random = opts.random;
    Ok(Trie::new(
        t.build(),
        translator,
        !(opts.no_cache || opts.set),
        random,
    ))
}

/// The worker specification for anagram discovery: a `ToDo` is finished when
/// no characters remain unassigned; otherwise each extractable word extends
/// it into a new `ToDo`.
pub struct AnagramFun {
    pub root: Trie,
}

impl WorkerFun<ToDo> for AnagramFun {
    fn improve(&self, needs_work: ToDo) -> Vec<ToDo> {
        let mut done = vec![];
        let arc = Arc::new(needs_work);
        for (word, cc) in self.root.words_for(arc.undone.clone(), &arc.word, false) {
            done.push(ToDo::new(arc.clone(), word, cc))
        }
        done
    }
    fn inspect(&self, thing: &ToDo) -> bool {
        thing.done()
    }
}
