//! Command line specification and usage information.

use clap::{Parser, ValueHint};
use std::num::NonZero;
use std::thread::available_parallelism;

/// Ego sum.
pub const RIBBIT: &str = include_str!("../rana.txt");

/// The default number of threads: one per available core, falling back to 1.
fn default_threads() -> usize {
    available_parallelism().map(NonZero::get).unwrap_or(1)
}

/// Parser for `--minimum-word-length`: positive integers only.
fn parse_positive_usize(s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(0) => Err("minimum word length must be positive".to_string()),
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

/// Anagram discovery tool.
#[derive(Parser, Debug)]
#[command(name = "rana", version, author, about)]
pub struct Cli {
    /// A line-delimited list of words usable in anagrams [default: ~/.anagram-dictionary.txt]
    #[arg(short, long, value_name = "file", value_hint = ValueHint::FilePath)]
    pub dictionary: Option<String>,

    /// Returns the set of words composable from the letters in the input phrase
    #[arg(short = 'w', long = "words-in", display_order = 1)]
    pub set: bool,

    /// When finding --words-in, returns only words that occur in some anagram
    #[arg(long, requires = "set", display_order = 2)]
    pub strict: bool,

    /// Like --strict, but emits a phrase proving this word occurs in an anagram
    #[arg(long, requires = "set", display_order = 3)]
    pub prove: bool,

    /// Include this word in the anagrams
    #[arg(short = 'i', long, value_name = "word", num_args = 1)]
    pub include: Vec<String>,

    /// Exclude this word from anagrams
    #[arg(short = 'x', long, value_name = "word", num_args = 1)]
    pub exclude: Vec<String>,

    /// The number of threads to use during anagram collection
    #[arg(short = 't', long, value_name = "n", default_value_t = default_threads())]
    pub threads: usize,

    /// Only find this many anagrams
    #[arg(short = 'l', long, value_name = "n", conflicts_with = "set")]
    pub limit: Option<usize>,

    /// Words in anagrams must be at least this long
    #[arg(short = 'm', long = "minimum-word-length", value_name = "n", value_parser = parse_positive_usize)]
    pub min: Option<usize>,

    /// The words for which you want an anagram
    #[arg(value_name = "word", required_unless_present_any = ["help_long", "ribbit"])]
    pub phrase: Vec<String>,

    /// Do not cache partial results (this saves memory and costs speed)
    #[arg(short = 'C', long = "no-cache")]
    pub no_cache: bool,

    /// (Partially) shuffle order of discovery
    #[arg(short = 'r', long)]
    pub random: bool,

    /// Prints *detailed* help information
    #[arg(long)]
    pub help_long: bool,

    /// Ego sum
    #[arg(long)]
    pub ribbit: bool,
}

pub fn long_help() -> String {
    r#"Rana generates all the possible anagrams from a given phrase and
dictionary. Note "given some dictionary." Rana does not have a word list
built in. You must tell it what words it may use in an anagram. I have made
myself such a list out of a list of English words I found on the Internet from
which I delted all the words likely to offend people. By default rana will
look in your home directory for a file called .anagrams-dictionary.txt.

In many cases a simple phrase will have hundreds of thousands or millions of
anagrams, setting aside permutations. The phrase "rotten apple", for example,
with a fairly ordinary dictionary of of 109,217 English words, produces 2695
anagrams. Here are 10:

    pone prattle
    plea portent
    pole pattern
    portent pale
    platter pone
    planter poet
    potent paler
    porn palette
    pron palette
    poler patent

Because so many anagrams are available, you are likely to want to focus your
search. Rana provides several options to facilitate this.

--words-in

This will list all the words in your dictionary composable from some subset of
your phrase. You likely want to add --strict to this, so you only get words that
occur in *some* anagram. The --strict version is slower. If you want to verify
that each word listed has some anagram, you can add --prove, or replace --strict
with --prove. This will cause rana to emit the remaining words in an anagram
using the word in question.

--exclude

Discard from your word list particular words.

--include

Include only those phrases which include particular words.

--limit

Only provide a sample of this many phrases.

--random

Shuffle the search order over partial results while searching for anagrams. This
does not provide a fully random sample of the possible anagrams, since only the
results found at any point are shuffled, not all possible results, but this is
a decent way to look at a sample of anagrams when the phrase you've fed in has
many thousands of results. This is particularly useful when paired with --limit.

Caching and Threads

Rana by default uses as many processing threads as there are cores on your
machine. Generally this is what you want, but if you've got a lot of other
things going on, you can limit the number of available threads to reduce the
load your kernel has to deal with.

Rana also uses a dynamic programming algorithm to reduce the complexity of
finding anagrams for large phrases. This is probably unnecessary for short
phrases, though rana provides no lower limit. For larger phrases, like the
complete alphabet, the cache used by the dynamic programming algorithm may grow
so large that the process runs out of memory. If you turn off the cache rana will
use a constant amount of memory, though it may take considerably longer to find
all anagrams.

Text Normalization

Rana attempts to strip away certain characters from your word list and all
other textual input, so it will treat "c-a-t" and " C A T " the same as "cat".
Here is the actual code that does this:

    pub fn normalize(word: &str) -> String {
        word.trim()
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphabetic())
            .collect()
    }

I have not tested what this will do for something like ß or Í. You may want to
normalize the text yourself before you give it to rana.

NOTE:

The cache keys character counts by a 128-bit polynomial hash of the counts
vector, so it is not limited to small alphabets and cannot confuse two
different counts that happen to share a digit pattern. Equality checks still
compare the full counts, so a hash collision could never produce a wrong
result.
"#
    .to_string()
}
