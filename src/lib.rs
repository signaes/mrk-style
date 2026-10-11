//! # mrk-style
//!
//! CSS selector matching, specificity, and the cascade for [`mrk`] markup.
//!
//! [`mrk-css`](mrk_css) parses and authors stylesheets, but deliberately
//! does not match selectors or resolve the cascade. `mrk-style` is the
//! shared layer that turns a [`StyleSheet`](mrk_css::css::StyleSheet)
//! plus an [`Element`](mrk::Element) tree into an ordered list of
//! [`Declaration`](mrk_css::css::Declaration)s, ready to be folded into a
//! renderer's own computed style.
//!
//! It is backend-agnostic. A PDF renderer ([mrk-pdf]), a terminal
//! renderer, or anything else keeps its own `ComputedStyle` type and its
//! own unit conversions, while sharing one implementation of matching,
//! specificity, and cascade ordering:
//!
//! ```
//! use mrk::{attr, el};
//! use mrk_css::css::parse::parse_stylesheet;
//! use mrk_style::{ElemCtx, matched_declarations};
//!
//! let sheet = parse_stylesheet("p { color: red; } p.note { margin: 1em; }");
//! let body = el("p").push_attr(attr("class").value("note"));
//! let decls = matched_declarations(&body, &sheet, &ElemCtx::default());
//! // Sorted lowest→highest cascade weight; the last write wins.
//! assert_eq!(decls.len(), 2);
//! ```

#![deny(missing_docs)]

mod cascade;
mod color;
mod media;
mod selector;
mod values;

pub use cascade::{matched_declarations, matched_pseudo_declarations};
pub use color::{Rgb8, color_from_value};
pub use selector::{
    ElemCtx, Specificity, attr, selector_matches, selector_matches_pseudo, specificity,
};
pub use values::{Edges, first_family, keyword};
