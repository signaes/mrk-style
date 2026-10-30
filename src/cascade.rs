//! Cascade ordering: which declarations win for an element.
//!
//! Selector matching lives in [`crate::selector`]; this module turns the
//! matched rules into an ordered list of declarations. Backends then fold
//! that list into their own computed style, last write wins.

use mrk::Element;
use mrk_css::css::at_rules::RuleOrAtRule;
use mrk_css::css::selector::Selector;
use mrk_css::css::{Declaration, StyleSheet};

use crate::media::{MediaEnv, media_applies};
#[cfg(test)]
use crate::properties::ElementState;
use crate::selector::{
    ElemCtx, Specificity, selector_matches, selector_matches_pseudo, specificity,
};

/// A flattened style rule: selector, specificity, source order, declarations.
#[derive(Clone, Copy)]
struct StyleRule<'a> {
    selector: &'a Selector,
    specificity: Specificity,
    order: usize,
    declarations: &'a [Declaration],
}

/// A single declaration together with its cascade weight, used to apply
/// `!important` rules correctly (they sort above normal declarations
/// regardless of specificity).
struct WeightedDecl<'a> {
    decl: &'a Declaration,
    important: bool,
    specificity: Specificity,
    order: usize,
}

/// Iterate the stylesheet's rules in source order (top level plus rules
/// nested inside `@media`/`@supports`/`@layer`).
///
/// Nesting is walked recursively, so `@media` inside `@media` — a
/// screen block holding a color-scheme block, say — evaluates both.
fn collect_rules<'a>(sheet: &'a StyleSheet, env: &MediaEnv) -> Vec<StyleRule<'a>> {
    let mut rules = Vec::new();
    let mut order = 0;

    collect_items(sheet.items(), env, &mut rules, &mut order);

    rules
}

fn collect_items<'a>(
    items: &'a [RuleOrAtRule],
    env: &MediaEnv,
    rules: &mut Vec<StyleRule<'a>>,
    order: &mut usize,
) {
    for item in items {
        match item {
            RuleOrAtRule::Rule(rule) => {
                for selector in &rule.selectors {
                    rules.push(StyleRule {
                        selector,
                        specificity: specificity(selector),
                        order: *order,
                        declarations: &rule.declarations,
                    });
                    *order += 1;
                }
            }
            RuleOrAtRule::AtRule(at) => {
                let nested = nested_items(at, env);

                if let Some(nested) = nested {
                    collect_items(nested, env, rules, order);
                }
            }
        }
    }
}

/// The rules a conditional at-rule contributes, or `None` when it
/// contributes nothing.
fn nested_items<'a>(at: &'a mrk_css::css::AtRule, env: &MediaEnv) -> Option<&'a [RuleOrAtRule]> {
    use mrk_css::css::AtRule;

    match at {
        AtRule::Media { query, rules } => media_applies(query, env).then_some(rules.as_slice()),
        AtRule::Supports { rules, .. } | AtRule::Layer { rules, .. } => Some(rules.as_slice()),
        _ => None,
    }
}

/// Sort matched rules' declarations by cascade weight and flatten them.
///
/// Order is lowest→highest priority: normal before `!important`, then by
/// specificity, then by source order — so folding in order means the last
/// write wins.
fn cascade<'a>(rules: &[StyleRule<'a>]) -> Vec<&'a Declaration> {
    let mut decls: Vec<WeightedDecl<'a>> = rules
        .iter()
        .flat_map(|r| {
            r.declarations.iter().map(move |d| WeightedDecl {
                decl: d,
                important: d.important,
                specificity: r.specificity,
                order: r.order,
            })
        })
        .collect();
    decls.sort_by_key(|d| (d.important, d.specificity, d.order));
    decls.into_iter().map(|d| d.decl).collect()
}

/// A stylesheet's rules, prepared for matching.
///
/// Flattening the sheet — walking its `@media`, `@supports` and `@layer`
/// blocks, and computing each selector's specificity — depends only on the
/// sheet and the media environment, and never on the element. A backend
/// that resolves a tree of elements prepares the rules once and matches
/// them per element, rather than rebuilding the rule list for every
/// element.
pub struct Rules<'a> {
    rules: Vec<StyleRule<'a>>,
}

impl<'a> Rules<'a> {
    /// Flatten `sheet`'s rules for the environment `env`.
    pub fn prepare(sheet: &'a StyleSheet, env: &MediaEnv) -> Self {
        Rules {
            rules: collect_rules(sheet, env),
        }
    }

    /// The declarations that match `el`, in cascade order.
    ///
    /// The same list [`matched_declarations`] returns, for a sheet whose
    /// rules are already prepared.
    pub fn matched(&self, el: &Element, ctx: &ElemCtx<'_>) -> Vec<&'a Declaration> {
        let matched: Vec<StyleRule<'a>> = self
            .rules
            .iter()
            .copied()
            .filter(|r| selector_matches(r.selector, el, ctx))
            .collect();

        cascade(&matched)
    }

    /// Like [`matched`](Self::matched), but for `el`'s `::before`/`::after`
    /// pseudo-element (`which` is `"before"` or `"after"`).
    pub fn matched_pseudo(
        &self,
        el: &Element,
        ctx: &ElemCtx<'_>,
        which: &str,
    ) -> Vec<&'a Declaration> {
        let matched: Vec<StyleRule<'a>> = self
            .rules
            .iter()
            .copied()
            .filter(|r| selector_matches_pseudo(r.selector, el, ctx, which))
            .collect();

        cascade(&matched)
    }
}

/// Every declaration that matches `el` under `sheet`, sorted lowest→highest
/// cascade weight (normal before `!important`, then specificity, then
/// source order). Folding the list in order gives the winning style, so
/// the last write wins.
///
/// This is the shared core of style resolution: a backend calls it, then
/// converts each declaration into its own typed field. A backend that
/// resolves many elements should prepare [`Rules`] once instead.
///
/// The medium is assumed to be `screen`; a caller rendering a different
/// medium prepares [`Rules`] with its own [`MediaEnv`].
pub fn matched_declarations<'a>(
    el: &Element,
    sheet: &'a StyleSheet,
    ctx: &ElemCtx<'_>,
) -> Vec<&'a Declaration> {
    Rules::prepare(sheet, &MediaEnv::from(ctx)).matched(el, ctx)
}

/// Like [`matched_declarations`], but for `el`'s `::before`/`::after`
/// pseudo-element (`which` is `"before"` or `"after"`).
pub fn matched_pseudo_declarations<'a>(
    el: &Element,
    sheet: &'a StyleSheet,
    ctx: &ElemCtx<'_>,
    which: &str,
) -> Vec<&'a Declaration> {
    Rules::prepare(sheet, &MediaEnv::from(ctx)).matched_pseudo(el, ctx, which)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk::{attr, el};
    use mrk_css::css::parse::parse_stylesheet;

    use crate::color::Rgb8;
    use crate::color::color_from_value;
    use crate::media::{ColorScheme, MediaType, MotionPreference};

    const RED: Rgb8 = Rgb8 { r: 255, g: 0, b: 0 };
    const BLUE: Rgb8 = Rgb8 { r: 0, g: 0, b: 255 };

    const SCREEN: MediaEnv = MediaEnv::screen(0.0);
    const SCREEN_LIGHT: MediaEnv = MediaEnv::new(
        MediaType::Screen,
        0.0,
        ColorScheme::Light,
        MotionPreference::NoPreference,
    );
    const PRINT: MediaEnv = MediaEnv::new(
        MediaType::Print,
        0.0,
        ColorScheme::Dark,
        MotionPreference::NoPreference,
    );

    fn winner(css: &str, el: &Element, ctx: &ElemCtx) -> Option<Rgb8> {
        let sheet = parse_stylesheet(css);
        matched_declarations(el, &sheet, ctx)
            .iter()
            .rev()
            .find(|d| d.name.as_ref() == "color")
            .and_then(|d| color_from_value(&d.value))
    }

    fn winner_in(css: &str, el: &Element, env: &MediaEnv) -> Option<Rgb8> {
        let sheet = parse_stylesheet(css);
        Rules::prepare(&sheet, env)
            .matched(el, &ElemCtx::default())
            .iter()
            .rev()
            .find(|d| d.name.as_ref() == "color")
            .and_then(|d| color_from_value(&d.value))
    }

    #[test]
    fn specificity_beats_source_order() {
        let el = el("div").push_attr(attr("class").value("a"));
        assert_eq!(
            winner(
                "div { color: blue; } .a { color: red; }",
                &el,
                &ElemCtx::default()
            ),
            Some(RED)
        );
    }

    #[test]
    fn source_order_last_write_wins() {
        let el = el("p");
        assert_eq!(
            winner(
                "p { color: red; } p { color: blue; }",
                &el,
                &ElemCtx::default()
            ),
            Some(BLUE)
        );
    }

    #[test]
    fn important_beats_specificity() {
        let el = el("div").push_attr(attr("class").value("a"));
        assert_eq!(
            winner(
                ".a { color: blue; } div { color: red !important; }",
                &el,
                &ElemCtx::default()
            ),
            Some(RED)
        );
    }

    #[test]
    fn descendant_rule_needs_ancestor() {
        let outer = el("div");
        let ancestors = [&outer];
        let ctx = ElemCtx {
            ancestors: &ancestors,
            prev_elements: &[],
            viewport_width_px: 0.0,
            state: ElementState::NONE,
            ..ElemCtx::default()
        };
        let el = el("p");
        assert_eq!(winner("div p { color: red; }", &el, &ctx), Some(RED));
        assert_eq!(winner("section p { color: red; }", &el, &ctx), None);
    }

    #[test]
    fn media_query_gated_by_viewport() {
        let el = el("p");
        let css = "@media (max-width: 500px) { p { color: red; } }";
        let narrow = ElemCtx {
            viewport_width_px: 400.0,
            ..ElemCtx::default()
        };
        let wide = ElemCtx {
            viewport_width_px: 800.0,
            ..ElemCtx::default()
        };
        assert_eq!(winner(css, &el, &narrow), Some(RED));
        assert_eq!(winner(css, &el, &wide), None);
    }

    #[test]
    fn screen_media_applies_on_screen() {
        let el = el("p");
        let css = "@media screen { p { color: red; } }";
        assert_eq!(winner(css, &el, &ElemCtx::default()), Some(RED));
    }

    /// One row of the cascade-level acceptance table: a stylesheet, the
    /// media environment, and the color that must win.
    struct CascadeCase {
        /// The behavior this row pins, shown on failure.
        why: &'static str,
        /// The stylesheet under test.
        css: &'static str,
        /// The environment it is evaluated in.
        env: MediaEnv,
        /// The winning color, or `None` when no rule applies.
        color: Option<Rgb8>,
    }

    fn check_cascade(cases: &[CascadeCase]) {
        let element = el("p");

        for case in cases {
            assert_eq!(
                winner_in(case.css, &element, &case.env),
                case.color,
                "{}: {:?}",
                case.why,
                case.css
            );
        }
    }

    #[test]
    fn media_queries_are_gated_at_the_cascade_level() {
        const SCREEN_RED: &str = "@media screen { p { color: red; } }";
        const PRINT_RED: &str = "@media print { p { color: red; } }";
        const LIGHT_RED: &str = "@media (prefers-color-scheme: light) { p { color: red; } }";
        const THEMED: &str =
            "p { color: black; } @media (prefers-color-scheme: light) { p { color: red; } }";
        const NESTED: &str = "@media screen { @media (prefers-color-scheme: light) \
                              { p { color: red; } } }";

        check_cascade(&[
            CascadeCase {
                why: "screen rule applies on screen",
                css: SCREEN_RED,
                env: SCREEN,
                color: Some(RED),
            },
            CascadeCase {
                why: "screen rule excluded on print",
                css: SCREEN_RED,
                env: PRINT,
                color: None,
            },
            CascadeCase {
                why: "print rule applies on print",
                css: PRINT_RED,
                env: PRINT,
                color: Some(RED),
            },
            CascadeCase {
                why: "print rule excluded on screen",
                css: PRINT_RED,
                env: SCREEN,
                color: None,
            },
            CascadeCase {
                why: "light rule applies on light",
                css: LIGHT_RED,
                env: SCREEN_LIGHT,
                color: Some(RED),
            },
            CascadeCase {
                why: "light rule excluded on dark",
                css: LIGHT_RED,
                env: SCREEN,
                color: None,
            },
            CascadeCase {
                why: "scheme override wins on light",
                css: THEMED,
                env: SCREEN_LIGHT,
                color: Some(RED),
            },
            CascadeCase {
                why: "base rule survives on dark",
                css: THEMED,
                env: SCREEN,
                color: Some(Rgb8::BLACK),
            },
            CascadeCase {
                why: "nested media applies when both hold",
                css: NESTED,
                env: SCREEN_LIGHT,
                color: Some(RED),
            },
            CascadeCase {
                why: "nested media needs the inner condition",
                css: NESTED,
                env: SCREEN,
                color: None,
            },
            CascadeCase {
                why: "nested media needs the outer type",
                css: NESTED,
                env: MediaEnv::new(
                    MediaType::Print,
                    0.0,
                    ColorScheme::Light,
                    MotionPreference::NoPreference,
                ),
                color: None,
            },
        ]);
    }

    #[test]
    fn the_prepared_rules_match_exactly_as_the_one_shot_does() {
        let sheet =
            parse_stylesheet("div { color: blue; } .a { color: red; } p { font-size: 12px; }");
        let rules = Rules::prepare(&sheet, &SCREEN);

        let names =
            |decls: &[&Declaration]| decls.iter().map(|d| d.name.to_string()).collect::<Vec<_>>();

        for el in [
            el("div"),
            el("div").push_attr(attr("class").value("a")),
            el("p"),
        ] {
            let ctx = ElemCtx::default();
            let prepared = rules.matched(&el, &ctx);
            let one_shot = matched_declarations(&el, &sheet, &ctx);

            assert_eq!(
                names(&prepared),
                names(&one_shot),
                "the same declarations, in the same order"
            );
        }
    }

    #[test]
    fn the_prepared_rules_serve_element_after_element() {
        let sheet = parse_stylesheet("div { color: red; }");
        let rules = Rules::prepare(&sheet, &SCREEN);

        let first = rules.matched(&el("div"), &ElemCtx::default());
        let second = rules.matched(&el("div"), &ElemCtx::default());

        assert_eq!(first.len(), 1);
        assert_eq!(first.len(), second.len());
    }

    #[test]
    fn a_media_query_gates_the_prepared_rules_by_the_viewport() {
        let sheet = parse_stylesheet("@media (min-width: 600px) { div { color: red; } }");

        let narrow = Rules::prepare(&sheet, &MediaEnv::screen(400.0));
        let wide = Rules::prepare(&sheet, &MediaEnv::screen(800.0));

        assert!(narrow.matched(&el("div"), &ElemCtx::default()).is_empty());
        assert_eq!(wide.matched(&el("div"), &ElemCtx::default()).len(), 1);
    }

    #[test]
    fn pseudo_element_declarations() {
        let sheet = parse_stylesheet("p::before { color: red; }");
        let el = el("p");
        let decls = matched_pseudo_declarations(&el, &sheet, &ElemCtx::default(), "before");
        assert_eq!(decls.len(), 1);
        assert_eq!(color_from_value(&decls[0].value), Some(RED));
        assert!(matched_pseudo_declarations(&el, &sheet, &ElemCtx::default(), "after").is_empty());
    }
}
