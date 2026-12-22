# mrk-style

[![crates.io](https://img.shields.io/crates/v/mrk-style.svg)](https://crates.io/crates/mrk-style)
[![docs.rs](https://img.shields.io/docsrs/mrk-style.svg)](https://docs.rs/mrk-style)

CSS **selector matching, specificity, the cascade, and the computed
style** for [`mrk`](https://github.com/signaes/mrk) markup — the shared
style-resolution layer for mrk renderers.

[`mrk-css`](https://github.com/signaes/mrk-css) parses and authors
stylesheets, but deliberately does not match selectors or resolve the
cascade. `mrk-style` takes a `StyleSheet` plus an `Element` tree and
produces the `ComputedStyle` that applies to each element.

It is medium-agnostic. The medium enters through a `StyleProfile` — its
unit system (points on a page, CSS pixels on a screen), the initial
values it starts from, and its user-agent defaults. One cascade, one
property set, many outputs: a PDF renderer, a terminal renderer, or
anything else folds the same computed style into its own drawing
primitives.

## Install

Current release: [`0.1.2` on crates.io](https://crates.io/crates/mrk-style/0.1.2)
([docs.rs](https://docs.rs/mrk-style/0.1.2)).

```toml
[dependencies]
mrk-style = "0.1.2"
```

## What it provides

- **Selector matching** — type, class, ID, attribute (all six
  operators), descendant/child/sibling combinators, `:first-child`,
  `:root`, `:nth-child()`, `:nth-of-type()`, the interaction states
  (`:hover`, `:focus`, `:active`), and `::before`/`::after`
  pseudo-elements.
- **Specificity** — the standard `(id, class, type)` triple, including
  pseudo-elements.
- **Cascade** — `@media` gating by viewport width, `@supports`/`@layer`
  descent, `!important`, and source-order tie-breaking.
- **Computed style** — one `ComputedStyle` property bag covering the
  supported CSS subset: layout and display, typography, colours, the
  box model, borders, flexbox, positioning, transforms, shadows, and
  the page-media properties.
- **Unit profiles** — a `StyleProfile` and `UnitScale` that decide what
  `1em`, `10vw`, and `2rem` mean for a given medium, plus the
  value helpers (`Rgb8`, `keyword`, `first_family`, `Edges`).

## Usage

```rust
use mrk::el;
use mrk_css::css::parse::parse_stylesheet;

use mrk_style::{ElemCtx, StyleProfile, UnitScale, compute_style};

/// A screen-like medium: CSS pixels, and block-level `p` and `div`.
const SCREEN: StyleProfile = StyleProfile {
    scale: UnitScale::PX,
    vh_factor: None,
    ex_units: true,
    initial: |style| style.underline = true,
    ua_defaults: |name, style| {
        if matches!(name, "div" | "p") {
            style.display = mrk_style::Display::Block;
        }
    },
};

let sheet = parse_stylesheet("p { font-size: 20px; color: red; }");
let node = el("p");

let style = compute_style(&node, &sheet, None, &ElemCtx::default(), &SCREEN);

assert_eq!(style.font_size, 20.0);
assert_eq!(style.color, Some(mrk_style::Rgb8::new(255, 0, 0)));
assert_eq!(style.display, mrk_style::Display::Block); // a user-agent default
```

`compute_style` applies the medium's initial values, then inheritance
from the parent's style, then the medium's user-agent defaults, then
the matched declarations in cascade order — the last write wins.

`ElemCtx` carries the ancestor chain, the preceding element siblings
(for sibling combinators and `:nth-child`), the viewport width (for
`@media`), and the element's interaction state.

### Matching many elements

Flattening a sheet and computing each selector's specificity depends
only on the sheet and the viewport width, never on the element. Prepare
the rules once, then match them per element:

```rust
use mrk_style::{ElemCtx, Rules};

let rules = Rules::prepare(&sheet, 800.0);

for element in elements {
    let decls = rules.matched(&element, &ElemCtx::default());
    // ...
}
```

`matched_declarations` does the same thing in one call, for a caller
that resolves a single element.

### The medium

`StyleProfile` is the only place a medium's identity lives:

| Field | What it decides |
| --- | --- |
| `scale` | The unit system — `UnitScale::PT` for a page, `UnitScale::PX` for a screen. |
| `vh_factor` | Whether the medium has a height axis, so `vh` and `vmax` resolve. |
| `ex_units` | Whether `ex`, `ch`, and `cap` resolve against the font size. |
| `initial` | The initial values that differ from the shared CSS initial. |
| `ua_defaults` | The user-agent defaults, by element name. |

The same authored stylesheet therefore resolves to the same physical
sizes in different media: `2rem` is 24pt on a page and 32px on a
screen, because the root font size is `12` in points and `16` in CSS
pixels.

## Supported CSS

**Selectors** — type, universal, class, ID, attribute (with `=`, `^=`,
`$=`, `*=`, `~=`, `|=`), descendant, child, adjacent sibling, general
sibling, `:root`, `:first-child`, `:nth-child()`, `:nth-of-type()`,
`:hover`, `:focus`, `:active`, and the `::before`/`::after`
pseudo-elements.

**At-rules** — `@media` (`print`/`screen` and `min-width`/`max-width`),
`@supports`, and `@layer`.

**Properties** — `display`, `position`, `top`/`right`/`bottom`/`left`,
`z-index`, `width`/`height`/`min-width`/`max-width`/`min-height`/
`max-height`, `margin` (including `auto`), `padding`, `border-width`,
`border-color`, `border-style`, `border-radius`, `font-family`,
`font-size`, `font-style`, `font-weight`, `line-height`, `letter-spacing`,
`text-align`, `text-transform`, `text-decoration-line`, `white-space`,
`word-break`, `color`, `background-color`, `opacity`, `visibility`,
`cursor`, `overflow`, `flex-direction`, `flex-wrap`, `justify-content`,
`align-items`, `align-self`, `flex-grow`, `flex-shrink`, `flex-basis`,
`gap`, `transform`, `box-shadow`, `object-fit`, `table-layout`,
`content`, `page`, `break-before`, `break-after`, `page-break-inside`,
`orphans`, and `widows`.

Unknown properties and invalid values are ignored, as CSS requires.

## License

MIT © 2026 Thiago Oliveira
