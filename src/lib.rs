//! # mrk-style
//!
//! CSS for the `mrk` family: selector matching, the cascade, one
//! computed style, and the unit profiles that make it medium-agnostic.
//!
//! [`mrk-css`](mrk_css) parses and authors stylesheets, but deliberately
//! does not match selectors or resolve the cascade. `mrk-style` is the
//! shared layer that does both, and then goes one step further: it owns
//! the [`ComputedStyle`] every renderer folds into pixels, cells, or
//! page operations, and the [`compute_style`] driver that produces it.
//!
//! The medium enters through a [`StyleProfile`] — its unit system
//! (points on a page, CSS pixels on a screen), the initial values it
//! starts from, and its user-agent defaults. One cascade, one property
//! set, many outputs:
//!
//! ```
//! use mrk::el;
//! use mrk_css::css::parse::parse_stylesheet;
//!
//! // A terminal-like profile: CSS pixels, no medium-specific defaults.
//! use mrk_style::{ComputedStyle, ElemCtx, MediaType, StyleProfile, UnitScale, compute_style};
//!
//! const PROFILE: StyleProfile = StyleProfile {
//!     media_type: MediaType::Screen,
//!     scale: UnitScale::PX,
//!     vh_factor: None,
//!     ex_units: true,
//!     initial: |style| {
//!         // A terminal underlines its links from the start.
//!         style.underline = true;
//!     },
//!     ua_defaults: |name, style| {
//!         if matches!(name, "div" | "p") {
//!             style.display = mrk_style::Display::Block;
//!         }
//!     },
//! };
//!
//! let sheet = parse_stylesheet("p { font-size: 20px; color: red; }");
//! let node = el("p");
//! let style = compute_style(&node, &sheet, None, &ElemCtx::default(), &PROFILE);
//! assert_eq!(style.font_size, 20.0);
//! assert_eq!(style.display, mrk_style::Display::Block); // ua default
//! assert_eq!(style.color, Some(mrk_style::Rgb8::new(255, 0, 0)));
//! ```
//!
//! `@media` queries are evaluated against a [`MediaEnv`]: the profile
//! declares the medium ([`MediaType::Screen`] or [`MediaType::Print`]),
//! while the [`ElemCtx`] supplies the viewport width and the viewer's
//! preferences ([`ColorScheme`], [`MotionPreference`]). Renderers that
//! call [`matched_declarations`] directly are treated as `screen`; use
//! [`Rules::prepare`] with an explicit environment to render any other
//! medium.
//!
//! [`matched_declarations`] stays available on its own for the rare
//! caller that wants the ordered declaration list instead — a printer
//! inspecting `@page` rules, or a preprocessor walking the cascade.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
// Tests use unwrap/expect to assert fixture invariants; production code is
// linted without overrides.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod cascade;
mod color;
mod computed;
mod media;
mod profile;
mod properties;
mod selector;
mod values;

pub use cascade::{Rules, matched_declarations, matched_pseudo_declarations};
pub use color::{Rgb8, color_from_value};
pub use computed::{
    BoxShadow, ComputedStyle, ContentPart, Overflow, apply_declaration, compute_from_decls,
    compute_pseudo_style, compute_style, compute_style_from, moves_a_box, parse_content,
};
pub use media::{ColorScheme, MediaEnv, MediaType, MotionPreference};
pub use profile::{LenCtx, StyleProfile, UnitScale, expand_edges, resolve_length};
pub use properties::{
    AlignContent, AlignItems, AlignSelf, BorderStyle, Break, Dimension, Direction, Display,
    ElementState, FlexDirection, FontStyle, GridAutoFlow, GridLine, JustifyContent, ObjectFit,
    Position, TextAlign, TextTransform, TrackSize, Transform, UnicodeBidi, Visibility, WhiteSpace,
};
pub use selector::{
    ElemCtx, Specificity, attr, selector_matches, selector_matches_pseudo, specificity,
};
pub use values::{Edges, Inset, TrackError, first_family, keyword, track_list, track_list_try};
