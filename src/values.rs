//! Unit-neutral value readers shared by style-resolution backends.

use mrk_css::css::Value;
use mrk_css::css::values::{Length, Percentage};

use crate::profile::{LenCtx, resolve_length};
use crate::properties::{GridLine, TrackSize};

/// Four-sided box edge values.
///
/// The unit is decided by the caller: points for a PDF renderer,
/// cells or columns for a terminal. `mrk-style` never converts units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
    /// Left edge.
    pub left: f32,
}

impl Edges {
    /// All four edges set to the same value.
    pub fn uniform(v: f32) -> Self {
        Edges {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    /// Combined left and right edges.
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    /// Combined top and bottom edges.
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// The four insets of a positioned element.
///
/// Each side is `Option`: `None` is CSS `auto`, which is *not* the same as
/// zero — `top: auto; bottom: 0` pins a box by its bottom edge, while
/// `top: 0; bottom: 0` stretches it. Storing the difference is what lets the
/// layout engine tell the two apart.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Inset {
    /// Distance from the containing block's top edge; `None` is `auto`.
    pub top: Option<f32>,
    /// Distance from the right edge.
    pub right: Option<f32>,
    /// Distance from the bottom edge.
    pub bottom: Option<f32>,
    /// Distance from the left edge.
    pub left: Option<f32>,
}

/// Read an identifier keyword from a value (e.g. `block`, `center`).
///
/// Identifiers arrive as `Value::Identifier` from the mrk-css parser.
pub fn keyword(value: &Value) -> Option<String> {
    match value {
        Value::Identifier(i) => Some(i.to_string()),
        _ => None,
    }
}

fn clean_family(s: &str) -> Option<String> {
    let s = s
        .trim()
        .trim_matches(|c| c == ',' || c == '\'' || c == '"' || c == ' ');

    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// First usable family name from a `font-family` list. The mrk-css
/// parser keeps quotes and trailing commas glued to idents, so both are
/// stripped.
pub fn first_family(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => clean_family(s.as_str()),
        Value::Identifier(i) => clean_family(&i.to_string()),
        Value::List(items) => items.iter().find_map(|v| match v {
            Value::String(s) => clean_family(s.as_str()),
            Value::Identifier(i) => clean_family(&i.to_string()),
            _ => None,
        }),
        _ => None,
    }
}

/// Identifier keywords of a value, in order: one for a lone identifier,
/// several for a space-separated list such as `row dense`.
pub fn keywords(value: &Value) -> Vec<String> {
    match value {
        Value::Identifier(i) => vec![i.to_string()],
        Value::List(items) => items.iter().filter_map(keyword).collect(),
        Value::Raw(raw) => raw.split_whitespace().map(str::to_string).collect(),
        Value::Ratio(r) => vec![format!("{} / {}", r.numerator(), r.denominator())],
        _ => Vec::new(),
    }
}

/// The source text a parsed value stands for, as far as it can be rebuilt.
///
/// The mrk-css parser flattens some nested functions (`repeat(3, minmax(0,
/// 1fr))` arrives as three loose arguments) and reads `1 / 3` as a ratio.
/// Grid values need the original spelling, so they are rebuilt here and
/// parsed from text rather than from the tree.
pub fn source_text(value: &Value) -> String {
    match value {
        Value::Integer(i) => i.value().to_string(),
        Value::Number(n) => n.value().to_string(),
        Value::Identifier(i) => i.to_string(),
        Value::String(s) => s.as_str().to_string(),
        Value::Raw(raw) => raw.to_string(),
        Value::Length(l) => format!("{}{}", l.value(), l.unit().suffix()),
        Value::Percentage(p) => format!("{}%", p.value()),
        Value::Ratio(r) => format!("{} / {}", r.numerator(), r.denominator()),
        Value::List(items) => items.iter().map(source_text).collect::<Vec<_>>().join(" "),
        Value::Function { name, args } => format!(
            "{name}({})",
            args.iter().map(source_text).collect::<Vec<_>>().join(", ")
        ),
        other => format!("{other:?}"),
    }
}

/// Split a track list into top-level tokens, respecting parentheses.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;

    for ch in text.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The arguments of `name(...)`, or `None` when the text is not that call.
fn call_args<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(name)?.strip_prefix('(')?;
    rest.strip_suffix(')')
}

/// One grid track: `auto`, a length, a fraction, or `minmax(min, max)`.
///
/// `min-content` and `max-content` read as `auto`: both need an intrinsic
/// measurement this crate does not make, and `auto` gives the layout engine
/// the same hook without a lying number.
pub fn track_size(value: &Value, lctx: &LenCtx) -> Option<TrackSize> {
    track_size_text(&source_text(value), lctx)
}

fn track_size_text(text: &str, lctx: &LenCtx) -> Option<TrackSize> {
    let text = text.trim();

    if let Some(args) = call_args(text, "minmax") {
        let mut parts = split_top_level(args, ',');
        let min = track_size_text(&parts.next()?, lctx)?;
        let max = track_size_text(&parts.next()?, lctx)?;
        return Some(TrackSize::MinMax(Box::new(min), Box::new(max)));
    }

    match text {
        "auto" | "min-content" | "max-content" => return Some(TrackSize::Auto),
        _ => {}
    }

    let number = text.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let unit = &text[number.len()..];
    let value: f32 = number.trim().parse().ok()?;

    match unit {
        // A bare zero is a valid length; any other unitless number is not.
        "" if value == 0.0 => Some(TrackSize::Length(0.0)),
        "fr" => Some(TrackSize::Fr(value)),
        "%" => Some(TrackSize::Length(resolve_length(
            &Value::Percentage(Percentage::new(value)),
            lctx,
        )?)),
        _ => {
            let length = length_value(value, unit)?;
            resolve_length(&length, lctx).map(TrackSize::Length)
        }
    }
}

/// A length value for a numeric token and its unit suffix.
fn length_value(value: f32, unit: &str) -> Option<Value> {
    let length = match unit {
        "px" => Length::px(value),
        "pt" => Length::pt(value),
        "pc" => Length::pc(value),
        "in" => Length::inches(value),
        "cm" => Length::cm(value),
        "mm" => Length::mm(value),
        "q" => Length::q(value),
        "em" => Length::em(value),
        "rem" => Length::rem(value),
        "ex" => Length::ex(value),
        "ch" => Length::ch(value),
        "vw" => Length::vw(value),
        "vh" => Length::vh(value),
        "vmin" => Length::vmin(value),
        "vmax" => Length::vmax(value),
        _ => return None,
    };
    Some(Value::Length(length))
}

/// Split on `sep` at paren depth zero.
fn split_top_level(text: &str, sep: char) -> impl Iterator<Item = String> + '_ {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;

    for ch in text.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            c if c == sep && depth == 0 => parts.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    parts.push(current);
    parts.into_iter().map(|p| p.trim().to_string())
}

/// A grid track list, with `repeat(n, …)` expanded.
///
/// Expansion happens here so the layout engine never meets a `repeat`: it
/// gets the tracks it will actually size, in order.
pub fn track_list(value: &Value, lctx: &LenCtx) -> Vec<TrackSize> {
    tracks_from_text(&source_text(value), lctx)
}

fn tracks_from_text(text: &str, lctx: &LenCtx) -> Vec<TrackSize> {
    let mut tracks = Vec::new();

    for token in tokens(text) {
        if let Some(args) = call_args(&token, "repeat") {
            let mut parts = split_top_level(args, ',');
            let Some(count) = parts.next().and_then(|n| n.parse::<usize>().ok()) else {
                continue;
            };
            let repeated: Vec<TrackSize> = parts
                .flat_map(|part| tracks_from_text(&part, lctx))
                .collect();
            if repeated.is_empty() {
                continue;
            }
            let total = count * repeated.len();
            tracks.extend(repeated.into_iter().cycle().take(total));
            continue;
        }
        if let Some(track) = track_size_text(&token, lctx) {
            tracks.push(track);
        }
    }
    tracks
}

/// A grid line: `auto`, a line index, or `span <n>`.
pub fn grid_line(value: &Value) -> Option<GridLine> {
    grid_line_text(&source_text(value))
}

fn grid_line_text(text: &str) -> Option<GridLine> {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        ["auto"] => Some(GridLine::Auto),
        [line] => line.parse().ok().map(GridLine::Line),
        ["span", count] => count.parse().ok().map(|n: usize| GridLine::Span(n.max(1))),
        _ => None,
    }
}

/// Both lines of a placement shorthand: `1 / 3`, `span 2 / 4`, `2`.
pub fn grid_placement(value: &Value) -> Option<(GridLine, GridLine)> {
    let text = source_text(value);
    let mut parts = text.split('/');
    let start = grid_line_text(parts.next()?)?;
    let end = match parts.next() {
        Some(rest) => grid_line_text(rest)?,
        None => GridLine::Auto,
    };
    Some((start, end))
}

/// All usable family names from a `font-family` list, in order.
pub fn family_list(value: &Value) -> Vec<String> {
    let collect = |v: &Value| match v {
        Value::String(s) => clean_family(s.as_str()),
        Value::Identifier(i) => clean_family(&i.to_string()),
        _ => None,
    };

    match value {
        Value::List(items) => items.iter().filter_map(collect).collect(),
        other => first_family(other).into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk_css::css::at_rules::RuleOrAtRule;
    use mrk_css::css::parse::parse_stylesheet;

    fn declared_value(css: &str, property: &str) -> Value {
        let sheet = parse_stylesheet(css);

        for item in sheet.items() {
            if let RuleOrAtRule::Rule(rule) = item
                && let Some(d) = rule
                    .declarations
                    .iter()
                    .find(|d| d.name.as_ref() == property)
            {
                return d.value.clone();
            }
        }

        panic!("property {property} not found in {css}");
    }

    #[test]
    fn uniform_and_sums() {
        let e = Edges::uniform(4.0);
        assert_eq!(e.horizontal(), 8.0);
        assert_eq!(e.vertical(), 8.0);
        assert_eq!(
            Edges::default(),
            Edges {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0
            }
        );
    }

    #[test]
    fn keyword_reads_identifiers() {
        assert_eq!(
            keyword(&Value::Identifier("block".into())),
            Some("block".to_string())
        );
        assert_eq!(keyword(&Value::List(vec![])), None);
    }

    #[test]
    fn first_family_from_a_list() {
        let v = declared_value(
            "a { font-family: \"Fira Sans\", sans-serif; }",
            "font-family",
        );
        assert_eq!(first_family(&v), Some("Fira Sans".to_string()));
    }

    #[test]
    fn first_family_single() {
        let v = declared_value("a { font-family: monospace; }", "font-family");
        assert_eq!(first_family(&v), Some("monospace".to_string()));
    }

    #[test]
    fn source_text_rebuilds_a_flattened_function() {
        // mrk-css splits the inner call into loose arguments; the value's own
        // text has to come back whole before a track list can be read.
        let v = declared_value(
            "a { grid-template-columns: repeat(3, minmax(0, 1fr)); }",
            "grid-template-columns",
        );
        assert_eq!(source_text(&v), "repeat(3, minmax(0, 1fr))");
    }

    #[test]
    fn source_text_reads_a_slash_as_a_ratio() {
        let v = declared_value("a { grid-column: 1 / 3; }", "grid-column");
        assert_eq!(source_text(&v), "1 / 3");
    }

    #[test]
    fn grid_lines_read_auto_a_index_and_a_span() {
        let cases = [
            ("a { grid-column-start: auto; }", "auto", GridLine::Auto),
            ("a { grid-column-start: 2; }", "2", GridLine::Line(2)),
            ("a { grid-column-start: -1; }", "-1", GridLine::Line(-1)),
            (
                "a { grid-column-start: span 3; }",
                "span 3",
                GridLine::Span(3),
            ),
        ];
        for (css, text, want) in cases {
            let v = declared_value(css, "grid-column-start");
            assert_eq!(grid_line(&v), Some(want), "{text}");
        }
    }
}
