//! Parsing one branch of an `@media` query.
//!
//! A query is a comma-separated list of branches; each branch is an
//! optional qualifier (`only`/`not`), an optional media type, and any
//! number of `and`-ed `(feature)` conditions. The syntax is small enough
//! that a scanner over words and parenthesized groups is clearer than a
//! full tokenizer.

use super::features::feature_applies;
use super::{MediaEnv, MediaType};

/// How a media type is qualified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Qualifier {
    /// No qualifier.
    None,
    /// `only`, which exists only to hide the query from old browsers.
    Only,
    /// `not`, which negates the media type.
    Not,
}

/// The medium a query names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaKind {
    /// `all`
    All,
    /// `screen`
    Screen,
    /// `print`
    Print,
    /// A medium this crate does not model; lenient by design.
    Unknown,
}

impl MediaKind {
    fn parse(word: &str) -> Self {
        match word {
            "all" => MediaKind::All,
            "screen" => MediaKind::Screen,
            "print" => MediaKind::Print,
            _ => MediaKind::Unknown,
        }
    }
}

/// A word or a parenthesized group from a media query.
#[derive(Debug, Clone, Copy)]
enum Token<'a> {
    /// An unparenthesized word: a qualifier, a type, or `and`.
    Word(&'a str),
    /// The text inside `(…)`, without the parentheses.
    Group(&'a str),
}

/// Evaluate one comma-separated branch of a media query.
pub(crate) fn branch_applies(branch: &str, env: &MediaEnv) -> bool {
    let tokens = tokenize(branch);
    let mut index = 0;

    let qualifier = match tokens.first() {
        Some(Token::Word(word)) if word.eq_ignore_ascii_case("not") => {
            index += 1;
            Qualifier::Not
        }
        Some(Token::Word(word)) if word.eq_ignore_ascii_case("only") => {
            index += 1;
            Qualifier::Only
        }
        _ => Qualifier::None,
    };

    let kind = match tokens.get(index) {
        Some(Token::Word(word)) => {
            index += 1;
            Some(MediaKind::parse(&word.to_ascii_lowercase()))
        }
        _ => None,
    };

    let conditions_hold = conditions_hold(&tokens[index..], env);

    type_applies(qualifier, kind, env) && conditions_hold
}

/// Every `(feature)` condition in `tokens` must hold.
///
/// Unknown words are ignored and dangling `and`s are harmless: a query
/// that is not understood must not disable a stylesheet.
fn conditions_hold(tokens: &[Token<'_>], env: &MediaEnv) -> bool {
    tokens.iter().all(|token| match token {
        Token::Word(_) => true,
        Token::Group(group) => {
            let (name, value) = split_feature(group);
            feature_applies(name, value, env)
        }
    })
}

fn type_applies(qualifier: Qualifier, kind: Option<MediaKind>, env: &MediaEnv) -> bool {
    let Some(kind) = kind else {
        return true;
    };

    match kind {
        MediaKind::Unknown => true,
        MediaKind::All => qualifier != Qualifier::Not,
        MediaKind::Screen => qualified(env.media_type == MediaType::Screen, qualifier),
        MediaKind::Print => qualified(env.media_type == MediaType::Print, qualifier),
    }
}

fn qualified(matches: bool, qualifier: Qualifier) -> bool {
    match qualifier {
        Qualifier::Not => !matches,
        Qualifier::Only | Qualifier::None => matches,
    }
}

fn split_feature(group: &str) -> (&str, Option<&str>) {
    match group.split_once(':') {
        Some((name, value)) => (name.trim(), Some(value.trim())),
        None => (group.trim(), None),
    }
}

/// Split a query into words and parenthesized groups.
///
/// An unterminated `(` yields a group running to the end of the branch,
/// so malformed input becomes an unknown feature rather than a panic.
fn tokenize(branch: &str) -> Vec<Token<'_>> {
    let bytes = branch.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b' ' | b'\t' | b'\n' | b'\r' => index += 1,
            b'(' => {
                let start = index + 1;
                let closing = bytes[start..]
                    .iter()
                    .position(|byte| *byte == b')')
                    .map(|offset| start + offset);
                let (end, next) = match closing {
                    Some(end) => (end, end + 1),
                    None => (bytes.len(), bytes.len()),
                };

                tokens.push(Token::Group(&branch[start..end]));
                index = next;
            }
            _ => {
                let start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'('
                {
                    index += 1;
                }

                tokens.push(Token::Word(&branch[start..index]));
            }
        }
    }

    tokens
}
