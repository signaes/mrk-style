//! Unit-neutral value readers shared by style-resolution backends.

use mrk_css::css::Value;
use mrk_css::css::values::Length;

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
        // A percentage track is a fraction of the CONTAINING BLOCK'S inline size, which is not known when
        // a style is computed. Keeping the fraction is what lets the layout engine resolve it against the
        // right box; resolving it here measured it against the parent's font size, so `30%` became 4.8
        // pixels at 16px and every percentage track was silently wrong by an order of magnitude.
        "%" => Some(TrackSize::Percentage(value / 100.0)),
        _ => {
            let length = length_value(value, unit)?;
            resolve_length(&length, lctx).map(TrackSize::Length)
        }
    }
}

/// A length value for a numeric token and its unit suffix.
fn length_value(value: f32, unit: &str) -> Option<Value> {
    let length = match unit {
        "px" => Length::px(value).ok()?,
        "pt" => Length::pt(value).ok()?,
        "pc" => Length::pc(value).ok()?,
        "in" => Length::inches(value).ok()?,
        "cm" => Length::cm(value).ok()?,
        "mm" => Length::mm(value).ok()?,
        "q" => Length::q(value).ok()?,
        "em" => Length::em(value).ok()?,
        "rem" => Length::rem(value).ok()?,
        "ex" => Length::ex(value).ok()?,
        "ch" => Length::ch(value).ok()?,
        "vw" => Length::vw(value).ok()?,
        "vh" => Length::vh(value).ok()?,
        "vmin" => Length::vmin(value).ok()?,
        "vmax" => Length::vmax(value).ok()?,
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
///
/// Returns an empty list when the value cannot be resolved without a container — see
/// [`track_list_try`], which says which construct it was. Callers that need to report that rather than
/// silently get nothing should use the try form.
pub fn track_list(value: &Value, lctx: &LenCtx) -> Vec<TrackSize> {
    track_list_try(value, lctx).unwrap_or_default()
}

/// Why a track list could not be resolved without knowing its container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackError {
    /// `repeat(auto-fill, …)` or `repeat(auto-fit, …)`: the count depends on the container's width.
    RepeatFit {
        /// `auto-fill` or `auto-fit`.
        keyword: String,
        /// The track expression that would be repeated.
        track: String,
    },
}

impl std::fmt::Display for TrackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrackError::RepeatFit { keyword, track } => write!(
                f,
                "`repeat({keyword}, {track})` needs the container's inline size to know how many tracks fit"
            ),
        }
    }
}

/// The track list, or the construct that stopped it being resolved.
pub fn track_list_try(value: &Value, lctx: &LenCtx) -> Result<Vec<TrackSize>, TrackError> {
    tracks_from_text_try(&source_text(value), lctx)
}

fn tracks_from_text(text: &str, lctx: &LenCtx) -> Vec<TrackSize> {
    tracks_from_text_try(text, lctx).unwrap_or_default()
}

fn tracks_from_text_try(text: &str, lctx: &LenCtx) -> Result<Vec<TrackSize>, TrackError> {
    let mut tracks = Vec::new();

    for token in tokens(text) {
        if let Some(args) = call_args(&token, "repeat") {
            let mut parts = split_top_level(args, ',');
            let count_text = parts.next().unwrap_or_default();
            let count = count_text.trim();
            // `auto-fill` and `auto-fit` are counts only a container can answer. Dropping them produced an
            // EMPTY track list, which reads as "no grid" and is a lie: the grid exists, its column count
            // is unknown until something is laid out.
            if count.eq_ignore_ascii_case("auto-fill") || count.eq_ignore_ascii_case("auto-fit") {
                return Err(TrackError::RepeatFit {
                    keyword: count.to_ascii_lowercase(),
                    track: parts.collect::<Vec<_>>().join(","),
                });
            }
            let Some(count) = count.parse::<usize>().ok() else {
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
    Ok(tracks)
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

/// The CSS text for a size a computed style carries.
///
/// A computed style could be inspected but not written back, which meant no test could state the round trip
/// and no consumer could show a reader what the cascade decided. The unit is the medium's own: `mrk-style`
/// never converts, so a length prints as it was resolved.
impl std::fmt::Display for crate::properties::Dimension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::properties::Dimension;
        match self {
            Dimension::Auto => f.write_str("auto"),
            Dimension::Length(points) => write!(f, "{}px", trim(*points)),
            Dimension::Percent(fraction) => write!(f, "{}%", trim(fraction * 100.0)),
        }
    }
}

/// The CSS text for one grid track.
impl std::fmt::Display for TrackSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrackSize::Auto => f.write_str("auto"),
            TrackSize::Length(points) => write!(f, "{}px", trim(*points)),
            TrackSize::Percentage(fraction) => write!(f, "{}%", trim(fraction * 100.0)),
            TrackSize::Fr(fraction) => write!(f, "{}fr", trim(*fraction)),
            TrackSize::MinMax(min, max) => write!(f, "minmax({min}, {max})"),
        }
    }
}

/// The CSS text for a grid line reference.
impl std::fmt::Display for GridLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GridLine::Auto => f.write_str("auto"),
            GridLine::Line(index) => write!(f, "{index}"),
            GridLine::Span(tracks) => write!(f, "span {tracks}"),
        }
    }
}

/// A number without the trailing zeros a `{:?}`-style float would print: `52` rather than `52.0`, and
/// `52.5` rather than `52.50000000000001`.
fn trim(value: f32) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if (rounded - rounded.trunc()).abs() < f32::EPSILON {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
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
    fn length_value_accepts_supported_units_and_rejects_bad_input() {
        for suffix in [
            "px", "pt", "pc", "in", "cm", "mm", "q", "em", "rem", "ex", "ch", "vw", "vh", "vmin",
            "vmax",
        ] {
            let Some(Value::Length(length)) = length_value(2.5, suffix) else {
                panic!("{suffix} should construct a length");
            };
            assert_eq!(length.value(), 2.5, "{suffix}");
            assert_eq!(length.unit().suffix(), suffix, "{suffix}");
        }

        for suffix in ["", "%", "fr", "cap", "bogus"] {
            assert!(length_value(1.0, suffix).is_none(), "{suffix}");
        }

        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(length_value(value, "px").is_none(), "{value}");
        }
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

    /// A context with nothing special: the tracks under test do not depend on the profile.
    fn context() -> LenCtx<'static> {
        static PROFILE: std::sync::OnceLock<crate::profile::StyleProfile> =
            std::sync::OnceLock::new();
        let profile = PROFILE.get_or_init(crate::profile::StyleProfile::screen_px);
        LenCtx::new(profile, 16.0, None, 0.0)
    }

    #[test]
    fn a_percentage_track_stays_a_fraction_of_the_container() {
        // Resolving it here measured it against the parent's FONT SIZE: `30%` became 4.8 at 16px, which is
        // wrong by whatever the container and the type size differ by — always, for a real grid.
        let v = declared_value(
            "p { grid-template-columns: 30% 70%; }",
            "grid-template-columns",
        );
        let tracks = track_list(&v, &context());
        assert_eq!(
            tracks,
            vec![TrackSize::Percentage(0.3), TrackSize::Percentage(0.7)]
        );
    }

    #[test]
    fn repeat_with_a_count_still_expands() {
        let v = declared_value(
            "p { grid-template-columns: repeat(3, 1fr); }",
            "grid-template-columns",
        );
        let tracks = track_list(&v, &context());
        assert_eq!(tracks, vec![TrackSize::Fr(1.0); 3]);
    }

    #[test]
    fn auto_fill_is_an_error_that_names_itself_rather_than_an_empty_list() {
        // An empty list reads as "no grid"; the grid exists and its column count depends on the container.
        let v = declared_value(
            "p { grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); }",
            "grid-template-columns",
        );
        let error = track_list_try(&v, &context()).expect_err("refused");
        assert_eq!(
            error,
            TrackError::RepeatFit {
                keyword: "auto-fill".to_string(),
                track: "minmax(100px, 1fr)".to_string()
            }
        );
        assert!(
            error.to_string().contains("container's inline size"),
            "{error}"
        );
        assert!(
            track_list(&v, &context()).is_empty(),
            "the plain form still says nothing"
        );
    }
}
