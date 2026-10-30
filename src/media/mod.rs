//! `@media` query evaluation.
//!
//! A query is evaluated against a [`MediaEnv`]: the medium being rendered
//! (`screen` or `print`), its viewport width, and the user preferences a
//! renderer was told about (color scheme and reduced motion). The medium
//! itself is declared once on the [`StyleProfile`](crate::StyleProfile);
//! the preferences are per render and ride on the element context.
//!
//! Evaluation is lenient where CSS says nothing useful: a query naming a
//! medium or feature this crate does not model applies, because a
//! stylesheet that was not fully understood should not silently vanish.
//! A *known* preference feature with an unrecognized value does not
//! apply — `prefers-color-scheme: bogus` matches no real scheme.

mod features;
mod query;

use crate::profile::StyleProfile;
use crate::selector::ElemCtx;

/// The medium a render targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaType {
    /// A scrollable screen, such as a terminal.
    Screen,
    /// A fixed-size page, such as PDF output.
    Print,
}

/// The color scheme the viewer prefers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorScheme {
    /// A light background.
    Light,
    /// A dark background.
    ///
    /// The default: most terminals are dark, and guessing light would
    /// paint a bright background onto one the moment a theme uses
    /// `prefers-color-scheme`.
    #[default]
    Dark,
}

/// Whether the viewer prefers reduced motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionPreference {
    /// No preference was expressed.
    #[default]
    NoPreference,
    /// The viewer asked for less animation.
    Reduce,
}

/// Everything a media query is evaluated against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaEnv {
    /// The medium being rendered.
    pub media_type: MediaType,
    /// Viewport width in CSS pixels.
    pub viewport_width_px: f32,
    /// The viewer's preferred color scheme.
    pub color_scheme: ColorScheme,
    /// The viewer's motion preference.
    pub motion: MotionPreference,
}

impl MediaEnv {
    /// Build an environment from its parts.
    pub const fn new(
        media_type: MediaType,
        viewport_width_px: f32,
        color_scheme: ColorScheme,
        motion: MotionPreference,
    ) -> Self {
        MediaEnv {
            media_type,
            viewport_width_px,
            color_scheme,
            motion,
        }
    }

    /// A screen environment with default preferences.
    pub const fn screen(viewport_width_px: f32) -> Self {
        MediaEnv::new(
            MediaType::Screen,
            viewport_width_px,
            ColorScheme::Dark,
            MotionPreference::NoPreference,
        )
    }

    /// Build the environment for `media_type`, taking the viewport width
    /// and preferences from `ctx`.
    pub fn for_medium(media_type: MediaType, ctx: &ElemCtx<'_>) -> Self {
        MediaEnv {
            media_type,
            viewport_width_px: ctx.viewport_width_px,
            color_scheme: ctx.color_scheme,
            motion: ctx.motion,
        }
    }
}

impl From<&ElemCtx<'_>> for MediaEnv {
    /// A screen environment: the default for anything that does not
    /// declare its medium through a [`StyleProfile`].
    fn from(ctx: &ElemCtx<'_>) -> Self {
        MediaEnv::for_medium(MediaType::Screen, ctx)
    }
}

impl StyleProfile {
    /// The environment `ctx` describes for this profile's medium.
    pub fn media_env(&self, ctx: &ElemCtx<'_>) -> MediaEnv {
        MediaEnv::for_medium(self.media_type, ctx)
    }
}

/// Does an `@media` query apply in `env`?
///
/// Comma-separated branches are OR-ed; the conditions inside a branch
/// are AND-ed. Empty input applies, as CSS requires.
pub(crate) fn media_applies(query: &str, env: &MediaEnv) -> bool {
    query
        .split(',')
        .any(|branch| query::branch_applies(branch, env))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN60: MediaEnv = MediaEnv::screen(60.0);
    const SCREEN600: MediaEnv = MediaEnv::screen(600.0);
    const SCREEN639: MediaEnv = MediaEnv::screen(639.0);
    const SCREEN640: MediaEnv = MediaEnv::screen(640.0);
    const SCREEN40: MediaEnv = MediaEnv::screen(40.0);
    const SCREEN30: MediaEnv = MediaEnv::screen(30.0);
    const SCREEN50: MediaEnv = MediaEnv::screen(50.0);
    const SCREEN50_LIGHT: MediaEnv = MediaEnv::new(
        MediaType::Screen,
        50.0,
        ColorScheme::Light,
        MotionPreference::NoPreference,
    );
    const SCREEN60_LIGHT: MediaEnv = MediaEnv::new(
        MediaType::Screen,
        60.0,
        ColorScheme::Light,
        MotionPreference::NoPreference,
    );
    const SCREEN60_REDUCE: MediaEnv = MediaEnv::new(
        MediaType::Screen,
        60.0,
        ColorScheme::Dark,
        MotionPreference::Reduce,
    );
    const PRINT80: MediaEnv = MediaEnv::new(
        MediaType::Print,
        80.0,
        ColorScheme::Dark,
        MotionPreference::NoPreference,
    );

    /// One row of the acceptance table.
    struct Case {
        /// The behavior this row pins, shown on failure.
        why: &'static str,
        /// The query under test.
        query: &'static str,
        /// The environment it is evaluated in.
        env: MediaEnv,
        /// Whether it must apply.
        applies: bool,
    }

    fn check(cases: &[Case]) {
        for case in cases {
            assert_eq!(
                media_applies(case.query, &case.env),
                case.applies,
                "{}: {:?}",
                case.why,
                case.query
            );
        }
    }

    #[test]
    fn media_type_cases() {
        check(&[
            Case {
                why: "empty query matches all",
                query: "",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "all",
                query: "all",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "screen applies on screen",
                query: "screen",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "screen excluded on print",
                query: "screen",
                env: PRINT80,
                applies: false,
            },
            Case {
                why: "print applies on print",
                query: "print",
                env: PRINT80,
                applies: true,
            },
            Case {
                why: "print excluded on screen",
                query: "print",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "only screen",
                query: "only screen",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "not screen on print",
                query: "not screen",
                env: PRINT80,
                applies: true,
            },
            Case {
                why: "not screen on screen",
                query: "not screen",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "comma list is OR",
                query: "screen, print",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "unknown type is lenient",
                query: "tv",
                env: SCREEN60,
                applies: true,
            },
        ]);
    }

    #[test]
    fn width_cases() {
        check(&[
            Case {
                why: "min-width is >=, boundary",
                query: "(min-width: 60px)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "min-width just over",
                query: "(min-width: 60.5px)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "max-width is <=, boundary",
                query: "(max-width: 60px)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "max-width just under",
                query: "(max-width: 59.9px)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "em resolves at 16px",
                query: "(min-width: 40em)",
                env: SCREEN640,
                applies: true,
            },
            Case {
                why: "em below",
                query: "(min-width: 40em)",
                env: SCREEN639,
                applies: false,
            },
            Case {
                why: "rem resolves",
                query: "(max-width: 2.5rem)",
                env: SCREEN40,
                applies: true,
            },
            Case {
                why: "case-insensitive",
                query: "(MIN-WIDTH: 60PX)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "no spaces",
                query: "(min-width:600px)",
                env: SCREEN600,
                applies: true,
            },
            Case {
                why: "unknown unit is lenient",
                query: "(min-width: 60vw)",
                env: SCREEN60,
                applies: true,
            },
        ]);
    }

    #[test]
    fn color_scheme_cases() {
        check(&[
            Case {
                why: "dark matches dark",
                query: "(prefers-color-scheme: dark)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "dark excluded on light",
                query: "(prefers-color-scheme: dark)",
                env: SCREEN60_LIGHT,
                applies: false,
            },
            Case {
                why: "light matches light",
                query: "(prefers-color-scheme: light)",
                env: SCREEN60_LIGHT,
                applies: true,
            },
            Case {
                why: "light excluded on dark",
                query: "(prefers-color-scheme: light)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "no-preference never matches dark",
                query: "(prefers-color-scheme: no-preference)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "no-preference never matches light",
                query: "(prefers-color-scheme: no-preference)",
                env: SCREEN60_LIGHT,
                applies: false,
            },
            Case {
                why: "invalid value is false",
                query: "(prefers-color-scheme: bogus)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "boolean form matches either",
                query: "(prefers-color-scheme)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "gated by type and scheme",
                query: "screen and (prefers-color-scheme: dark) and (min-width: 40px)",
                env: SCREEN50,
                applies: true,
            },
            Case {
                why: "same, wrong scheme",
                query: "screen and (prefers-color-scheme: dark) and (min-width: 40px)",
                env: SCREEN50_LIGHT,
                applies: false,
            },
        ]);
    }

    #[test]
    fn motion_cases() {
        check(&[
            Case {
                why: "reduce matches",
                query: "(prefers-reduced-motion: reduce)",
                env: SCREEN60_REDUCE,
                applies: true,
            },
            Case {
                why: "reduce excluded",
                query: "(prefers-reduced-motion: reduce)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "no-preference matches",
                query: "(prefers-reduced-motion: no-preference)",
                env: SCREEN60,
                applies: true,
            },
        ]);
    }

    #[test]
    fn combinators_and_leniency_cases() {
        check(&[
            Case {
                why: "and, both hold",
                query: "(min-width: 20px) and (max-width: 40px)",
                env: SCREEN30,
                applies: true,
            },
            Case {
                why: "and, one fails",
                query: "(min-width: 20px) and (max-width: 40px)",
                env: SCREEN50,
                applies: false,
            },
            Case {
                why: "OR across features",
                query: "(min-width: 100px), (prefers-color-scheme: dark)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "OR, neither holds",
                query: "(min-width: 100px), (prefers-color-scheme: light)",
                env: SCREEN60,
                applies: false,
            },
            Case {
                why: "unknown feature is lenient",
                query: "(orientation: portrait)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "unknown feature is lenient",
                query: "(min-height: 10px)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "malformed, no panic",
                query: "(min-width: px)",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "malformed, no panic",
                query: "(",
                env: SCREEN60,
                applies: true,
            },
            Case {
                why: "dangling and",
                query: "screen and",
                env: SCREEN60,
                applies: true,
            },
        ]);
    }

    #[test]
    fn the_default_element_context_is_a_dark_screen() {
        let ctx = ElemCtx::default();
        let env = MediaEnv::from(&ctx);

        assert_eq!(env.media_type, MediaType::Screen);
        assert_eq!(env.color_scheme, ColorScheme::Dark);
        assert_eq!(env.motion, MotionPreference::NoPreference);
        assert_eq!(env.viewport_width_px, 0.0);
    }

    #[test]
    fn a_profile_supplies_the_medium_and_the_context_supplies_the_rest() {
        let profile = StyleProfile {
            media_type: MediaType::Print,
            scale: crate::UnitScale::PT,
            vh_factor: None,
            ex_units: false,
            initial: |_| {},
            ua_defaults: |_, _| {},
        };
        let ctx = ElemCtx {
            color_scheme: ColorScheme::Light,
            ..ElemCtx::default()
        };
        let env = profile.media_env(&ctx);

        assert_eq!(env.media_type, MediaType::Print);
        assert_eq!(env.color_scheme, ColorScheme::Light);
    }
}
