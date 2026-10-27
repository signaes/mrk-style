//! `@media` query evaluation against a viewport width.

/// Does an `@media` query apply at viewport width `viewport_px`?
///
/// - `print` queries apply, `screen` queries don't (both backends emit a
///   fixed-size medium rather than a scrollable screen).
/// - `(min-width: Npx)` / `(max-width: Npx)` compare against the viewport
///   width; several `and`-ed conditions all must hold.
/// - Anything unrecognized applies (lenient).
pub(crate) fn media_applies(query: &str, viewport_px: f32) -> bool {
    let q = query.to_lowercase();

    if q.contains("screen") && !q.contains("print") {
        return false;
    }

    if q.contains("print") {
        return true;
    }

    for (feature, want_lte) in [("max-width", true), ("min-width", false)] {
        let mut rest = q.as_str();

        while let Some(i) = rest.find(feature) {
            rest = &rest[i + feature.len()..];
            let Some(colon) = rest.find(':') else {
                continue;
            };
            let after = rest[colon + 1..].trim_start();
            let num: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let Ok(n) = num.parse::<f32>() else { continue };
            // Assume px (the only sane unit in media queries here).

            let applies = if want_lte {
                viewport_px <= n
            } else {
                viewport_px >= n
            };

            if !applies {
                return false;
            }

            rest = after;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_excluded_print_included() {
        assert!(!media_applies("screen", 800.0));
        assert!(media_applies("print", 800.0));
    }

    #[test]
    fn min_max_width() {
        assert!(media_applies("(min-width: 600px)", 800.0));
        assert!(!media_applies("(min-width: 900px)", 800.0));
        assert!(media_applies("(max-width: 900px)", 800.0));
        assert!(!media_applies("(max-width: 700px)", 800.0));
    }

    #[test]
    fn several_conditions_all_hold() {
        assert!(media_applies(
            "(min-width: 600px) and (max-width: 900px)",
            800.0
        ));
        assert!(!media_applies(
            "(min-width: 600px) and (max-width: 700px)",
            800.0
        ));
    }

    #[test]
    fn unknown_applies() {
        assert!(media_applies("(orientation: portrait)", 800.0));
    }
}
