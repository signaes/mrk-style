# mrk-style

CSS **selector matching, specificity, and the cascade** for
[`mrk`](https://github.com/signaes/mrk) markup — the shared
style-resolution layer for mrk renderers.

[`mrk-css`](https://github.com/signaes/mrk-css) parses and authors
stylesheets, but deliberately does not match selectors or resolve the
cascade. `mrk-style` takes a `StyleSheet` plus an `Element` tree and
returns the declarations that apply to each element, in cascade order.

It is backend-agnostic: a PDF renderer ([mrk-pdf]), a terminal renderer,
or anything else keeps its own `ComputedStyle` type and unit
conversions, while sharing one implementation of matching and
specificity.

## What it provides

- **Selector matching** — type, class, ID, attribute (all six operators),
  descendant/child/sibling combinators, `:first-child`, `:root`,
  `:nth-child()`, `:nth-of-type()`, and `::before`/`::after` pseudo-elements.
- **Specificity** — the standard `(id, class, type)` triple, including
  pseudo-elements.
- **Cascade** — `@media` gating by viewport width, `@supports`/`@layer`
  descent, `!important`, and source-order tie-breaking.
- **Value helpers** — sRGB `Rgb8` + CSS color conversion, `keyword`,
  `first_family`, and a unit-neutral `Edges`.

## Usage

```rust
use mrk::{attr, el};
use mrk_css::css::parse::parse_stylesheet;
use mrk_style::{ElemCtx, matched_declarations};

let sheet = parse_stylesheet("p { color: red; } p.note { margin: 1em; }");
let body = el("p").push_attr(attr("class").value("note"));
let ctx = ElemCtx::default();

// Sorted lowest→highest cascade weight; fold in order and last write wins.
for decl in matched_declarations(&body, &sheet, &ctx) {
    println!("{}: {}", decl.name, d.value);
}
```

`ElemCtx` carries the ancestor chain and preceding element siblings for
combinator matching, plus the viewport width for `@media`.

## License

MIT © 2026 Thiago Oliveira
