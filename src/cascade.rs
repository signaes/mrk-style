//! Cascade ordering: which declarations win for an element.
//!
//! Selector matching lives in [`crate::selector`]; this module turns the
//! matched rules into an ordered list of declarations. Backends then fold
//! that list into their own computed style, last write wins.

use mrk::Element;
use mrk_css::css::at_rules::RuleOrAtRule;
use mrk_css::css::selector::Selector;
use mrk_css::css::{Declaration, StyleSheet};

use crate::media::media_applies;
#[cfg(test)]
use crate::properties::ElementState;
use crate::selector::{ElemCtx, Specificity, selector_matches, selector_matches_pseudo, specificity};

/// A flattened style rule: selector, specificity, source order, declarations.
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
fn collect_rules(sheet: &StyleSheet, viewport_px: f32) -> Vec<StyleRule<'_>> {
    let mut rules = Vec::new();
    let mut order = 0;

    for item in sheet.items() {

        match item {
            RuleOrAtRule::Rule(rule) => {

                for sel in &rule.selectors {
                    rules.push(StyleRule {
                        selector: sel,
                        specificity: specificity(sel),
                        order,
                        declarations: &rule.declarations,
                    });
                    order += 1;
                }

            }
            RuleOrAtRule::AtRule(at) => {
                use mrk_css::css::AtRule;

                let nested: &[RuleOrAtRule] = match at {
                    AtRule::Media { query, rules } => {

                        if media_applies(query, viewport_px) { rules } else { &[] }

                    }
                    AtRule::Supports { rules, .. } | AtRule::Layer { rules, .. } => rules,
                    _ => &[],
                };

                for item in nested {

                    if let RuleOrAtRule::Rule(rule) = item {

                        for sel in &rule.selectors {
                            rules.push(StyleRule {
                                selector: sel,
                                specificity: specificity(sel),
                                order,
                                declarations: &rule.declarations,
                            });
                            order += 1;
                        }

                    }

                }

            }
        }

    }

    rules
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

/// Every declaration that matches `el` under `sheet`, sorted lowest→highest
/// cascade weight (normal before `!important`, then specificity, then
/// source order). Folding the list in order gives the winning style, so
/// the last write wins.
///
/// This is the shared core of style resolution: a backend calls it, then
/// converts each declaration into its own typed field.
pub fn matched_declarations<'a>(
    el: &Element,
    sheet: &'a StyleSheet,
    ctx: &ElemCtx<'_>,
) -> Vec<&'a Declaration> {
    let rules: Vec<StyleRule<'a>> = collect_rules(sheet, ctx.viewport_width_px)
        .into_iter()
        .filter(|r| selector_matches(r.selector, el, ctx))
        .collect();
    cascade(&rules)
}

/// Like [`matched_declarations`], but for `el`'s `::before`/`::after`
/// pseudo-element (`which` is `"before"` or `"after"`).
pub fn matched_pseudo_declarations<'a>(
    el: &Element,
    sheet: &'a StyleSheet,
    ctx: &ElemCtx<'_>,
    which: &str,
) -> Vec<&'a Declaration> {
    let rules: Vec<StyleRule<'a>> = collect_rules(sheet, ctx.viewport_width_px)
        .into_iter()
        .filter(|r| selector_matches_pseudo(r.selector, el, ctx, which))
        .collect();
    cascade(&rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk::{attr, el};
    use mrk_css::css::parse::parse_stylesheet;

    use crate::color::color_from_value;
    use crate::color::Rgb8;

    const RED: Rgb8 = Rgb8 { r: 255, g: 0, b: 0 };
    const BLUE: Rgb8 = Rgb8 { r: 0, g: 0, b: 255 };

    fn winner(css: &str, el: &Element, ctx: &ElemCtx) -> Option<Rgb8> {
        let sheet = parse_stylesheet(css);
        matched_declarations(el, &sheet, ctx)
            .iter()
            .rev()
            .find(|d| d.name.as_ref() == "color")
            .and_then(|d| color_from_value(&d.value))
    }

    #[test]
    fn specificity_beats_source_order() {
        let el = el("div").push_attr(attr("class").value("a"));
        assert_eq!(winner("div { color: blue; } .a { color: red; }", &el, &ElemCtx::default()), Some(RED));
    }

    #[test]
    fn source_order_last_write_wins() {
        let el = el("p");
        assert_eq!(winner("p { color: red; } p { color: blue; }", &el, &ElemCtx::default()), Some(BLUE));
    }

    #[test]
    fn important_beats_specificity() {
        let el = el("div").push_attr(attr("class").value("a"));
        assert_eq!(
            winner(".a { color: blue; } div { color: red !important; }", &el, &ElemCtx::default()),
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
        };
        let el = el("p");
        assert_eq!(winner("div p { color: red; }", &el, &ctx), Some(RED));
        assert_eq!(winner("section p { color: red; }", &el, &ctx), None);
    }

    #[test]
    fn media_query_gated_by_viewport() {
        let el = el("p");
        let css = "@media (max-width: 500px) { p { color: red; } }";
        let narrow = ElemCtx { viewport_width_px: 400.0, ..ElemCtx::default() };
        let wide = ElemCtx { viewport_width_px: 800.0, ..ElemCtx::default() };
        assert_eq!(winner(css, &el, &narrow), Some(RED));
        assert_eq!(winner(css, &el, &wide), None);
    }

    #[test]
    fn screen_media_does_not_apply() {
        let el = el("p");
        let css = "@media screen { p { color: red; } }";
        assert_eq!(winner(css, &el, &ElemCtx::default()), None);
    }

    #[test]
    fn pseudo_element_declarations() {
        let sheet = parse_stylesheet("p::before { color: red; }");
        let el = el("p");
        let decls =
            matched_pseudo_declarations(&el, &sheet, &ElemCtx::default(), "before");
        assert_eq!(decls.len(), 1);
        assert_eq!(color_from_value(&decls[0].value), Some(RED));
        assert!(matched_pseudo_declarations(&el, &sheet, &ElemCtx::default(), "after").is_empty());
    }
}
