//! Unit-neutral value readers shared by style-resolution backends.

use mrk_css::css::Value;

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

/// Read an identifier keyword from a value (e.g. `block`, `center`).
///
/// Identifiers arrive as `Value::Identifier` from the mrk-css parser.
pub fn keyword(value: &Value) -> Option<String> {
    match value {
        Value::Identifier(i) => Some(i.to_string()),
        _ => None,
    }
}

/// First usable family name from a `font-family` list. The mrk-css
/// parser keeps quotes and trailing commas glued to idents, so both are
/// stripped.
pub fn first_family(value: &Value) -> Option<String> {
    let clean = |s: &str| {
        let s = s
            .trim()
            .trim_matches(|c| c == ',' || c == '\'' || c == '"' || c == ' ');

        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    };

    match value {
        Value::String(s) => clean(s.as_str()),
        Value::Identifier(i) => clean(&i.to_string()),
        Value::List(items) => items.iter().find_map(|v| match v {
            Value::String(s) => clean(s.as_str()),
            Value::Identifier(i) => clean(&i.to_string()),
            _ => None,
        }),
        _ => None,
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
}
