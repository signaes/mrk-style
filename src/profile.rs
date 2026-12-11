//! Unit systems and medium profiles.
//!
//! CSS is written in CSS pixels and relative units; every renderer
//! resolves those into the unit its own layout engine measures in. A
//! page measures in points, a screen (or a terminal's cell grid, before
//! it is rounded to whole cells) in CSS pixels.
//!
//! [`UnitScale`] is that single factor and nothing else. Everything else
//! that makes one medium's cascade differ from another's — its
//! user-agent defaults, the initial values it starts from, and the
//! geometry viewport units resolve against — is a [`StyleProfile`].

use mrk_css::css::Value;
use mrk_css::css::values::LengthUnit;

use crate::computed::ComputedStyle;
use crate::media::MediaType;
use crate::values::Edges;

/// The unit system a renderer resolves CSS lengths into.
///
/// Everything is expressed relative to the CSS pixel, because that is
/// the unit authors write: a page takes `0.75` units per CSS pixel
/// (96 px = 72 pt), a screen surface takes `1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitScale {
    /// Units per CSS pixel (`0.75` in points, `1.0` in CSS pixels).
    pub units_per_px: f32,
    /// The root font size: what `rem` and a percentage `font-size`
    /// resolve against, and the initial `font-size`. `12` in points is
    /// the same physical size as `16` in CSS pixels.
    pub root_font_size: f32,
}

impl UnitScale {
    /// Points (72 to the inch) — a printed page.
    pub const PT: UnitScale = UnitScale {
        units_per_px: 0.75,
        root_font_size: 12.0,
    };

    /// CSS pixels — a screen surface, or a terminal measured in CSS px
    /// before its layout pass rounds lengths to whole cells.
    pub const PX: UnitScale = UnitScale {
        units_per_px: 1.0,
        root_font_size: 16.0,
    };

    /// Design points — a design point is a point on any target.
    ///
    /// A design tool authors in CSS pixels and the native target draws
    /// them as points of its own grid, so a length is reinterpreted
    /// rather than converted: `32px` stays `32`. The numbers are the
    /// design's numbers, whichever medium renders them, which is why the
    /// scale matches [`UnitScale::PX`] exactly. Lengths written in `pt`
    /// still follow the CSS ratio (96 px to the inch), as everywhere
    /// else; authors of a design write pixels.
    pub const DESIGN_PT: UnitScale = UnitScale {
        units_per_px: 1.0,
        root_font_size: 16.0,
    };

    /// Units per point: `1.0` when measuring in points, `4/3` when
    /// measuring in CSS pixels or design points (96 px to the inch).
    pub fn units_per_pt(&self) -> f32 {
        self.units_per_px / 0.75
    }

    /// Convert a viewport width (authored in CSS px) into this system's
    /// units.
    pub fn units(&self, viewport_width_px: f32) -> f32 {
        viewport_width_px * self.units_per_px
    }
}

/// How one medium resolves CSS: its unit system, the initial values that
/// differ from the shared CSS initial, and its user-agent defaults.
///
/// A renderer builds one profile and passes it to [`compute_style`]; the
/// cascade driver, the property set, and the computed style itself are
/// shared, while the things that are genuinely medium-specific — what a
/// page starts colored black but a terminal starts unset, which elements
/// a terminal underlines — stay with the medium:
///
/// ```ignore
/// const PROFILE: StyleProfile = StyleProfile {
///     media_type: MediaType::Print,
///     scale: UnitScale::PT,
///     vh_factor: Some(1.414),
///     ex_units: false,
///     initial: page_initial,
///     ua_defaults: page_ua_defaults,
/// };
/// ```
///
/// [`compute_style`]: crate::compute_style
#[derive(Debug, Clone, Copy)]
pub struct StyleProfile {
    /// The medium this profile renders, which decides whether `@media
    /// screen` and `@media print` apply.
    pub media_type: MediaType,
    /// The unit system every resolved length is expressed in.
    pub scale: UnitScale,
    /// `1vh` as a multiple of the viewport width, for media whose height
    /// follows the page ratio (`1.414` approximates A4). `None` when the
    /// medium has no height axis, so `vh` stays unresolved — the same
    /// rule decides whether `vmax` scales with the height.
    pub vh_factor: Option<f32>,
    /// Whether `ex`, `ch`, and `cap` resolve against the font size as an
    /// x-height approximation. Page layout leaves them unresolved.
    pub ex_units: bool,
    /// Medium-specific initial values, applied on top of the shared CSS
    /// initial.
    pub initial: fn(&mut ComputedStyle),
    /// Medium user-agent defaults, by element name.
    pub ua_defaults: fn(&str, &mut ComputedStyle),
}

/// Everything a relative length needs in order to resolve.
///
/// Built once per declaration by [`apply_declaration`] and handed to
/// [`resolve_length`] and [`expand_edges`].
///
/// [`apply_declaration`]: crate::apply_declaration
#[derive(Debug, Clone, Copy)]
pub struct LenCtx<'a> {
    /// The medium's profile (unit system and viewport rules).
    pub profile: &'a StyleProfile,
    /// The element's own font size, in profile units (`em`).
    pub font_size: f32,
    /// The parent's font size, in profile units (percentages). Falls back
    /// to the profile's root font size when there is no parent.
    pub parent_size: f32,
    /// Viewport width in profile units; `0.0` when geometry is unknown.
    pub viewport_width: f32,
}

impl<'a> LenCtx<'a> {
    /// Build a context for an element with the given parent style and a
    /// viewport already converted into the profile's units.
    pub fn new(
        profile: &'a StyleProfile,
        font_size: f32,
        parent: Option<&ComputedStyle>,
        viewport_width: f32,
    ) -> Self {
        LenCtx {
            profile,
            font_size,
            parent_size: parent
                .map(|p| p.font_size)
                .unwrap_or(profile.scale.root_font_size),
            viewport_width,
        }
    }
}

/// Resolve one CSS value to a length in the profile's units, or `None`
/// when the value carries no length (an unsupported unit, a keyword, a
/// color).
///
/// Absolute units go through the profile's [`UnitScale`]; `em` resolves
/// against the element's font size, `%` against the parent's font size
/// (box percentages stay a [`Dimension`](crate::Dimension) instead — see
/// `apply_declaration`), and the viewport units against the viewport
/// width the context carries.
pub fn resolve_length(value: &Value, lctx: &LenCtx) -> Option<f32> {
    let scale = lctx.profile.scale;

    match value {
        Value::Length(l) => {
            let v = l.value();

            Some(match l.unit() {
                LengthUnit::Pt => v * scale.units_per_pt(),
                LengthUnit::Px => v * scale.units_per_px,
                LengthUnit::Pc => v * 12.0 * scale.units_per_pt(),
                LengthUnit::In => v * 72.0 * scale.units_per_pt(),
                LengthUnit::Cm => v * 72.0 / 2.54 * scale.units_per_pt(),
                LengthUnit::Mm | LengthUnit::Q => v * 72.0 / 25.4 * scale.units_per_pt(),
                LengthUnit::Em => v * lctx.font_size,
                LengthUnit::Rem => v * scale.root_font_size,
                // `ex`/`ch`/`cap` approximate half the font size.
                LengthUnit::Ex | LengthUnit::Ch | LengthUnit::Cap if lctx.profile.ex_units => {
                    v * 0.5 * lctx.font_size
                }
                // `1vw` is 1% of the viewport width; `vh` needs a height,
                // and `vmax` the taller of the two axes.
                LengthUnit::Vw | LengthUnit::Vmin => v / 100.0 * lctx.viewport_width,
                LengthUnit::Vmax => {
                    v / 100.0 * lctx.viewport_width * lctx.profile.vh_factor.unwrap_or(1.0)
                }
                LengthUnit::Vh => {
                    let factor = lctx.profile.vh_factor?;
                    v / 100.0 * lctx.viewport_width * factor
                }
                _ => return None,
            })
        }
        Value::Percentage(p) => Some(p.value() / 100.0 * lctx.parent_size),
        Value::Integer(i) if i.value() == 0 => Some(0.0),
        _ => None,
    }
}

/// CSS 1→4 edge expansion (`padding: a b c d`) into [`Edges`], for the
/// shorthands whose values are lengths: `padding`, `border-width`, and
/// the `@page` margin shorthand.
///
/// Items that do not resolve to a length are dropped, so an unsupported
/// unit simply leaves that edge out of the expansion.
pub fn expand_edges(value: &Value, lctx: &LenCtx, edges: &mut Edges) {
    let values: Vec<f32> = match value {
        Value::List(items) => items
            .iter()
            .filter_map(|v| resolve_length(v, lctx))
            .collect(),
        v => resolve_length(v, lctx).into_iter().collect(),
    };

    match values.as_slice() {
        [all] => *edges = Edges::uniform(*all),
        [v, h] => {
            *edges = Edges {
                top: *v,
                right: *h,
                bottom: *v,
                left: *h,
            }
        }
        [t, h, b] => {
            *edges = Edges {
                top: *t,
                right: *h,
                bottom: *b,
                left: *h,
            }
        }
        [t, r, b, l] => {
            *edges = Edges {
                top: *t,
                right: *r,
                bottom: *b,
                left: *l,
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk_css::css::Value;
    use mrk_css::css::parse::parse_stylesheet;

    /// The medium is what turns one authored value into two numbers.
    fn lctx<'a>(profile: &'a StyleProfile, font_size: f32) -> LenCtx<'a> {
        LenCtx::new(profile, font_size, None, 600.0)
    }

    fn declared(css: &str, property: &str) -> Value {
        use mrk_css::css::at_rules::RuleOrAtRule;

        for item in parse_stylesheet(css).items() {
            if let RuleOrAtRule::Rule(rule) = item
                && let Some(d) = rule.declarations.iter().find(|d| d.name == property)
            {
                return d.value.clone();
            }
        }

        panic!("property {property} not found in {css}");
    }

    #[cfg(test)]
    impl StyleProfile {
        /// A screen profile in CSS pixels, for tests whose subject does not depend on the medium.
        pub fn screen_px() -> StyleProfile {
            StyleProfile {
                media_type: MediaType::Screen,
                scale: UnitScale::PX,
                vh_factor: None,
                ex_units: false,
                initial: |_| {},
                ua_defaults: |_, _| {},
            }
        }
    }

    fn profile(scale: UnitScale) -> StyleProfile {
        StyleProfile {
            media_type: MediaType::Screen,
            scale,
            vh_factor: None,
            ex_units: false,
            initial: |_| {},
            ua_defaults: |_, _| {},
        }
    }

    #[test]
    fn absolute_units_convert_through_the_scale() {
        let page_profile = profile(UnitScale::PT);
        let screen_profile = profile(UnitScale::PX);
        let page = lctx(&page_profile, 12.0);
        let screen = lctx(&screen_profile, 16.0);
        let v = declared("p { x: 1in; }", "x");

        assert_eq!(resolve_length(&v, &page), Some(72.0));
        assert_eq!(resolve_length(&v, &screen), Some(96.0));

        let px = declared("p { x: 12px; }", "x");
        assert_eq!(resolve_length(&px, &page), Some(9.0));
        assert_eq!(resolve_length(&px, &screen), Some(12.0));
    }

    #[test]
    fn design_points_reinterpret_the_css_pixel() {
        let design_profile = profile(UnitScale::DESIGN_PT);
        let screen_profile = profile(UnitScale::PX);

        // One CSS pixel is one design point: nothing is converted.
        assert_eq!(UnitScale::DESIGN_PT.units_per_px, 1.0);
        assert_eq!(
            resolve_length(
                &declared("p { x: 32px; }", "x"),
                &lctx(&design_profile, 16.0)
            ),
            Some(32.0)
        );

        // The same declarations produce the same numbers under both
        // scales, which is the point: a native target computes the
        // design's numbers.
        for css in [
            "p { x: 32px; }",
            "p { x: 12.5px; }",
            "p { x: 0.5px; }",
            "p { x: 2em; }",
            "p { x: 2rem; }",
            "p { x: 50%; }",
            "p { x: 10vw; }",
        ] {
            let v = declared(css, "x");
            assert_eq!(
                resolve_length(&v, &lctx(&design_profile, 20.0)),
                resolve_length(&v, &lctx(&screen_profile, 20.0)),
                "{css}"
            );
        }
    }

    #[test]
    fn em_and_rem_resolve_against_font_and_root_sizes() {
        let page_profile = profile(UnitScale::PT);
        let screen_profile = profile(UnitScale::PX);
        let page = lctx(&page_profile, 24.0);
        let em = declared("p { x: 2em; }", "x");
        let rem = declared("p { x: 2rem; }", "x");

        assert_eq!(resolve_length(&em, &page), Some(48.0));
        // 2rem is 24pt on a page, 32px on a screen: the same physical size.
        assert_eq!(resolve_length(&rem, &page), Some(24.0));
        assert_eq!(
            resolve_length(&rem, &lctx(&screen_profile, 16.0)),
            Some(32.0)
        );
    }

    #[test]
    fn percentage_resolves_against_the_parent_font_size() {
        let profile = profile(UnitScale::PX);
        let v = declared("p { x: 50%; }", "x");
        let mut lctx = lctx(&profile, 16.0);
        lctx.parent_size = 30.0;

        assert_eq!(resolve_length(&v, &lctx), Some(15.0));
    }

    #[test]
    fn viewport_units_need_a_height_axis() {
        let mut with_height = profile(UnitScale::PT);
        with_height.vh_factor = Some(1.414);
        let terminal_profile = profile(UnitScale::PX);
        let vh = declared("p { x: 10vh; }", "x");
        let vmax = declared("p { x: 10vmax; }", "x");

        // A page approximates its height from its width ratio.
        let page_ctx = lctx(&with_height, 12.0);
        assert!((resolve_length(&vh, &page_ctx).unwrap() - 84.84).abs() < 1e-3);
        assert!((resolve_length(&vmax, &page_ctx).unwrap() - 84.84).abs() < 1e-3);

        // A terminal grid has no height axis: `vh` stays unresolved and
        // `vmax` collapses onto the width.
        let terminal = lctx(&terminal_profile, 16.0);
        assert_eq!(resolve_length(&vh, &terminal), None);
        assert_eq!(resolve_length(&vmax, &terminal), Some(60.0));
    }

    #[test]
    fn ex_units_are_opt_in() {
        let ex = declared("p { x: 2ex; }", "x");
        let mut medium = profile(UnitScale::PX);
        medium.ex_units = true;
        let page_profile = profile(UnitScale::PT);

        assert_eq!(resolve_length(&ex, &lctx(&medium, 20.0)), Some(20.0));
        assert_eq!(resolve_length(&ex, &lctx(&page_profile, 20.0)), None);
    }

    #[test]
    fn non_lengths_are_unresolved() {
        let page_profile = profile(UnitScale::PT);
        let lctx = lctx(&page_profile, 12.0);

        for css in ["p { x: auto; }", "p { x: red; }", "p { x: 1fr; }"] {
            assert_eq!(resolve_length(&declared(css, "x"), &lctx), None, "{css}");
        }
    }

    #[test]
    fn edge_expansion_follows_css_shorthand_shapes() {
        let screen_profile = profile(UnitScale::PX);
        let lctx = lctx(&screen_profile, 16.0);

        for (css, expected) in [
            ("p { x: 4px; }", Edges::uniform(4.0)),
            (
                "p { x: 4px 8px; }",
                Edges {
                    top: 4.0,
                    right: 8.0,
                    bottom: 4.0,
                    left: 8.0,
                },
            ),
            (
                "p { x: 4px 8px 12px; }",
                Edges {
                    top: 4.0,
                    right: 8.0,
                    bottom: 12.0,
                    left: 8.0,
                },
            ),
            (
                "p { x: 1px 2px 3px 4px; }",
                Edges {
                    top: 1.0,
                    right: 2.0,
                    bottom: 3.0,
                    left: 4.0,
                },
            ),
        ] {
            let mut edges = Edges::default();
            expand_edges(&declared(css, "x"), &lctx, &mut edges);
            assert_eq!(edges, expected, "{css}");
        }
    }
}
