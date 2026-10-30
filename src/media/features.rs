//! Media features: the `(name: value)` half of a media query.
//!
//! Features are deliberately split from parsing: [`Feature::parse`] names
//! the feature, and one `match` decides what that feature compares.

use super::{ColorScheme, MediaEnv, MotionPreference};

/// A media feature this crate understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Feature {
    /// `(min-width: …)`: the viewport is at least this wide.
    MinWidth,
    /// `(max-width: …)`: the viewport is at most this wide.
    MaxWidth,
    /// `(prefers-color-scheme: dark|light)`.
    ColorScheme,
    /// `(prefers-reduced-motion: reduce|no-preference)`.
    ReducedMotion,
    /// A feature this crate does not model; lenient by design.
    Unknown,
}

/// The direction a width comparison runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    /// `min-width`
    AtLeast,
    /// `max-width`
    AtMost,
}

impl Feature {
    /// Name a feature, case-insensitively.
    pub(crate) fn parse(name: &str) -> Self {
        let name = name.trim().to_ascii_lowercase();

        match name.as_str() {
            "min-width" => Feature::MinWidth,
            "max-width" => Feature::MaxWidth,
            "prefers-color-scheme" => Feature::ColorScheme,
            "prefers-reduced-motion" => Feature::ReducedMotion,
            _ => Feature::Unknown,
        }
    }
}

/// Does `(name: value)` hold in `env`?
///
/// - A feature this crate does not know holds: an unknown query is
///   treated as applicable rather than silently dropping a stylesheet.
/// - A known width feature whose value is not a length holds: a
///   misspelled unit is a typo, not a reason to disable a breakpoint.
/// - A known preference feature with an unrecognized value does *not*
///   hold: `prefers-color-scheme: bogus` never matches a real scheme.
pub(crate) fn feature_applies(name: &str, value: Option<&str>, env: &MediaEnv) -> bool {
    match Feature::parse(name) {
        Feature::MinWidth => width_applies(value, env, Comparison::AtLeast),
        Feature::MaxWidth => width_applies(value, env, Comparison::AtMost),
        Feature::ColorScheme => color_scheme_applies(value, env),
        Feature::ReducedMotion => motion_applies(value, env),
        Feature::Unknown => true,
    }
}

fn width_applies(value: Option<&str>, env: &MediaEnv, comparison: Comparison) -> bool {
    let Some(value) = value else {
        return true;
    };

    let Some(px) = length_px(value) else {
        return true;
    };

    match comparison {
        Comparison::AtLeast => env.viewport_width_px >= px,
        Comparison::AtMost => env.viewport_width_px <= px,
    }
}

fn color_scheme_applies(value: Option<&str>, env: &MediaEnv) -> bool {
    let Some(value) = value else {
        return true;
    };

    match value.trim().to_ascii_lowercase().as_str() {
        "dark" => env.color_scheme == ColorScheme::Dark,
        "light" => env.color_scheme == ColorScheme::Light,
        _ => false,
    }
}

fn motion_applies(value: Option<&str>, env: &MediaEnv) -> bool {
    let Some(value) = value else {
        return true;
    };

    match value.trim().to_ascii_lowercase().as_str() {
        "reduce" => env.motion == MotionPreference::Reduce,
        "no-preference" => env.motion == MotionPreference::NoPreference,
        _ => false,
    }
}

/// Resolve a CSS length to CSS pixels.
///
/// `px` is exact, `em` and `rem` resolve against the 16px root font size
/// media queries use (they do not follow the page's own `font-size`).
/// Any other unit is unsupported and returns `None`.
fn length_px(raw: &str) -> Option<f32> {
    let raw = raw.trim().to_ascii_lowercase();
    let split = raw
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(raw.len());
    let (number, unit) = raw.split_at(split);
    let number: f32 = number.trim().parse().ok()?;

    match unit {
        "" | "px" => Some(number),
        "em" | "rem" => Some(number * 16.0),
        _ => None,
    }
}
