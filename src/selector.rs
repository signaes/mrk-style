//! Selector matching and specificity against a [`mrk`] element tree.

use mrk::{AttributeType, Element};
use mrk_css::css::selector::{PseudoSelector, Selector};

use crate::media::{ColorScheme, MotionPreference};
use crate::properties::ElementState;

/// Selector specificity `(id, class+attribute+pseudo-class, type)`.
pub type Specificity = (u32, u32, u32);

/// Compute a selector's specificity `(a, b, c)`: `a` counts IDs,
/// `b` counts classes, attributes, and pseudo-classes, and `c` counts
/// type selectors and pseudo-elements.
pub fn specificity(sel: &Selector) -> Specificity {
    match sel {
        Selector::Universal => (0, 0, 0),
        Selector::Type(_) => (0, 0, 1),
        Selector::Class(_) | Selector::AttributeBare(_) | Selector::Attribute { .. } => (0, 1, 0),
        Selector::Id(_) => (1, 0, 0),
        Selector::Pseudo(p) => match p {
            // Pseudo-elements count as type selectors; classes as classes.
            PseudoSelector::Element(_) => (0, 0, 1),
            _ => (0, 1, 0),
        },
        Selector::Compound(parts) => parts
            .iter()
            .map(specificity)
            .fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2)),
        Selector::Descendant(a, b)
        | Selector::Child(a, b)
        | Selector::Sibling(a, b)
        | Selector::GeneralSibling(a, b) => {
            let sa = specificity(a);
            let sb = specificity(b);
            (sa.0 + sb.0, sa.1 + sb.1, sa.2 + sb.2)
        }
        Selector::NestingRef | Selector::Raw(_) => (0, 0, 0),
    }
}

/// Return the value of element attribute `key` (case-insensitively), or
/// `None` for a missing attribute or one that is boolean-only.
pub fn attr<'a>(el: &'a Element, key: &str) -> Option<&'a str> {
    el.attributes
        .iter()
        .find(|a| a.key.as_str().eq_ignore_ascii_case(key))
        .and_then(|a| match &a.attr {
            AttributeType::KeyValue(v) => Some(v.as_ref()),
            AttributeType::Bool => None,
        })
}

fn has_class(el: &Element, class: &str) -> bool {
    attr(el, "class")
        .map(|v| v.split_whitespace().any(|c| c == class))
        .unwrap_or(false)
}

/// Matching context for an element: its ancestor chain (`ancestors[0]`
/// is the root, last is the parent) and its preceding element siblings
/// (needed for sibling combinators and `:nth-child`; CSS counts only
/// element siblings, so text nodes are excluded).
#[derive(Debug, Clone, Copy, Default)]
pub struct ElemCtx<'a> {
    /// Ancestors from the root down to (but not including) the element.
    pub ancestors: &'a [&'a Element],
    /// Preceding element siblings, in document order.
    pub prev_elements: &'a [&'a Element],
    /// Viewport width in CSS px (for `@media` evaluation); 0 when unknown.
    /// A PDF renderer passes the page width; a terminal passes its column
    /// count converted to px.
    pub viewport_width_px: f32,
    /// The element's interaction state, for `:hover`, `:focus` and
    /// `:active`.
    ///
    /// A medium that has no interaction — a page, a terminal — leaves it
    /// as [`ElementState::NONE`], and the state rules simply never match.
    pub state: ElementState,
    /// The viewer's preferred color scheme, for
    /// `@media (prefers-color-scheme: …)`.
    pub color_scheme: ColorScheme,
    /// The viewer's motion preference, for
    /// `@media (prefers-reduced-motion: …)`.
    pub motion: MotionPreference,
}

impl ElemCtx<'_> {
    /// 1-based position among element siblings (for `:nth-child`).
    fn nth_index(&self) -> u32 {
        self.prev_elements.len() as u32 + 1
    }
}

/// Evaluate an `An+B` micro-expression (`:nth-child` argument) against
/// a 1-based index. Supports `odd`, `even`, plain integers, and the
/// general `An+B` form (including negative `A`, e.g. `-n+3`).
fn nth_matches(expr: &str, n: u32) -> bool {
    let e = expr.trim().to_lowercase().replace(' ', "");

    if e == "odd" {
        return n % 2 == 1;
    }

    if e == "even" {
        return n.is_multiple_of(2);
    }

    if let Ok(k) = e.parse::<i64>() {
        return n as i64 == k;
    }

    if let Some(pos) = e.find('n') {
        let a: i64 = match &e[..pos] {
            "" | "+" => 1,
            "-" => -1,
            s => s.parse().unwrap_or(0),
        };

        let b: i64 = e[pos + 1..].parse().unwrap_or(0);

        if a == 0 {
            return n as i64 == b;
        }

        let diff = n as i64 - b;
        return diff % a == 0 && diff / a >= 0;
    }

    false
}

/// Does `sel` match `el` in context `ctx`?
pub fn selector_matches(sel: &Selector, el: &Element, ctx: &ElemCtx) -> bool {
    let ancestors = ctx.ancestors;

    match sel {
        Selector::Universal => true,
        Selector::Type(name) => el.name.as_str().eq_ignore_ascii_case(name),
        Selector::Class(c) => has_class(el, c),
        Selector::Id(id) => attr(el, "id") == Some(id.as_ref()),
        Selector::AttributeBare(name) => {
            attr(el, name).is_some()
                || el
                    .attributes
                    .iter()
                    .any(|a| a.key.as_str().eq_ignore_ascii_case(name))
        }
        Selector::Attribute {
            name, op, value, ..
        } => {
            let Some(actual) = attr(el, name) else {
                return false;
            };
            use mrk_css::css::selector::AttrOp::*;

            match op {
                Equals => actual == value.as_ref(),
                StartsWith => actual.starts_with(value.as_ref()),
                EndsWith => actual.ends_with(value.as_ref()),
                Contains => actual.contains(value.as_ref()),
                Includes => actual.split_whitespace().any(|w| w == value.as_ref()),
                DashMatch => {
                    actual == value.as_ref() || actual.starts_with(&format!("{}-", value.as_ref()))
                }
            }
        }
        Selector::Pseudo(p) => match p {
            PseudoSelector::Class(name) => match name.as_ref() {
                "root" => ancestors.is_empty(),
                "first-child" => ctx.prev_elements.is_empty(),
                "last-child" => false, // needs following siblings; rarely used
                // The interaction states. An element matches `:hover` when
                // the pointer is on it, `:focus` when it holds keyboard
                // focus, and `:active` while a press is on it.
                "hover" => ctx.state.hovered,
                "focus" => ctx.state.focused,
                "active" => ctx.state.active,
                // Page pseudo-classes (:first, :left, :right) are @page
                // context, never element selectors.
                _ => false,
            },
            PseudoSelector::Function { name, args } => match (name.as_ref(), args.first()) {
                ("nth-child", Some(mrk_css::css::selector::SelectorArg::AnPlusB(expr))) => {
                    nth_matches(expr, ctx.nth_index())
                }
                ("nth-of-type", Some(mrk_css::css::selector::SelectorArg::AnPlusB(expr))) => {
                    let same_name = ctx
                        .prev_elements
                        .iter()
                        .filter(|s| s.name == el.name)
                        .count();
                    nth_matches(expr, same_name as u32 + 1)
                }
                _ => false,
            },
            // :not() / pseudo-elements: unsupported in v1.
            _ => false,
        },
        Selector::Compound(parts) => parts.iter().all(|p| selector_matches(p, el, ctx)),
        Selector::Descendant(ancestor, target) => {
            if !selector_matches(target, el, ctx) {
                return false;
            }

            (0..ancestors.len()).any(|i| {
                selector_matches(
                    ancestor,
                    ancestors[i],
                    &ElemCtx {
                        ancestors: &ancestors[..i],
                        prev_elements: &[],
                        state: ElementState::NONE,
                        ..*ctx
                    },
                )
            })
        }
        Selector::Child(parent, target) => {
            selector_matches(target, el, ctx)
                && match ancestors.last() {
                    Some(p) => selector_matches(
                        parent,
                        p,
                        &ElemCtx {
                            ancestors: &ancestors[..ancestors.len() - 1],
                            prev_elements: &[],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    ),
                    None => false,
                }
        }
        Selector::Sibling(sibling, target) => {
            selector_matches(target, el, ctx)
                && match ctx.prev_elements.last() {
                    Some(prev) => selector_matches(
                        sibling,
                        prev,
                        &ElemCtx {
                            ancestors,
                            prev_elements: &ctx.prev_elements[..ctx.prev_elements.len() - 1],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    ),
                    None => false,
                }
        }
        Selector::GeneralSibling(sibling, target) => {
            selector_matches(target, el, ctx)
                && ctx.prev_elements.iter().enumerate().any(|(i, prev)| {
                    selector_matches(
                        sibling,
                        prev,
                        &ElemCtx {
                            ancestors,
                            prev_elements: &ctx.prev_elements[..i],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    )
                })
        }
        Selector::NestingRef | Selector::Raw(_) => false,
    }
}

/// Does `sel` match `el`'s `::which` pseudo-element (`before`/`after`)?
///
/// Mirrors [`selector_matches`], but the rightmost compound must carry
/// `PseudoSelector::Element(which)`; that component is consumed instead
/// of matched (pseudo-elements have no DOM node). Ancestor/sibling
/// subselectors are matched with the regular [`selector_matches`].
pub fn selector_matches_pseudo(sel: &Selector, el: &Element, ctx: &ElemCtx, which: &str) -> bool {
    let ancestors = ctx.ancestors;

    match sel {
        Selector::Compound(parts) => {
            let mut pseudo_seen = false;

            for part in parts {
                match part {
                    Selector::Pseudo(PseudoSelector::Element(name)) => {
                        if name.as_ref() == which {
                            pseudo_seen = true;
                        } else {
                            return false; // a different pseudo-element
                        }
                    }
                    _ if selector_matches(part, el, ctx) => {}
                    _ => return false,
                }
            }

            pseudo_seen
        }
        Selector::Descendant(ancestor, target) => {
            if !selector_matches_pseudo(target, el, ctx, which) {
                return false;
            }

            (0..ancestors.len()).any(|i| {
                selector_matches(
                    ancestor,
                    ancestors[i],
                    &ElemCtx {
                        ancestors: &ancestors[..i],
                        prev_elements: &[],
                        state: ElementState::NONE,
                        ..*ctx
                    },
                )
            })
        }
        Selector::Child(parent, target) => {
            selector_matches_pseudo(target, el, ctx, which)
                && match ancestors.last() {
                    Some(p) => selector_matches(
                        parent,
                        p,
                        &ElemCtx {
                            ancestors: &ancestors[..ancestors.len() - 1],
                            prev_elements: &[],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    ),
                    None => false,
                }
        }
        Selector::Sibling(sibling, target) => {
            selector_matches_pseudo(target, el, ctx, which)
                && match ctx.prev_elements.last() {
                    Some(prev) => selector_matches(
                        sibling,
                        prev,
                        &ElemCtx {
                            ancestors,
                            prev_elements: &ctx.prev_elements[..ctx.prev_elements.len() - 1],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    ),
                    None => false,
                }
        }
        Selector::GeneralSibling(sibling, target) => {
            selector_matches_pseudo(target, el, ctx, which)
                && ctx.prev_elements.iter().enumerate().any(|(i, prev)| {
                    selector_matches(
                        sibling,
                        prev,
                        &ElemCtx {
                            ancestors,
                            prev_elements: &ctx.prev_elements[..i],
                            state: ElementState::NONE,
                            ..*ctx
                        },
                    )
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrk::{attr, el};
    use mrk_css::css::at_rules::RuleOrAtRule;
    use mrk_css::css::parse::parse_stylesheet;

    fn first_selector(css: &str) -> Selector {
        let sheet = parse_stylesheet(css);

        for item in sheet.items() {
            if let RuleOrAtRule::Rule(rule) = item {
                return rule.selectors[0].clone();
            }
        }

        panic!("no selector in {css}");
    }

    #[test]
    fn specificity_counts_ids_classes_types() {
        assert_eq!(specificity(&first_selector("div { }")), (0, 0, 1));
        assert_eq!(specificity(&first_selector(".c { }")), (0, 1, 0));
        assert_eq!(specificity(&first_selector("#id { }")), (1, 0, 0));
        assert_eq!(specificity(&first_selector("div p { }")), (0, 0, 2));
        assert_eq!(specificity(&first_selector("#id .c { }")), (1, 1, 0));
    }

    #[test]
    fn type_class_id_match() {
        let ctx = ElemCtx::default();
        let div = el("div");
        assert!(selector_matches(&first_selector("div { }"), &div, &ctx));
        assert!(!selector_matches(&first_selector("span { }"), &div, &ctx));

        let noted = el("p").push_attr(attr("class").value("note big"));
        assert!(selector_matches(&first_selector(".note { }"), &noted, &ctx));
        assert!(!selector_matches(
            &first_selector(".small { }"),
            &noted,
            &ctx
        ));

        let hero = el("p").push_attr(attr("id").value("hero"));
        assert!(selector_matches(&first_selector("#hero { }"), &hero, &ctx));
        assert!(!selector_matches(
            &first_selector("#other { }"),
            &hero,
            &ctx
        ));
    }

    #[test]
    fn attribute_selectors() {
        let ctx = ElemCtx::default();
        let a = el("a").push_attr(attr("href").value("https://example.com"));
        assert!(selector_matches(&first_selector("[href] { }"), &a, &ctx));
        assert!(selector_matches(
            &first_selector("[href^=\"https\"] { }"),
            &a,
            &ctx
        ));
        assert!(selector_matches(
            &first_selector("[href$=\"com\"] { }"),
            &a,
            &ctx
        ));
        assert!(!selector_matches(
            &first_selector("[href=\"nope\"] { }"),
            &a,
            &ctx
        ));
    }

    #[test]
    fn descendant_and_child_combinators() {
        let outer = el("div");
        let inner = el("section");
        let ancestors = [&outer, &inner];
        let ctx = ElemCtx {
            ancestors: &ancestors,
            prev_elements: &[],
            viewport_width_px: 0.0,
            state: ElementState::NONE,
            ..ElemCtx::default()
        };
        let target = el("b");
        assert!(selector_matches(
            &first_selector("div b { }"),
            &target,
            &ctx
        ));
        assert!(selector_matches(
            &first_selector("section > b { }"),
            &target,
            &ctx
        ));
        assert!(!selector_matches(
            &first_selector("div > b { }"),
            &target,
            &ctx
        ));
    }

    #[test]
    fn nth_matches_an_plus_b() {
        assert!(nth_matches("2n+1", 1));
        assert!(!nth_matches("2n+1", 2));
        assert!(nth_matches("3", 3));
        assert!(!nth_matches("3", 2));
        assert!(nth_matches("-n+2", 1));
        assert!(nth_matches("-n+2", 2));
        assert!(!nth_matches("-n+2", 3));
        assert!(nth_matches("odd", 3));
        assert!(nth_matches("even", 4));
    }

    #[test]
    fn nth_child_counts_element_siblings() {
        let c1 = el("li");
        let c2 = el("li");
        let third = el("li");
        let prev = [&c1, &c2];
        let ctx = ElemCtx {
            ancestors: &[],
            prev_elements: &prev,
            viewport_width_px: 0.0,
            state: ElementState::NONE,
            ..ElemCtx::default()
        };
        assert!(selector_matches(
            &first_selector("li:nth-child(3) { }"),
            &third,
            &ctx
        ));
        assert!(!selector_matches(
            &first_selector("li:nth-child(2) { }"),
            &third,
            &ctx
        ));
        assert!(selector_matches(
            &first_selector("li:first-child { }"),
            &c1,
            &ElemCtx::default()
        ));
    }

    #[test]
    fn sibling_combinators() {
        let heading = el("h1");
        let prev = [&heading];
        let ctx = ElemCtx {
            ancestors: &[],
            prev_elements: &prev,
            viewport_width_px: 0.0,
            state: ElementState::NONE,
            ..ElemCtx::default()
        };
        let p = el("p");
        assert!(selector_matches(&first_selector("h1 + p { }"), &p, &ctx));
        assert!(selector_matches(&first_selector("h1 ~ p { }"), &p, &ctx));
        assert!(!selector_matches(&first_selector("h2 + p { }"), &p, &ctx));
    }

    #[test]
    fn the_state_pseudo_classes_follow_the_elements_state() {
        let button = el("button");
        let hovered = ElemCtx {
            state: ElementState {
                hovered: true,
                ..ElementState::NONE
            },
            ..ElemCtx::default()
        };
        let idle = ElemCtx::default();

        assert!(
            selector_matches(&first_selector("button:hover { }"), &button, &hovered),
            ":hover matches a hovered element"
        );
        assert!(
            !selector_matches(&first_selector("button:hover { }"), &button, &idle),
            ":hover does not match an idle one"
        );
        assert!(
            selector_matches(
                &first_selector("button:focus { }"),
                &button,
                &ElemCtx {
                    state: ElementState {
                        focused: true,
                        ..ElementState::NONE
                    },
                    ..ElemCtx::default()
                }
            ),
            ":focus matches a focused element"
        );
        assert!(
            selector_matches(
                &first_selector("button:active { }"),
                &button,
                &ElemCtx {
                    state: ElementState {
                        active: true,
                        ..ElementState::NONE
                    },
                    ..ElemCtx::default()
                }
            ),
            ":active matches a pressed element"
        );
    }

    #[test]
    fn pseudo_element_matching() {
        let ctx = ElemCtx::default();
        let target = el("p").push_attr(attr("class").value("bullet"));
        assert!(selector_matches_pseudo(
            &first_selector("p.bullet::before { }"),
            &target,
            &ctx,
            "before"
        ));
        assert!(!selector_matches_pseudo(
            &first_selector("p.bullet::before { }"),
            &target,
            &ctx,
            "after"
        ));
    }
}
