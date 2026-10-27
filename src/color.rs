//! sRGB colors and CSS color-value conversion.

use mrk_css::css::Value;

/// An sRGB color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb8 {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Rgb8 {
    /// Opaque black.
    pub const BLACK: Rgb8 = Rgb8 { r: 0, g: 0, b: 0 };

    /// Build a color from its channel values.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb8 { r, g, b }
    }
}

/// Extract an [`Rgb8`] from a CSS `Value`, when it carries a color.
///
/// The value is converted to sRGB hex via [`mrk-css`](mrk_css)'s color
/// model, so HSL, OKLab, OKLCH, named, and hex colors all resolve.
pub fn color_from_value(value: &Value) -> Option<Rgb8> {
    let Value::Color(c) = value else { return None };
    let hex = c.clone().into_hex().ok()?;
    let h = hex.strip_prefix('#')?;

    if h.len() < 6 {
        return None;
    }

    Some(Rgb8 {
        r: u8::from_str_radix(&h[0..2], 16).ok()?,
        g: u8::from_str_radix(&h[2..4], 16).ok()?,
        b: u8::from_str_radix(&h[4..6], 16).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk_css::css::parse::parse_stylesheet;

    fn declared_value(css: &str, property: &str) -> Value {
        let sheet = parse_stylesheet(css);

        for item in sheet.items() {
            if let mrk_css::css::at_rules::RuleOrAtRule::Rule(rule) = item
                && let Some(d) = rule.declarations.iter().find(|d| d.name == property)
            {
                return d.value.clone();
            }
        }

        panic!("property {property} not found in {css}");
    }

    #[test]
    fn hex_color() {
        let v = declared_value("a { color: #3366ff; }", "color");
        assert_eq!(
            color_from_value(&v),
            Some(Rgb8 {
                r: 0x33,
                g: 0x66,
                b: 0xff
            })
        );
    }

    #[test]
    fn named_color() {
        let v = declared_value("a { color: red; }", "color");
        assert_eq!(color_from_value(&v), Some(Rgb8 { r: 255, g: 0, b: 0 }));
    }

    #[test]
    fn non_color_is_none() {
        let v = declared_value("a { color: inherit; }", "color");
        assert_eq!(color_from_value(&v), None);
    }
}
