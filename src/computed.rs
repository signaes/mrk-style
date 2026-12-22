//! The shared computed style: one property set, one cascade driver.
//!
//! [`ComputedStyle`] holds every property the supported CSS subset can
//! set, in the units of the [`StyleProfile`] it was computed with. The
//! medium decides what a property *means* when it draws — a terminal
//! collapses every border style to a box, a page honours only `solid` —
//! but both read `display: flex` from the same declaration, resolve
//! `1em` the same way, and apply the cascade in the same order.

use mrk::Element;
use mrk_css::css::{Declaration, StyleSheet, Value};

use crate::color::{Rgb8, color_from_value};
use crate::profile::{LenCtx, StyleProfile, expand_edges, resolve_length};
use crate::properties::{
    AlignContent, AlignItems, AlignSelf, BorderStyle, Break, Dimension, Direction, Display,
    FlexDirection, FontStyle, GridAutoFlow, GridLine, JustifyContent, ObjectFit, Position,
    TextAlign, TextTransform, TrackSize, Transform, UnicodeBidi, Visibility, WhiteSpace,
};
use crate::selector::ElemCtx;
use crate::values::{
    Edges, Inset, grid_line, grid_placement, keyword, keywords, track_list_try, track_size,
};

/// How a box handles the content that does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overflow {
    /// The content spills out of the box, visibly.
    #[default]
    Visible,
    /// The content is clipped to the box, and cannot be scrolled to.
    Hidden,
    /// The content is clipped to the box, and can be scrolled.
    Scroll,
    /// The content is clipped to the box, and can be scrolled.
    Auto,
}

impl Overflow {
    /// True when the content is clipped to the box.
    pub fn clips(self) -> bool {
        !matches!(self, Overflow::Visible)
    }

    /// True when the content can be scrolled to.
    pub fn scrolls(self) -> bool {
        matches!(self, Overflow::Scroll | Overflow::Auto)
    }
}

/// A drop shadow under a box.
///
/// The shape of a CSS `box-shadow`: an offset, a blur, a spread, and a
/// colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxShadow {
    /// How far the shadow is offset, horizontally and vertically.
    pub offset: (f32, f32),
    /// The blur radius: the larger, the softer the shadow's edge.
    pub blur: f32,
    /// How far the shadow grows past the box's edges.
    pub spread: f32,
    /// The shadow's colour, or `None` for the medium's default.
    pub color: Option<Rgb8>,
    /// The shadow's opacity, `0.0` to `1.0`.
    ///
    /// The style's colours are opaque, so the alpha travels beside the
    /// colour rather than inside it.
    pub alpha: f32,
    /// Whether the shadow is drawn *inside* the box.
    pub inset: bool,
}

/// The resolved style of one element.
///
/// Every length is in the [`StyleProfile`]'s units — points on a page,
/// CSS pixels on a screen. Every property the supported subset can set
/// appears here whether or not the medium reads it: a terminal ignores
/// `widows`, a page ignores `white_space`, and the property bag is one
/// so that the cascade is one.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    /// Layout role.
    pub display: Display,
    /// First chosen family from a `font-family` list.
    pub font_family: String,
    /// The full `font-family` list, used for per-character fallback.
    pub font_family_list: Vec<String>,
    /// Font size; the base for `em` and percentage `font-size`.
    pub font_size: f32,
    /// Weight and slant of the font face.
    pub font_style: FontStyle,
    /// Numeric font weight, `100` to `900`, `400` being normal.
    ///
    /// CSS keeps the number, so `500` stays Medium — a face between
    /// normal and bold that [`FontStyle`] alone cannot name. The two
    /// travel together: a medium that can only pick a variant reads
    /// `font_style`, a medium that has the axis reads this.
    pub font_weight: u16,
    /// Horizontal text alignment.
    pub text_align: TextAlign,
    /// Extra space added after each character (0 = normal).
    pub letter_spacing: f32,
    /// Case transformation of the element's text.
    pub text_transform: TextTransform,
    /// `word-break: break-all` — allow breaks inside words. Inherited.
    pub word_break_all: bool,
    /// `table-layout: fixed` — the columns are sized by the table, not
    /// by their contents. Not inherited: it is the table's own way of
    /// laying out, not a thing a cell passes on.
    pub table_layout_fixed: bool,
    /// Foreground colour, or `None` for the medium's own default.
    pub color: Option<Rgb8>,
    /// Background colour, or `None` for transparent.
    pub background: Option<Rgb8>,
    /// Whether underlines are drawn.
    pub underline: bool,
    /// Whether text is drawn faint.
    pub dim: bool,
    /// Whether the element is painted.
    ///
    /// Inherited, as CSS says: a hidden element's children are hidden
    /// too, unless a child says otherwise.
    pub visibility: Visibility,
    /// The cursor over the element, or `None` for the default one.
    ///
    /// Inherited, as CSS says: the cursor belongs to whatever is under
    /// the pointer, and a child inherits its parent's.
    pub cursor: Option<String>,
    /// How the box handles the content that does not fit.
    pub overflow: Overflow,
    /// How the element is placed.
    pub position: Position,
    /// The element's insets: how far it is offset from its containing
    /// block's edges. `None` on a side is `auto`.
    pub inset: Inset,
    /// The element's place in the stacking order, or `None` for `auto`.
    ///
    /// Only a positioned element takes part in the stacking order, so
    /// this only matters together with [`Position`].
    pub z_index: Option<i32>,
    /// The element's transform: the functions of a `transform`, in order.
    ///
    /// Empty when the element is not transformed. The lengths are in the
    /// profile's units, like every other length here.
    pub transform: Vec<Transform>,
    /// The drop shadows under the box, in the order they are painted.
    pub box_shadow: Vec<BoxShadow>,
    /// The group's opacity, `0.0` to `1.0`.
    ///
    /// Not inherited: it applies to the element's own group, and the
    /// children are composited into it as one.
    pub opacity: f32,
    /// White-space handling.
    pub white_space: WhiteSpace,
    /// Outer margin.
    pub margin: Edges,
    /// Which margins are `auto` (only left/right have layout effect).
    pub margin_auto: (bool, bool),
    /// Inner padding.
    pub padding: Edges,
    /// Border widths.
    pub border_width: Edges,
    /// Border colour, or `None` for the medium's default.
    pub border_color: Option<Rgb8>,
    /// Border line style.
    pub border_style: BorderStyle,
    /// Corner radius of the border box.
    pub border_radius: Dimension,
    /// Preferred width.
    pub width: Dimension,
    /// Preferred height.
    pub height: Dimension,
    /// Minimum width.
    pub min_width: Dimension,
    /// Maximum width.
    pub max_width: Dimension,
    /// Minimum height.
    pub min_height: Dimension,
    /// Maximum height.
    pub max_height: Dimension,
    /// Flex main-axis direction.
    pub flex_direction: FlexDirection,
    /// Whether flex items wrap onto multiple lines.
    pub flex_wrap: bool,
    /// Flex main-axis distribution.
    pub justify_content: JustifyContent,
    /// Flex cross-axis alignment.
    pub align_items: AlignItems,
    /// Flex grow factor.
    pub flex_grow: f32,
    /// Flex shrink factor: how much of the overflow this item gives up.
    pub flex_shrink: f32,
    /// The item's main size before it grows or shrinks.
    pub flex_basis: Dimension,
    /// How the item aligns itself on the container's cross axis.
    pub align_self: AlignSelf,
    /// Gap between rows of flex or grid items.
    ///
    /// Two fields, not one: `gap` is a shorthand that sets both, and `row-gap: 20px; column-gap: 8px` used to
    /// leave the last one written, which silently made every grid a single number.
    pub row_gap: f32,
    /// Gap between columns of flex or grid items.
    pub column_gap: f32,
    /// `aspect-ratio` as width / height, when the design states one.
    ///
    /// Kept as a ratio rather than resolved to a size: which of the two sides is fixed depends on the box the
    /// element lands in, and that is the layout's question, not the cascade's.
    pub aspect_ratio: Option<f64>,
    /// `order`: where this item sits in its container's sequence, before source order breaks the tie.
    pub order: i32,
    /// Inline direction of the element.
    pub direction: Direction,
    /// Bidirectional override level.
    pub unicode_bidi: UnicodeBidi,
    /// Explicit grid column tracks.
    pub grid_template_columns: Vec<TrackSize>,
    /// Explicit grid row tracks.
    pub grid_template_rows: Vec<TrackSize>,
    /// Why a track list could not be resolved, when it could not: `repeat(auto-fill, …)` needs the
    /// container's inline size, and an empty track list would say "no grid" instead of "not yet known".
    pub grid_unresolved: Option<String>,
    /// Implicit column track size.
    pub grid_auto_columns: TrackSize,
    /// Implicit row track size.
    pub grid_auto_rows: TrackSize,
    /// Automatic placement direction.
    pub grid_auto_flow: GridAutoFlow,
    /// Start grid column line.
    pub grid_column_start: GridLine,
    /// End grid column line.
    pub grid_column_end: GridLine,
    /// Start grid row line.
    pub grid_row_start: GridLine,
    /// End grid row line.
    pub grid_row_end: GridLine,
    /// Default alignment of grid items inside their cell.
    pub justify_items: AlignItems,
    /// Distribution of grid tracks along the block axis (rows).
    ///
    /// Grid's `justify-content` needs no second field: it distributes tracks
    /// along the inline axis, which is exactly what [`Self::justify_content`]
    /// already states for a flex row.
    pub align_content: AlignContent,
    /// Forced break before this box (page media).
    pub break_before: Break,
    /// Forced break after this box (page media).
    pub break_after: Break,
    /// Whether this box avoids breaking inside (page media).
    pub break_inside_avoid: bool,
    /// Line height as a multiplier over the font size.
    pub line_height: Option<f32>,
    /// Resolved `content` value (page-margin boxes).
    pub content: Vec<ContentPart>,
    /// How a replaced element is fitted into its box.
    pub object_fit: ObjectFit,
    /// Named page this box is laid out on (page media).
    pub page: Option<String>,
    /// Minimum lines kept together after a break (page media).
    pub orphans: usize,
    /// Minimum lines kept together before a break (page media).
    pub widows: usize,
    /// Resolved list-item marker text (e.g. "1. ") for `<li>` elements.
    ///
    /// This is computed from the element's position among its `<ol>` siblings
    /// and is consumed by the layout engine as the first inline run of the
    /// list item. It is not inherited.
    pub list_style_marker: Option<String>,
}

impl ComputedStyle {
    /// The shared CSS initial values, followed by the medium's own
    /// initial values ([`StyleProfile::initial`]).
    ///
    /// The font size starts at the profile's root size — 12pt on a page
    /// is the same physical size as 16px on a screen — so `rem` and a
    /// percentage `font-size` at the root agree with it.
    pub fn initial(profile: &StyleProfile) -> Self {
        let mut style = ComputedStyle {
            display: Display::Inline,
            font_family: "Helvetica".to_string(),
            font_family_list: vec!["Helvetica".to_string()],
            font_size: profile.scale.root_font_size,
            font_style: FontStyle::Normal,
            font_weight: 400,
            text_align: TextAlign::Start,
            letter_spacing: 0.0,
            text_transform: TextTransform::None,
            word_break_all: false,
            table_layout_fixed: false,
            color: None,
            background: None,
            underline: false,
            dim: false,
            visibility: Visibility::Visible,
            cursor: None,
            overflow: Overflow::Visible,
            position: Position::Static,
            inset: Inset::default(),
            z_index: None,
            transform: Vec::new(),
            box_shadow: Vec::new(),
            opacity: 1.0,
            white_space: WhiteSpace::Normal,
            margin: Edges::default(),
            margin_auto: (false, false),
            padding: Edges::default(),
            border_width: Edges::default(),
            border_color: None,
            border_style: BorderStyle::None,
            border_radius: Dimension::Length(0.0),
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            max_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_height: Dimension::Auto,
            flex_direction: FlexDirection::Row,
            flex_wrap: false,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Stretch,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            align_self: AlignSelf::Auto,
            row_gap: 0.0,
            column_gap: 0.0,
            aspect_ratio: None,
            order: 0,
            direction: Direction::Ltr,
            unicode_bidi: UnicodeBidi::Normal,
            grid_template_columns: Vec::new(),
            grid_template_rows: Vec::new(),
            grid_unresolved: None,
            grid_auto_columns: TrackSize::Auto,
            grid_auto_rows: TrackSize::Auto,
            grid_auto_flow: GridAutoFlow::Row,
            grid_column_start: GridLine::Auto,
            grid_column_end: GridLine::Auto,
            grid_row_start: GridLine::Auto,
            grid_row_end: GridLine::Auto,
            justify_items: AlignItems::Stretch,
            align_content: AlignContent::Start,
            break_before: Break::Auto,
            break_after: Break::Auto,
            break_inside_avoid: false,
            line_height: None,
            content: Vec::new(),
            object_fit: ObjectFit::Fill,
            page: None,
            orphans: 2,
            widows: 2,
            list_style_marker: None,
        };

        (profile.initial)(&mut style);
        style
    }

    /// Copy the inherited properties from the parent, before the
    /// element's own declarations are applied.
    ///
    /// Text properties inherit in CSS; the cell-grid attributes
    /// (`dim`, `underline`, `white_space`) ride along with them, so a
    /// link inside a header keeps the header's size and the header's
    /// colour.
    pub fn inherit_from(&mut self, parent: &ComputedStyle) {
        self.font_family = parent.font_family.clone();
        self.font_family_list = parent.font_family_list.clone();
        // `direction` inherits; `unicode-bidi` deliberately does not.
        self.direction = parent.direction;
        self.font_size = parent.font_size;
        self.font_style = parent.font_style;
        self.font_weight = parent.font_weight;
        self.text_align = parent.text_align;
        self.letter_spacing = parent.letter_spacing;
        self.text_transform = parent.text_transform;
        self.word_break_all = parent.word_break_all;
        self.color = parent.color;
        self.line_height = parent.line_height;
        self.widows = parent.widows;
        self.orphans = parent.orphans;
        self.dim = parent.dim;
        self.underline = parent.underline;
        self.visibility = parent.visibility;
        self.cursor = parent.cursor.clone();
        self.white_space = parent.white_space;
    }

    /// This style with the paint taken out of it.
    ///
    /// The paint properties — the colours, the shadow, the opacity, the
    /// transform — are read by the painter and by nothing else, so a
    /// change in them alone cannot move a box. What is left is what the
    /// layout reads.
    ///
    /// Everything else is compared. A property added later is treated as
    /// moving a box until it says otherwise, so a layout that was not
    /// needed is cheap and one that was needed but skipped is a bug.
    pub fn without_paint(&self) -> ComputedStyle {
        let mut style = self.clone();

        style.color = None;
        style.background = None;
        style.underline = false;
        style.dim = false;
        style.visibility = Visibility::Visible;
        style.cursor = None;
        style.z_index = None;
        style.transform = Vec::new();
        style.box_shadow = Vec::new();
        style.opacity = 1.0;
        style.border_color = None;
        style.border_style = BorderStyle::None;
        style.border_radius = Dimension::Length(0.0);

        style
    }
}

/// Whether a change between these two styles can move a box.
///
/// The layout reads the box and text properties; the paint reads the
/// rest. A change in a paint property alone cannot move anything, so a
/// backend that only has to repaint does not have to lay the page out
/// again.
///
/// The answer is conservative: everything the layout reads is compared,
/// and a property added later is treated as moving a box until it says
/// otherwise.
pub fn moves_a_box(before: &ComputedStyle, after: &ComputedStyle) -> bool {
    before.without_paint() != after.without_paint()
}

/// Compute one element's style: the medium's initial values, then
/// inheritance, then the medium's user-agent defaults, then the matched
/// declarations in cascade order (the last write wins).
pub fn compute_style(
    el: &Element,
    sheet: &StyleSheet,
    parent: Option<&ComputedStyle>,
    ctx: &ElemCtx,
    profile: &StyleProfile,
) -> ComputedStyle {
    let env = profile.media_env(ctx);
    let decls = crate::Rules::prepare(sheet, &env).matched(el, ctx);

    compute_style_from(el, &decls, parent, ctx, profile)
}

/// Compute one element's style from declarations that are already matched.
///
/// The same as [`compute_style`], for a caller that has matched the
/// element's declarations itself — a backend that also *reports* on the
/// declarations it matched would otherwise match them twice, and matching
/// is the most expensive thing the cascade does.
pub fn compute_style_from(
    el: &Element,
    decls: &[&Declaration],
    parent: Option<&ComputedStyle>,
    ctx: &ElemCtx,
    profile: &StyleProfile,
) -> ComputedStyle {
    let mut style = ComputedStyle::initial(profile);

    if let Some(p) = parent {
        style.inherit_from(p);
    }

    (profile.ua_defaults)(el.name.as_ref(), &mut style);

    let viewport_width = profile.scale.units(ctx.viewport_width_px);

    for decl in decls {
        apply_declaration(&mut style, decl, parent, viewport_width, profile);
    }

    // Compute the default list-item marker for `<li>` children of `<ol>`.
    // The marker is based on the element's index among its `<li>` siblings
    // within the same parent list.
    if style.list_style_marker.is_none()
        && el.name.as_ref() == "li"
        && let Some(parent) = ctx.ancestors.last()
        && parent.name.as_ref() == "ol"
    {
        let index = ctx
            .prev_elements
            .iter()
            .filter(|e| e.name.as_ref() == "li")
            .count()
            + 1;
        style.list_style_marker = Some(format!("{}. ", index));
    }

    style
}

/// Compute the style of a pseudo-element (`::before` / `::after`),
/// which carries only its `content` and the box properties that content
/// is styled with. `None` when the element has no such pseudo-element.
pub fn compute_pseudo_style(
    el: &Element,
    sheet: &StyleSheet,
    parent: Option<&ComputedStyle>,
    ctx: &ElemCtx,
    which: &str,
    profile: &StyleProfile,
) -> Option<ComputedStyle> {
    let env = profile.media_env(ctx);
    let decls = crate::Rules::prepare(sheet, &env).matched_pseudo(el, ctx, which);

    if decls.is_empty() {
        return None;
    }

    let mut style = ComputedStyle::initial(profile);

    if let Some(p) = parent {
        style.inherit_from(p);
    }

    let viewport_width = profile.scale.units(ctx.viewport_width_px);

    for decl in decls {
        apply_declaration(&mut style, decl, parent, viewport_width, profile);
    }

    if style.content.is_empty() {
        return None;
    }

    Some(style)
}

/// Compute a style from a raw declaration list (used where there is no
/// element to cascade against — `@page` margin boxes).
pub fn compute_from_decls(decls: &[Declaration], profile: &StyleProfile) -> ComputedStyle {
    let mut style = ComputedStyle::initial(profile);

    for d in decls {
        apply_declaration(&mut style, d, None, 0.0, profile);
    }

    style
}

/// Apply one declaration: resolve its value against the element's font
/// size, the parent's font size, and the viewport, then write the
/// property it names. Unknown properties and invalid values are
/// ignored, per CSS.
pub fn apply_declaration(
    style: &mut ComputedStyle,
    decl: &Declaration,
    parent: Option<&ComputedStyle>,
    viewport_width: f32,
    profile: &StyleProfile,
) {
    let name = decl.name.as_ref();
    let value = &decl.value;

    // Resolving against the element's own font size at declaration
    // time: only `font-size` changes it, and it resolves against the
    // size the element started with.
    let lctx = LenCtx::new(profile, style.font_size, parent, viewport_width);
    let lp = |v: &Value| resolve_length(v, &lctx);
    let dim = |v: &Value| match keyword(v).as_deref() {
        Some("auto") => Dimension::Auto,
        _ => match v {
            Value::Percentage(p) => Dimension::Percent(p.value() / 100.0),
            _ => lp(v).map(Dimension::Length).unwrap_or(Dimension::Auto),
        },
    };

    match name {
        "display" => {
            if let Some(kw) = keyword(value) {
                style.display = match kw.as_str() {
                    "block" | "inline-block" | "flow-root" => Display::Block,
                    "inline" => Display::Inline,
                    "flex" | "inline-flex" => Display::Flex,
                    "grid" | "inline-grid" => Display::Grid,
                    "none" => Display::None,
                    _ => return,
                };
            }
        }
        "font-family" => {
            let list = crate::values::family_list(value);
            if let Some(first) = list.first() {
                style.font_family = first.clone();
                style.font_family_list = list;
            }
        }
        "font-size" => {
            if let Some(sz) = lp(value) {
                style.font_size = sz.max(0.0);
            }
        }
        "font-weight" => {
            // The number is what the cascade keeps; `font_style` is the
            // coarse bold/roman axis for media that can only pick a face.
            let weight = match keyword(value) {
                Some(kw) => match kw.as_str() {
                    "normal" | "lighter" => 400,
                    "bold" | "bolder" => 700,
                    // Numeric keywords (`600` … `900`) carry their number.
                    _ => match kw.parse::<u16>() {
                        Ok(n) => n.clamp(100, 900),
                        Err(_) => return,
                    },
                },
                None => match value {
                    Value::Integer(i) => i.value().clamp(100, 900) as u16,
                    Value::Number(n) => n.value().round().clamp(100.0, 900.0) as u16,
                    _ => return,
                },
            };

            style.font_weight = weight;
            // Weight changes only the bold axis; a slanted face stays slanted.
            style.font_style = style.font_style.with_bold(weight >= 600);
        }
        "font-style" => {
            if let Some(kw) = keyword(value) {
                let italic = kw == "italic" || kw == "oblique";
                style.font_style = style.font_style.with_italic(italic);
            }
        }
        "text-align" => match keyword(value).as_deref() {
            Some("start") => style.text_align = TextAlign::Start,
            Some("left") => style.text_align = TextAlign::Left,
            Some("center") => style.text_align = TextAlign::Center,
            Some("right") => style.text_align = TextAlign::Right,
            Some("end") => style.text_align = TextAlign::End,
            _ => {}
        },
        "letter-spacing" => match keyword(value).as_deref() {
            Some("normal") => style.letter_spacing = 0.0,
            _ => {
                if let Some(ls) = lp(value) {
                    style.letter_spacing = ls;
                }
            }
        },
        "text-transform" => {
            style.text_transform = match keyword(value).as_deref() {
                Some("uppercase") => TextTransform::Uppercase,
                Some("lowercase") => TextTransform::Lowercase,
                Some("capitalize") => TextTransform::Capitalize,
                _ => TextTransform::None,
            };
        }
        "word-break" => {
            style.word_break_all = matches!(keyword(value).as_deref(), Some("break-all"));
        }
        "table-layout" => {
            style.table_layout_fixed = matches!(keyword(value).as_deref(), Some("fixed"));
        }
        "color" => {
            if let Some(c) = color_from_value(value) {
                style.color = Some(c);
            }
        }
        "background" | "background-color" => {
            if let Some(c) = color_from_value(value) {
                style.background = Some(c);
            }
        }
        "visibility" => {
            style.visibility = match keyword(value).as_deref() {
                Some("hidden") | Some("collapse") => Visibility::Hidden,
                _ => Visibility::Visible,
            };
        }
        "cursor" => {
            style.cursor = keyword(value).filter(|k| !k.is_empty());
        }
        "position" => {
            style.position = match keyword(value).as_deref() {
                Some("relative") => Position::Relative,
                Some("absolute") => Position::Absolute,
                Some("fixed") => Position::Fixed,
                Some("sticky") => Position::Sticky,
                _ => Position::Static,
            };
        }
        "top" | "right" | "bottom" | "left" => {
            // `auto` is not zero: it means "do not place by this edge".
            let auto = keyword(value).as_deref() == Some("auto");
            let resolved = if auto {
                None
            } else {
                let mut edges = Edges::default();
                expand_edges(value, &lctx, &mut edges);
                Some(match name {
                    "top" => edges.top,
                    "right" => edges.right,
                    "bottom" => edges.bottom,
                    _ => edges.left,
                })
            };

            match name {
                "top" => style.inset.top = resolved,
                "right" => style.inset.right = resolved,
                "bottom" => style.inset.bottom = resolved,
                _ => style.inset.left = resolved,
            }
        }
        "z-index" => {
            style.z_index = match value {
                Value::Integer(i) => Some(i.value()),
                Value::Number(n) => Some(n.value() as i32),
                _ => None,
            };
        }
        "transform" => {
            style.transform = transform_functions(value, &lctx);
        }
        "overflow" => {
            style.overflow = match keyword(value).as_deref() {
                Some("hidden") => Overflow::Hidden,
                Some("scroll") => Overflow::Scroll,
                Some("auto") => Overflow::Auto,
                _ => Overflow::Visible,
            };
        }
        "box-shadow" => {
            if let Some(shadow) = parse_box_shadow(value, &lp) {
                style.box_shadow = vec![shadow];
            }
        }
        "opacity" => match value {
            Value::Number(n) => style.opacity = n.value().clamp(0.0, 1.0),
            Value::Integer(i) => style.opacity = (i.value() as f32).clamp(0.0, 1.0),
            Value::Percentage(p) => style.opacity = (p.value() / 100.0).clamp(0.0, 1.0),
            _ => {}
        },
        "text-decoration" | "text-decoration-line" => match keyword(value).as_deref() {
            // `none` clears the decoration, so a medium's default can be
            // turned off by the author — which is the whole point of the
            // property.
            Some("none") => style.underline = false,
            Some("underline") => style.underline = true,
            _ => {
                if list_contains(value, "underline") {
                    style.underline = true;
                }
            }
        },
        "white-space" => match keyword(value).as_deref() {
            Some("pre") | Some("pre-wrap") | Some("break-spaces") => {
                style.white_space = WhiteSpace::Pre
            }
            Some("nowrap") => style.white_space = WhiteSpace::NoWrap,
            Some("normal") => style.white_space = WhiteSpace::Normal,
            _ => {}
        },
        "margin" => expand_margin(style, value, &lctx),
        "margin-top" => set(&mut style.margin.top, lp(value)),
        "margin-right" => set_auto(
            &mut style.margin.right,
            &mut style.margin_auto.1,
            value,
            &lp,
        ),
        "margin-bottom" => set(&mut style.margin.bottom, lp(value)),
        "margin-left" => set_auto(&mut style.margin.left, &mut style.margin_auto.0, value, &lp),
        "padding" => expand_edges(value, &lctx, &mut style.padding),
        "padding-top" => set(&mut style.padding.top, lp(value)),
        "padding-right" => set(&mut style.padding.right, lp(value)),
        "padding-bottom" => set(&mut style.padding.bottom, lp(value)),
        "padding-left" => set(&mut style.padding.left, lp(value)),
        "border" => apply_border(style, value, None, &lctx),
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let edge = match name {
                "border-top" => "top",
                "border-right" => "right",
                "border-bottom" => "bottom",
                "border-left" => "left",
                _ => return,
            };
            apply_border(style, value, Some(edge), &lctx);
        }
        "border-width" => {
            expand_edges(value, &lctx, &mut style.border_width);

            // A width with no style drawn means no border at all, so
            // give the width something to draw as.
            if style.border_width != Edges::default() {
                style.border_style = BorderStyle::Solid;
            }
        }
        "border-style" => {
            if let Some(kw) = keyword(value)
                && let Some(s) = BorderStyle::from_keyword(&kw)
            {
                style.border_style = s;
            }
        }
        "border-color" => {
            if let Some(c) = color_from_value(value) {
                style.border_color = Some(c);
            }
        }
        "border-radius" => style.border_radius = dim(value),
        "width" => style.width = dim(value),
        "height" => style.height = dim(value),
        "min-width" => style.min_width = dim(value),
        "max-width" => style.max_width = dim(value),
        "min-height" => style.min_height = dim(value),
        "max-height" => style.max_height = dim(value),
        "flex-direction" => {
            if let Some(kw) = keyword(value) {
                style.flex_direction = match kw.as_str() {
                    "row" => FlexDirection::Row,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column" => FlexDirection::Column,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => return,
                };
            }
        }
        "flex-wrap" => {
            if let Some(kw) = keyword(value) {
                style.flex_wrap = matches!(kw.as_str(), "wrap" | "wrap-reverse");
            }
        }
        "justify-content" => match keyword(value).as_deref() {
            Some("flex-start") | Some("start") => style.justify_content = JustifyContent::Start,
            Some("center") => style.justify_content = JustifyContent::Center,
            Some("flex-end") | Some("end") | Some("right") => {
                style.justify_content = JustifyContent::End
            }
            Some("space-between") => style.justify_content = JustifyContent::SpaceBetween,
            Some("space-around") => style.justify_content = JustifyContent::SpaceAround,
            Some("space-evenly") => style.justify_content = JustifyContent::SpaceEvenly,
            _ => {}
        },
        "align-items" => match keyword(value).as_deref() {
            Some("flex-start") | Some("start") => style.align_items = AlignItems::Start,
            Some("center") => style.align_items = AlignItems::Center,
            Some("flex-end") | Some("end") => style.align_items = AlignItems::End,
            Some("stretch") => style.align_items = AlignItems::Stretch,
            Some("baseline") => style.align_items = AlignItems::Baseline,
            _ => {}
        },
        "flex-grow" => match value {
            Value::Number(n) => style.flex_grow = n.value().max(0.0),
            Value::Integer(i) => style.flex_grow = (i.value()).max(0) as f32,
            _ => {}
        },
        "flex-shrink" => match value {
            Value::Number(n) => style.flex_shrink = n.value().max(0.0),
            Value::Integer(i) => style.flex_shrink = (i.value()).max(0) as f32,
            _ => {}
        },
        "flex-basis" => {
            style.flex_basis = match value {
                Value::Percentage(p) => Dimension::Percent(p.value() / 100.0),
                _ => lp(value).map(Dimension::Length).unwrap_or(Dimension::Auto),
            };
        }
        "align-self" => {
            style.align_self = match keyword(value).as_deref() {
                Some("flex-start") | Some("start") => AlignSelf::Start,
                Some("center") => AlignSelf::Center,
                Some("flex-end") | Some("end") => AlignSelf::End,
                Some("stretch") => AlignSelf::Stretch,
                Some("baseline") => AlignSelf::Baseline,
                _ => AlignSelf::Auto,
            };
        }
        // `gap: <row> [<column>]` sets both; the longhands set one each. A single length sets both to it,
        // which is the one piece of the shorthand that is not obvious from the property names.
        "gap" => {
            if let Some(lengths) = two_lengths(value, &lp) {
                style.row_gap = lengths.0;
                style.column_gap = lengths.1;
            }
        }
        "row-gap" => set(&mut style.row_gap, lp(value)),
        "column-gap" => set(&mut style.column_gap, lp(value)),
        // `aspect-ratio: <width> / <height>`, or a single number.
        "aspect-ratio" => {
            style.aspect_ratio = match value {
                Value::Ratio(ratio) if ratio.denominator() != 0.0 => {
                    Some(ratio.numerator() as f64 / ratio.denominator() as f64)
                }
                Value::Number(n) if n.value() > 0.0 => Some(n.value() as f64),
                _ => keyword(value)
                    .and_then(|kw| kw.parse::<f64>().ok())
                    .filter(|ratio| *ratio > 0.0),
            };
        }
        "order" => {
            if let Value::Integer(i) = value {
                style.order = i.value();
            }
        }
        // `flex: none | <grow> | <grow> <shrink> | <grow> <shrink> <basis>`, and the old
        // `flex: <grow> <basis>` reading that every hand-written sheet still uses.
        "flex" => apply_flex_shorthand(style, value),
        "direction" => {
            if let Some(kw) = keyword(value) {
                style.direction = match kw.as_str() {
                    "ltr" => Direction::Ltr,
                    "rtl" => Direction::Rtl,
                    _ => return,
                };
            }
        }
        "unicode-bidi" => {
            if let Some(kw) = keyword(value) {
                style.unicode_bidi = match kw.as_str() {
                    "normal" => UnicodeBidi::Normal,
                    "embed" => UnicodeBidi::Embed,
                    "isolate" => UnicodeBidi::Isolate,
                    "bidi-override" => UnicodeBidi::BidiOverride,
                    "plaintext" => UnicodeBidi::Plaintext,
                    _ => return,
                };
            }
        }
        "grid-template-columns" => match track_list_try(value, &lctx) {
            Ok(tracks) => style.grid_template_columns = tracks,
            Err(error) => style.grid_unresolved = Some(error.to_string()),
        },
        "grid-template-rows" => match track_list_try(value, &lctx) {
            Ok(tracks) => style.grid_template_rows = tracks,
            Err(error) => style.grid_unresolved = Some(error.to_string()),
        },
        "grid-auto-columns" => {
            if let Some(track) = track_size(value, &lctx) {
                style.grid_auto_columns = track;
            }
        }
        "grid-auto-rows" => {
            if let Some(track) = track_size(value, &lctx) {
                style.grid_auto_rows = track;
            }
        }
        "grid-auto-flow" => {
            let words = keywords(value);
            style.grid_auto_flow = match words.first().map(String::as_str) {
                Some("column") if words.len() > 1 => GridAutoFlow::ColumnDense,
                Some("column") => GridAutoFlow::Column,
                Some("row") if words.len() > 1 => GridAutoFlow::RowDense,
                Some("row") => GridAutoFlow::Row,
                _ => return,
            };
        }
        "grid-column" => {
            if let Some((start, end)) = grid_placement(value) {
                style.grid_column_start = start;
                style.grid_column_end = end;
            }
        }
        "grid-row" => {
            if let Some((start, end)) = grid_placement(value) {
                style.grid_row_start = start;
                style.grid_row_end = end;
            }
        }
        "grid-column-start" => {
            if let Some(line) = grid_line(value) {
                style.grid_column_start = line;
            }
        }
        "grid-column-end" => {
            if let Some(line) = grid_line(value) {
                style.grid_column_end = line;
            }
        }
        "grid-row-start" => {
            if let Some(line) = grid_line(value) {
                style.grid_row_start = line;
            }
        }
        "grid-row-end" => {
            if let Some(line) = grid_line(value) {
                style.grid_row_end = line;
            }
        }
        "justify-items" => {
            style.justify_items = match keyword(value).as_deref() {
                Some("start") | Some("left") => AlignItems::Start,
                Some("center") => AlignItems::Center,
                Some("end") | Some("right") => AlignItems::End,
                Some("stretch") | Some("legacy") => AlignItems::Stretch,
                _ => return,
            };
        }
        "align-content" => {
            style.align_content = match keyword(value).as_deref() {
                Some("start") | Some("flex-start") => AlignContent::Start,
                Some("center") => AlignContent::Center,
                Some("end") | Some("flex-end") => AlignContent::End,
                Some("space-between") => AlignContent::SpaceBetween,
                Some("space-around") => AlignContent::SpaceAround,
                Some("space-evenly") => AlignContent::SpaceEvenly,
                Some("stretch") | Some("normal") => AlignContent::Stretch,
                _ => return,
            };
        }
        "break-inside" | "page-break-inside" => {
            if matches!(keyword(value).as_deref(), Some("avoid")) {
                style.break_inside_avoid = true;
            }
        }
        "page-break-before" | "break-before" => {
            style.break_before = match keyword(value).as_deref() {
                Some("always") | Some("page") => Break::Page,
                Some("left") => Break::Left,
                Some("right") => Break::Right,
                _ => Break::Auto,
            };
        }
        "page-break-after" | "break-after" => {
            style.break_after = match keyword(value).as_deref() {
                Some("always") | Some("page") => Break::Page,
                Some("left") => Break::Left,
                Some("right") => Break::Right,
                _ => Break::Auto,
            };
        }
        "page" => style.page = keyword(value),
        "widows" => {
            if let Value::Integer(i) = value {
                style.widows = (i.value() as usize).max(1);
            }
        }
        "orphans" => {
            if let Value::Integer(i) = value {
                style.orphans = (i.value() as usize).max(1);
            }
        }
        "line-height" => match value {
            Value::Number(n) => style.line_height = Some(n.value()),
            Value::Integer(i) => style.line_height = Some(i.value() as f32),
            Value::Length(_) => {
                // Lengths resolve to a multiplier over the font size.
                if let Some(lh) = lp(value) {
                    style.line_height = Some(lh / style.font_size);
                }
            }
            _ => {}
        },
        "content" => style.content = parse_content(value),
        "object-fit" => {
            if let Some(kw) = keyword(value) {
                style.object_fit = match kw.as_str() {
                    "cover" => ObjectFit::Cover,
                    "contain" => ObjectFit::Contain,
                    "none" => ObjectFit::None,
                    _ => ObjectFit::Fill,
                };
            }
        }
        _ => {} // unsupported property: ignored
    }
}

/// Write `value` into `slot` when it resolved to a length.
fn set(slot: &mut f32, value: Option<f32>) {
    if let Some(v) = value {
        *slot = v;
    }
}

/// The one or two lengths of `gap`, in row-then-column order.
///
/// `gap: 6px` sets both; `gap: 20px 8px` sets rows then columns, the same order CSS uses for every
/// two-value shorthand. Anything else leaves the property alone rather than guessing.
fn two_lengths(value: &Value, lp: &impl Fn(&Value) -> Option<f32>) -> Option<(f32, f32)> {
    let one = |value: &Value| match value {
        Value::Length(_) => lp(value),
        Value::Number(number) => Some(number.value()),
        Value::Integer(integer) => Some(integer.value() as f32),
        _ => None,
    };
    match value {
        Value::List(items) => {
            let lengths: Vec<f32> = items.iter().filter_map(one).collect();
            match lengths.as_slice() {
                [both] => Some((*both, *both)),
                [row, column] => Some((*row, *column)),
                _ => None,
            }
        }
        other => one(other).map(|both| (both, both)),
    }
}

/// A bare length in the medium's units, without a length context: `gap` resolves against no font size, and a
/// percentage gap has no containing block to be a percentage of at cascade time.
fn number_or_length(value: &Value) -> Option<f32> {
    match value {
        Value::Length(length) => Some(length.value()),
        Value::Number(number) => Some(number.value()),
        // `flex: 2 0 40px` arrives with its counts as integers, not numbers: `Integer` is the parser's type for
        // a bare count, and missing it left the grow factor at zero while the shrink factor was set.
        Value::Integer(integer) => Some(integer.value() as f32),
        _ => None,
    }
}

/// `flex` in its full form: `none`, one number, two, or three.
///
/// The first number is the grow factor, the second the shrink factor, and the third the basis. One number
/// means `flex: <grow> 1 0` — the shorthand every sheet writes as `flex: 1` and expects to fill its share —
/// and two mean `flex: <grow> <shrink> 0`. A bare length in second position is the old two-value reading,
/// `flex: <grow> <basis>`, because sheets in the wild still use it and reading it as a shrink factor would
/// silently change their layout.
fn apply_flex_shorthand(style: &mut ComputedStyle, value: &Value) {
    let items: Vec<&Value> = match value {
        Value::List(items) => items.iter().collect(),
        single => vec![single],
    };

    if items.len() == 1 {
        if keyword(items[0]).as_deref() == Some("none") {
            style.flex_grow = 0.0;
            style.flex_shrink = 0.0;
            style.flex_basis = Dimension::Auto;
            return;
        }
        if matches!(items[0], Value::Integer(_))
            && let Some(grow) = number_or_length(items[0])
        {
            style.flex_grow = grow.max(0.0);
            style.flex_shrink = 1.0;
            style.flex_basis = Dimension::Length(0.0);
        }
        return;
    }

    let Some(grow) = number_or_length(items[0]) else {
        return;
    };
    style.flex_grow = grow.max(0.0);

    match items.get(1) {
        Some(Value::Integer(_)) | Some(Value::Number(_)) if items.len() >= 3 => {
            style.flex_shrink = number_or_length(items[1]).unwrap_or(1.0).max(0.0);
            style.flex_basis = flex_basis(items[2]);
        }
        Some(Value::Integer(_)) | Some(Value::Number(_)) => {
            style.flex_shrink = number_or_length(items[1]).unwrap_or(1.0).max(0.0);
            style.flex_basis = Dimension::Length(0.0);
        }
        Some(basis) => {
            // `flex: <grow> <basis>` — the old two-value reading.
            style.flex_shrink = 1.0;
            style.flex_basis = flex_basis(basis);
        }
        None => {}
    }
}

/// The third component of `flex`: `auto`, a percentage, or a length.
fn flex_basis(value: &Value) -> Dimension {
    match value {
        Value::Percentage(percent) => Dimension::Percent(percent.value() / 100.0),
        Value::Length(length) => Dimension::Length(length.value()),
        Value::Integer(_) | Value::Number(_) => Dimension::Length(0.0),
        _ => Dimension::Auto,
    }
}

/// Write a margin edge, tracking `auto` separately from its zeroed
/// length.
fn set_auto(slot: &mut f32, auto: &mut bool, value: &Value, lp: &impl Fn(&Value) -> Option<f32>) {
    if keyword(value).as_deref() == Some("auto") {
        *auto = true;
        *slot = 0.0;
    } else {
        *auto = false;
        set(slot, lp(value));
    }
}

/// Read a CSS `box-shadow` value: an offset, an optional blur, an optional
/// spread, and an optional colour.
///
/// The lengths are in the order they appear; the colour may come first or
/// last, as CSS allows.
fn parse_box_shadow(value: &Value, lp: &impl Fn(&Value) -> Option<f32>) -> Option<BoxShadow> {
    let items: Vec<&Value> = match value {
        Value::List(items) => items.iter().collect(),
        other => vec![other],
    };

    let mut lengths: Vec<f32> = Vec::new();
    let mut color = None;
    let mut alpha = 1.0f32;
    let mut inset = false;

    for item in items {
        if keyword(item).as_deref() == Some("inset") {
            inset = true;
            continue;
        }
        if let Value::Color(c) = item {
            if let Some((rgb, a)) = color_rgb(c) {
                color = Some(rgb);
                // The style's colours are opaque, so the alpha travels
                // beside the colour.
                alpha = a;
            }
            continue;
        }
        if let Some(length) = lp(item) {
            lengths.push(length);
        }
    }

    if lengths.len() < 2 {
        return None;
    }

    Some(BoxShadow {
        offset: (lengths[0], lengths[1]),
        blur: lengths.get(2).copied().unwrap_or(0.0),
        spread: lengths.get(3).copied().unwrap_or(0.0),
        color,
        alpha,
        inset,
    })
}

/// A CSS colour as the style's opaque colour, with its alpha beside it.
fn color_rgb(color: &mrk_css::css::values::Color) -> Option<(Rgb8, f32)> {
    use mrk_css::css::values::ColorKind;
    let rgb = color.clone().into_rgb().ok()?;
    match rgb.kind() {
        ColorKind::Rgb { r, g, b, alpha } => Some((Rgb8::new(*r, *g, *b), alpha.unwrap_or(1.0))),
        _ => None,
    }
}

/// Whether `value` is a list that contains the keyword `needle`.
fn list_contains(value: &Value, needle: &str) -> bool {
    match value {
        Value::List(items) => items.iter().any(|v| keyword(v).as_deref() == Some(needle)),
        _ => false,
    }
}

/// CSS 1→4 margin expansion with `auto` support. `auto` sets the
/// corresponding edge to 0 and flags it in `margin_auto` (only
/// left/right autos have layout effect); anything that does not resolve
/// leaves the edge alone on the top/bottom and zeroes the sides.
fn expand_margin(style: &mut ComputedStyle, value: &Value, lctx: &LenCtx) {
    let items: Vec<Option<f32>> = match value {
        Value::List(items) => items
            .iter()
            .map(|v| match keyword(v).as_deref() {
                Some("auto") => None,
                _ => Some(resolve_length(v, lctx).unwrap_or(0.0)),
            })
            .collect(),
        _ => match keyword(value).as_deref() {
            Some("auto") => vec![None],
            _ => vec![Some(resolve_length(value, lctx).unwrap_or(0.0))],
        },
    };

    let (t, r, b, l) = match items.as_slice() {
        [a] => (*a, *a, *a, *a),
        [v, h] => (*v, *h, *v, *h),
        [t, h, b] => (*t, *h, *b, *h),
        [t, r, b, l] => (*t, *r, *b, *l),
        _ => return,
    };

    set(&mut style.margin.top, t);
    set(&mut style.margin.bottom, b);

    match r {
        None => {
            style.margin_auto.1 = true;
            style.margin.right = 0.0;
        }
        Some(v) => {
            style.margin_auto.1 = false;
            style.margin.right = v;
        }
    }

    match l {
        None => {
            style.margin_auto.0 = true;
            style.margin.left = 0.0;
        }
        Some(v) => {
            style.margin_auto.0 = false;
            style.margin.left = v;
        }
    }
}

/// `border[-edge]: <width> <style> <color>` in any order. With `edge`
/// set, only that side's width is touched; the colour and style apply
/// to the whole box (per-edge colours are out of scope).
fn apply_border(style: &mut ComputedStyle, value: &Value, edge: Option<&str>, lctx: &LenCtx) {
    let items: &[Value] = match value {
        Value::List(items) => items,
        v => std::slice::from_ref(v),
    };

    for item in items {
        match item {
            Value::Length(_) | Value::Integer(_) => {
                if let Some(w) = resolve_length(item, lctx) {
                    match edge {
                        None => style.border_width = Edges::uniform(w),
                        Some("top") => style.border_width.top = w,
                        Some("right") => style.border_width.right = w,
                        Some("bottom") => style.border_width.bottom = w,
                        Some("left") => style.border_width.left = w,
                        _ => {}
                    }
                }
            }
            Value::Color(_) => {
                if let Some(c) = color_from_value(item) {
                    style.border_color = Some(c);
                }
            }
            Value::Identifier(_) => {
                if let Some(kw) = keyword(item)
                    && let Some(s) = BorderStyle::from_keyword(&kw)
                {
                    style.border_style = s;
                }
            }
            _ => {}
        }
    }
}

/// The transform functions of a `transform` value, with their lengths
/// resolved.
///
/// A transform is a *list* of functions, and each one is a value of its
/// own. A function the medium cannot honour — a 3-D one, a length in a
/// unit it does not know — is dropped, and the rest of the list still
/// applies.
fn transform_functions(value: &Value, lctx: &LenCtx) -> Vec<Transform> {
    use mrk_css::css::values::TransformFunction;

    let functions: Vec<TransformFunction> = match value {
        Value::Transform(f) => vec![*f],
        Value::List(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::Transform(f) => Some(*f),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };

    functions
        .into_iter()
        .filter_map(|function| resolve_transform(function, lctx))
        .collect()
}

/// One transform function, with its lengths in the profile's units.
fn resolve_transform(
    function: mrk_css::css::values::TransformFunction,
    lctx: &LenCtx,
) -> Option<Transform> {
    use mrk_css::css::values::TransformFunction;

    let len = |l: mrk_css::css::values::Length| resolve_length(&Value::Length(l), lctx);

    Some(match function {
        TransformFunction::Translate(x, y) => Transform::Translate(len(x)?, len(y)?),
        TransformFunction::TranslateX(x) => Transform::TranslateX(len(x)?),
        TransformFunction::TranslateY(y) => Transform::TranslateY(len(y)?),
        TransformFunction::Scale(x, y) => Transform::Scale(x, y),
        TransformFunction::ScaleX(x) => Transform::ScaleX(x),
        TransformFunction::ScaleY(y) => Transform::ScaleY(y),
        TransformFunction::Rotate(a) => Transform::Rotate(a.to_degrees()),
        TransformFunction::Skew(x, y) => Transform::Skew(x.to_degrees(), y.to_degrees()),
        TransformFunction::SkewX(x) => Transform::SkewX(x.to_degrees()),
        TransformFunction::SkewY(y) => Transform::SkewY(y.to_degrees()),
        // The 3-D functions have no meaning in a 2-D medium.
        _ => return None,
    })
}

/// A piece of a `content:` value in a page-margin box.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentPart {
    /// Literal text.
    Str(String),
    /// `counter(page)` — the current page number.
    PageCounter,
    /// `counter(pages)` — the total page count.
    PagesCounter,
}

/// Parse a `content` declaration value: quoted strings plus
/// `counter(page)` / `counter(pages)`. Keywords (`none`, `normal`,
/// `open-quote`, …) and anything unrecognized are dropped.
pub fn parse_content(value: &Value) -> Vec<ContentPart> {
    use mrk_css::css::values::Counter;

    fn counter_name(name: &str) -> Option<ContentPart> {
        match name {
            "page" => Some(ContentPart::PageCounter),
            "pages" => Some(ContentPart::PagesCounter),
            _ => None,
        }
    }

    fn counter_part(v: &Value) -> Option<ContentPart> {
        match v {
            Value::Function { name, args } if name == "counter" => match args.first() {
                Some(Value::Identifier(i)) => counter_name(&i.to_string()),
                _ => None,
            },
            Value::Counter(Counter::Counter { name, .. }) => counter_name(&name.to_string()),
            _ => None,
        }
    }

    match value {
        Value::String(s) => vec![ContentPart::Str(s.as_str().to_string())],
        Value::Function { .. } | Value::Counter(_) => counter_part(value).into_iter().collect(),
        Value::List(items) => items
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(ContentPart::Str(s.as_str().to_string())),
                _ => counter_part(v),
            })
            .collect(),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::MediaType;
    use crate::profile::UnitScale;
    use mrk::el;
    use mrk_css::css::parse::parse_stylesheet;

    /// A page-like profile: points, black ink, `align-items: start`.
    fn page_profile() -> StyleProfile {
        StyleProfile {
            media_type: MediaType::Print,
            scale: UnitScale::PT,
            vh_factor: Some(1.414),
            ex_units: false,
            initial: |s| {
                s.color = Some(Rgb8::BLACK);
                s.border_color = Some(Rgb8::BLACK);
                s.align_items = AlignItems::Start;
            },
            ua_defaults: |name, s| {
                if matches!(name, "div" | "p" | "h1") {
                    s.display = Display::Block;
                }
                if name == "h1" {
                    s.font_size = 24.0;
                }
            },
        }
    }

    /// A terminal-like profile: CSS pixels, medium defaults unset.
    fn terminal_profile() -> StyleProfile {
        StyleProfile {
            media_type: MediaType::Screen,
            scale: UnitScale::PX,
            vh_factor: None,
            ex_units: true,
            initial: |_| {},
            ua_defaults: |name, s| {
                if matches!(name, "div" | "p" | "h1") {
                    s.display = Display::Block;
                }
                if name == "h1" {
                    s.font_style = s.font_style.with_bold(true);
                }
            },
        }
    }

    fn compute(css: &str, profile: &StyleProfile) -> ComputedStyle {
        compute_el("div", css, profile)
    }

    fn compute_el(name: &'static str, css: &str, profile: &StyleProfile) -> ComputedStyle {
        let sheet = parse_stylesheet(css);
        let node = el(name);
        compute_style(&node, &sheet, None, &ElemCtx::default(), profile)
    }

    #[test]
    fn logical_alignment_resolves_against_direction() {
        let cases = [
            (TextAlign::Start, Direction::Ltr, TextAlign::Left),
            (TextAlign::Start, Direction::Rtl, TextAlign::Right),
            (TextAlign::End, Direction::Ltr, TextAlign::Right),
            (TextAlign::End, Direction::Rtl, TextAlign::Left),
            // Physical alignments ignore direction.
            (TextAlign::Left, Direction::Rtl, TextAlign::Left),
            (TextAlign::Right, Direction::Rtl, TextAlign::Right),
            (TextAlign::Center, Direction::Rtl, TextAlign::Center),
        ];

        for (align, direction, expected) in cases {
            assert_eq!(
                align.resolve(direction),
                expected,
                "{align:?} in {direction:?}"
            );
        }
    }

    #[test]
    fn text_align_keeps_start_distinct_from_left() {
        let start = compute("div { text-align: start; }", &page_profile());
        let left = compute("div { text-align: left; }", &page_profile());
        assert_eq!(start.text_align, TextAlign::Start);
        assert_eq!(left.text_align, TextAlign::Left);

        // The initial value is `start`, per CSS.
        let untouched = compute("div {}", &page_profile());
        assert_eq!(untouched.text_align, TextAlign::Start);
    }

    #[test]
    fn an_auto_inset_is_not_a_zero_inset() {
        let css = "div { position: absolute; top: 0; bottom: 0; left: 12pt; right: auto; }";
        let style = compute(css, &page_profile());

        // `auto` must stay distinguishable from zero: a layout engine that
        // sees 0 for both cannot tell "pin to this edge" from "ignore it".
        assert_eq!(style.inset.top, Some(0.0));
        assert_eq!(style.inset.bottom, Some(0.0));
        assert_eq!(style.inset.left, Some(12.0));
        assert_eq!(style.inset.right, None);

        // An element that sets nothing leaves all four at auto.
        let untouched = compute("div { position: relative; }", &page_profile());
        assert_eq!(untouched.inset, Inset::default());
    }

    #[test]
    fn initials_follow_the_profile() {
        let page = compute("div {}", &page_profile());
        let terminal = compute("div {}", &terminal_profile());

        // 12pt on a page is the same size as 16px on a screen.
        assert_eq!(page.font_size, 12.0);
        assert_eq!(terminal.font_size, 16.0);

        // A page starts in black ink; a terminal starts at its defaults.
        assert_eq!(page.color, Some(Rgb8::BLACK));
        assert_eq!(terminal.color, None);

        // CSS starts stretched; a page measures from the top instead.
        assert_eq!(page.align_items, AlignItems::Start);
        assert_eq!(terminal.align_items, AlignItems::Stretch);
    }

    #[test]
    fn author_declarations_win_over_ua_defaults() {
        let page = compute_el(
            "h1",
            "h1 { font-size: 30pt; display: flex; }",
            &page_profile(),
        );

        assert_eq!(page.font_size, 30.0);
        assert_eq!(page.display, Display::Flex);

        // Unset properties keep the medium's UA default.
        let untouched = compute_el("h1", "h1 {}", &page_profile());
        assert_eq!(untouched.font_size, 24.0);
        assert_eq!(untouched.display, Display::Block);
    }

    #[test]
    fn text_properties_inherit_and_carry_cell_attributes() {
        let sheet = parse_stylesheet(
            "h1 { color: red; text-align: center; } a { text-decoration: underline; }",
        );
        let parent_node = el("h1");
        let parent = compute_style(
            &parent_node,
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );

        let child_node = el("a");
        let child = compute_style(
            &child_node,
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );

        assert_eq!(child.color, Some(Rgb8::new(255, 0, 0)));
        assert_eq!(child.text_align, TextAlign::Center);
        assert_eq!(child.font_size, parent.font_size);
        // The child's own declaration, not the parent's.
        assert!(child.underline);
        assert!(!parent.underline);
    }

    #[test]
    fn text_decoration_none_clears_the_underline() {
        // A medium's default can be turned off: that is what `none` is for.
        let sheet = parse_stylesheet("a { text-decoration: none; }");
        let node = el("a");
        let style = compute_style(
            &node,
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(!style.underline);

        let sheet = parse_stylesheet("a { text-decoration: underline; }");
        let style = compute_style(
            &node,
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(style.underline);
    }

    #[test]
    fn word_break_all_breaks_inside_a_word() {
        // `break-all` lets a line break anywhere; the default breaks
        // only at the spaces.
        let sheet = parse_stylesheet("p { word-break: break-all; }");
        let style = compute_style(
            &el("p"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(style.word_break_all);

        // Unset, the words stay whole.
        let sheet = parse_stylesheet("");
        let style = compute_style(
            &el("p"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(!style.word_break_all);
    }

    #[test]
    fn word_break_is_inherited() {
        // A word broken inside its own box is broken the same way in
        // the text that runs inside it.
        let sheet = parse_stylesheet("p { word-break: break-all; }");
        let parent = compute_style(
            &el("p"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(parent.word_break_all);

        let child = compute_style(
            &el("span"),
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(child.word_break_all);
    }

    #[test]
    fn table_layout_fixed_is_the_tables_own_way_of_laying_out() {
        // A fixed table is sized by its columns, not by its contents.
        let sheet = parse_stylesheet("table { table-layout: fixed; }");
        let style = compute_style(
            &el("table"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(style.table_layout_fixed);

        // Unset, the table sizes itself to its contents.
        let sheet = parse_stylesheet("");
        let style = compute_style(
            &el("table"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(!style.table_layout_fixed);
    }

    #[test]
    fn table_layout_is_not_inherited() {
        // The layout is the table's own: a cell inside a fixed table is
        // not itself a fixed table.
        let sheet = parse_stylesheet("table { table-layout: fixed; }");
        let parent = compute_style(
            &el("table"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(parent.table_layout_fixed);

        let child = compute_style(
            &el("td"),
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(!child.table_layout_fixed);
    }

    #[test]
    fn overflow_reads_its_keyword() {
        let cases = [
            ("visible", Overflow::Visible),
            ("hidden", Overflow::Hidden),
            ("scroll", Overflow::Scroll),
            ("auto", Overflow::Auto),
        ];
        for (keyword, want) in cases {
            let sheet = parse_stylesheet(&format!("div {{ overflow: {keyword}; }}"));
            let style = compute_style(
                &el("div"),
                &sheet,
                None,
                &ElemCtx::default(),
                &terminal_profile(),
            );
            assert_eq!(style.overflow, want, "{keyword}");
        }

        // Unset, the content spills out.
        let sheet = parse_stylesheet("");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.overflow, Overflow::Visible);
        assert!(!style.overflow.clips());
        assert!(!style.overflow.scrolls());
    }

    #[test]
    fn z_index_is_a_level_or_nothing() {
        // `auto` is the absence of a level: the box is painted with the
        // flow, in the order it sits in.
        let sheet = parse_stylesheet("div { z-index: auto; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.z_index, None);

        // A level is an integer, and it may be negative.
        for (value, want) in [("3", Some(3)), ("0", Some(0)), ("-1", Some(-1))] {
            let sheet = parse_stylesheet(&format!("div {{ z-index: {value}; }}"));
            let style = compute_style(
                &el("div"),
                &sheet,
                None,
                &ElemCtx::default(),
                &terminal_profile(),
            );
            assert_eq!(style.z_index, want, "{value}");
        }

        // Unset, the box carries no level.
        let sheet = parse_stylesheet("");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.z_index, None);
    }

    #[test]
    fn a_transform_is_a_list_of_functions() {
        // A transform is a list of functions, and each one is a value of
        // its own.
        let sheet =
            parse_stylesheet("div { transform: translate(10px, 20px) rotate(45deg) scale(1.5); }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );

        assert_eq!(style.transform.len(), 3);
        assert_eq!(style.transform[0], Transform::Translate(10.0, 20.0));
        assert_eq!(style.transform[1], Transform::Rotate(45.0));
        assert_eq!(style.transform[2], Transform::Scale(1.5, 1.5));
    }

    #[test]
    fn no_transform_is_an_empty_list() {
        // `none` is no transform at all, and neither is an unset property.
        for css in ["div { transform: none; }", "div {}"] {
            let sheet = parse_stylesheet(css);
            let style = compute_style(
                &el("div"),
                &sheet,
                None,
                &ElemCtx::default(),
                &terminal_profile(),
            );
            assert!(style.transform.is_empty(), "{css}");
        }
    }

    #[test]
    fn a_transform_is_not_inherited() {
        // A transform belongs to the element it is on: a child of a
        // rotated box is not rotated with it.
        let sheet = parse_stylesheet("div { transform: rotate(45deg); }");
        let parent = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(parent.transform.len(), 1);

        let child = compute_style(
            &el("span"),
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(child.transform.is_empty());
    }

    #[test]
    fn the_paint_does_not_change_a_style_without_it() {
        // The colours, the shadow, the opacity and the transform are read
        // by the painter and by nothing else: a change in them cannot
        // move a box.
        let sheet = parse_stylesheet(
            "div { color: red; background: blue; opacity: 0.5; box-shadow: 1px 1px 2px black; }",
        );
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );

        let plain = style.without_paint();
        assert_eq!(plain.color, None);
        assert_eq!(plain.background, None);
        assert_eq!(plain.opacity, 1.0);
        assert!(plain.box_shadow.is_empty());

        // And a change in any of them leaves the style the same.
        let mut other = style.clone();
        other.color = Some(Rgb8::new(0, 255, 0));
        other.opacity = 0.25;
        other.transform = vec![crate::properties::Transform::Rotate(45.0)];
        assert_eq!(other.without_paint(), plain);
    }

    #[test]
    fn a_change_in_the_layout_shows_without_the_paint() {
        // Everything else is compared: a width is not paint.
        let sheet = parse_stylesheet("div { width: 10px; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );

        let mut wider = style.clone();
        wider.width = crate::properties::Dimension::Length(20.0);
        assert_ne!(wider.without_paint(), style.without_paint());
    }

    #[test]
    fn a_box_shadow_reads_its_parts() {
        let sheet = parse_stylesheet("div { box-shadow: 2px 4px 6px 1px rgba(0, 0, 0, 0.5); }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.box_shadow.len(), 1);
        let shadow = style.box_shadow[0];
        assert_eq!(shadow.offset, (2.0, 4.0));
        assert_eq!(shadow.blur, 6.0);
        assert_eq!(shadow.spread, 1.0);
        assert_eq!(shadow.color, Some(Rgb8::new(0, 0, 0)));
        assert!(
            (shadow.alpha - 0.5).abs() < 1e-6,
            "the alpha travels beside the colour"
        );
        assert!(!shadow.inset);
    }

    #[test]
    fn a_box_shadow_needs_an_offset() {
        let sheet = parse_stylesheet("div { box-shadow: none; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!(style.box_shadow.is_empty());
    }

    #[test]
    fn opacity_is_a_number_between_zero_and_one() {
        let sheet = parse_stylesheet("div { opacity: 0.5; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.opacity, 0.5);

        // A percentage is a fraction of opaque.
        let sheet = parse_stylesheet("div { opacity: 40%; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert!((style.opacity - 0.4).abs() < 1e-6);

        // Out of range is clamped, and unset is opaque.
        let sheet = parse_stylesheet("div { opacity: 3; }");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.opacity, 1.0);
        let sheet = parse_stylesheet("");
        let style = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(style.opacity, 1.0);
    }

    #[test]
    fn opacity_is_not_inherited() {
        // The children are composited into the group's layer, so the
        // group's own opacity is the only one that applies.
        let sheet = parse_stylesheet("div { opacity: 0.5; }");
        let parent = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        let child = compute_style(
            &el("span"),
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(parent.opacity, 0.5);
        assert_eq!(child.opacity, 1.0);
    }

    #[test]
    fn weight_and_slant_modify_only_their_own_axis() {
        let bold_italic = FontStyle::BoldItalic;

        assert_eq!(bold_italic.with_bold(false), FontStyle::Italic);
        assert_eq!(bold_italic.with_italic(false), FontStyle::Bold);
        assert_eq!(FontStyle::Bold.with_bold(false), FontStyle::Normal);
        assert_eq!(FontStyle::Italic.with_italic(false), FontStyle::Normal);

        // `font-weight: normal` on a slanted face keeps the slant.
        let s = compute(
            "div { font-style: italic; font-weight: normal; }",
            &terminal_profile(),
        );
        assert_eq!(s.font_style, FontStyle::Italic);
    }

    #[test]
    fn numeric_font_weight_survives_the_cascade() {
        // The weight axis, stop by stop: every declaration keeps its
        // number, including the ones between normal and bold that
        // `FontStyle` alone cannot name.
        let table = [
            ("100", 100u16),
            ("200", 200),
            ("300", 300),
            ("400", 400),
            ("450", 450),
            ("500", 500),
            ("550", 550),
            ("600", 600),
            ("700", 700),
            ("800", 800),
            ("900", 900),
        ];

        for (declared, expected) in table {
            let css = format!("div {{ font-weight: {declared}; }}");
            let s = compute(&css, &terminal_profile());

            assert_eq!(s.font_weight, expected, "font-weight: {declared}");
            // The coarse axis is unchanged: 600 and up is bold.
            assert_eq!(
                s.font_style.is_bold(),
                expected >= 600,
                "font-weight: {declared}"
            );
        }
    }

    #[test]
    fn font_weight_keywords_clamp_and_inherit() {
        let weight = |css: &str| compute(css, &terminal_profile()).font_weight;

        assert_eq!(weight("div { font-weight: normal; }"), 400);
        assert_eq!(weight("div { font-weight: lighter; }"), 400);
        assert_eq!(weight("div { font-weight: bold; }"), 700);
        assert_eq!(weight("div { font-weight: bolder; }"), 700);

        // Numbers outside the axis clamp to its ends; a value that is not
        // a weight is ignored, per CSS.
        assert_eq!(weight("div { font-weight: 50; }"), 100);
        assert_eq!(weight("div { font-weight: 1000; }"), 900);
        assert_eq!(weight("div { font-weight: heavyish; }"), 400);

        // `font-weight` inherits, and a medium weight keeps the slant.
        let parent = compute(
            "div { font-style: italic; font-weight: 500; }",
            &terminal_profile(),
        );
        let sheet = parse_stylesheet("span { color: red; }");
        let child = compute_style(
            &el("span"),
            &sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );

        assert_eq!(child.font_weight, 500);
        assert_eq!(child.font_style, FontStyle::Italic);
    }

    #[test]
    fn design_points_compute_the_same_numbers_as_css_pixels() {
        let design = StyleProfile {
            scale: UnitScale::DESIGN_PT,
            ..terminal_profile()
        };
        let css = "div { font-size: 32px; padding: 4px 8px; margin: 1em; \
                   border-width: 2px; width: 50vw; letter-spacing: 0.5px; \
                   line-height: 1.5; }";

        // Reinterpreted, not converted: the whole computed style agrees.
        assert_eq!(compute(css, &design), compute(css, &terminal_profile()));
        assert_eq!(compute(css, &design).font_size, 32.0);
    }

    #[test]
    fn lengths_resolve_in_the_profiles_own_units() {
        let css = "div { padding: 12px; width: 50%; }";

        // 12px is 9pt but still 12 CSS pixels.
        assert_eq!(compute(css, &page_profile()).padding, Edges::uniform(9.0));
        assert_eq!(
            compute(css, &terminal_profile()).padding,
            Edges::uniform(12.0)
        );

        // Box percentages stay a dimension: the width is not known yet.
        assert_eq!(compute(css, &page_profile()).width, Dimension::Percent(0.5));
    }

    #[test]
    fn margin_shorthand_tracks_auto_edges() {
        let s = compute("div { margin: 4pt auto 8pt; }", &page_profile());

        assert_eq!(s.margin.top, 4.0);
        assert_eq!(s.margin.bottom, 8.0);
        assert_eq!(s.margin.left, 0.0);
        assert_eq!(s.margin_auto, (true, true));
    }

    #[test]
    fn border_shorthand_accepts_any_order() {
        let s = compute("div { border: 2px solid red; }", &page_profile());

        assert_eq!(s.border_width, Edges::uniform(1.5));
        assert_eq!(s.border_style, BorderStyle::Solid);
        assert_eq!(s.border_color, Some(Rgb8::new(255, 0, 0)));

        // A width with no style still gets one, so it draws.
        let width_only = compute("div { border-width: 3px; }", &terminal_profile());
        assert_eq!(width_only.border_style, BorderStyle::Solid);
    }

    #[test]
    fn row_gap_and_column_gap_are_two_numbers_and_the_shorthand_sets_both() {
        // One f32 served both properties, so `row-gap: 20px; column-gap: 8px` kept whichever came last and
        // every grid silently became a single number.
        let both = compute(
            "div { row-gap: 20px; column-gap: 8px; }",
            &terminal_profile(),
        );
        assert_eq!((both.row_gap, both.column_gap), (20.0, 8.0));

        let shorthand = compute("div { gap: 20px 8px; }", &terminal_profile());
        assert_eq!((shorthand.row_gap, shorthand.column_gap), (20.0, 8.0));

        let single = compute("div { gap: 12px; }", &terminal_profile());
        assert_eq!((single.row_gap, single.column_gap), (12.0, 12.0));

        // A longhand after the shorthand wins only its own axis.
        let mixed = compute(
            "div { gap: 20px 8px; column-gap: 4px; }",
            &terminal_profile(),
        );
        assert_eq!((mixed.row_gap, mixed.column_gap), (20.0, 4.0));
    }

    #[test]
    fn gap_shorthand_resolves_lengths_in_the_profiles_units() {
        let single = compute("div { gap: 8px; }", &page_profile());
        assert_eq!((single.row_gap, single.column_gap), (6.0, 6.0));

        let two = compute("div { gap: 8px 20px; }", &page_profile());
        assert_eq!((two.row_gap, two.column_gap), (6.0, 15.0));
    }

    #[test]
    fn space_evenly_is_not_space_around() {
        // Both keywords landed on SpaceAround, and the difference is the whole margin at each edge: around
        // halves it, evenly does not.
        let evenly = compute(
            "div { justify-content: space-evenly; }",
            &terminal_profile(),
        );
        assert_eq!(evenly.justify_content, JustifyContent::SpaceEvenly);

        let around = compute(
            "div { justify-content: space-around; }",
            &terminal_profile(),
        );
        assert_eq!(around.justify_content, JustifyContent::SpaceAround);
    }

    #[test]
    fn baseline_alignment_reaches_both_the_container_and_the_item() {
        let container = compute("div { align-items: baseline; }", &terminal_profile());
        assert_eq!(container.align_items, AlignItems::Baseline);

        let item = compute("div { align-self: baseline; }", &terminal_profile());
        assert_eq!(item.align_self, AlignSelf::Baseline);
        assert_eq!(
            item.align_self.resolve(AlignItems::Stretch),
            AlignItems::Baseline
        );
    }

    #[test]
    fn an_aspect_ratio_is_kept_as_a_ratio() {
        // mrk-css parses `16 / 9` into a ratio and the computed style had nowhere to put it.
        let ratio = compute("div { aspect-ratio: 16 / 9; }", &terminal_profile());
        assert_eq!(ratio.aspect_ratio, Some(16.0 / 9.0));

        let single = compute("div { aspect-ratio: 1.5; }", &terminal_profile());
        assert_eq!(single.aspect_ratio, Some(1.5));

        let none = compute("div { color: red; }", &terminal_profile());
        assert_eq!(none.aspect_ratio, None);
    }

    #[test]
    fn the_flex_shorthand_fills_in_what_it_leaves_out() {
        // `flex: 1 0 40px` used to leave the grow factor at zero: no arm existed for the shorthand at all.
        let three = compute("div { flex: 2 0 40px; }", &terminal_profile());
        assert_eq!((three.flex_grow, three.flex_shrink), (2.0, 0.0));
        assert_eq!(three.flex_basis, Dimension::Length(40.0));

        // One number is `grow 1 0`: the reading every sheet means by `flex: 1`.
        let one = compute("div { flex: 1; }", &terminal_profile());
        assert_eq!((one.flex_grow, one.flex_shrink), (1.0, 1.0));
        assert_eq!(one.flex_basis, Dimension::Length(0.0));

        // Two numbers are grow and shrink.
        let two = compute("div { flex: 3 2; }", &terminal_profile());
        assert_eq!((two.flex_grow, two.flex_shrink), (3.0, 2.0));
        assert_eq!(two.flex_basis, Dimension::Length(0.0));

        // A percentage in third position is a basis, not a shrink factor.
        let percent = compute("div { flex: 1 1 50%; }", &terminal_profile());
        assert_eq!(percent.flex_basis, Dimension::Percent(0.5));

        let none = compute("div { flex: none; }", &terminal_profile());
        assert_eq!((none.flex_grow, none.flex_shrink), (0.0, 0.0));
        assert_eq!(none.flex_basis, Dimension::Auto);
    }

    #[test]
    fn order_moves_an_item_without_moving_its_source() {
        let s = compute("div { order: -2; }", &terminal_profile());
        assert_eq!(s.order, -2);

        let untouched = compute("div { color: red; }", &terminal_profile());
        assert_eq!(untouched.order, 0);
    }

    #[test]
    fn a_computed_style_writes_itself_back_as_css() {
        // No Display impl existed, so a computed style could be inspected but never re-emitted: the round
        // trip could not even be stated as a test.
        assert_eq!(Dimension::Auto.to_string(), "auto");
        assert_eq!(Dimension::Length(52.0).to_string(), "52px");
        assert_eq!(Dimension::Length(52.5).to_string(), "52.5px");
        assert_eq!(Dimension::Percent(0.3).to_string(), "30%");

        assert_eq!(TrackSize::Auto.to_string(), "auto");
        assert_eq!(TrackSize::Percentage(0.3).to_string(), "30%");
        assert_eq!(TrackSize::Fr(1.0).to_string(), "1fr");
        assert_eq!(
            TrackSize::MinMax(
                Box::new(TrackSize::Length(0.0)),
                Box::new(TrackSize::Fr(2.0))
            )
            .to_string(),
            "minmax(0px, 2fr)"
        );

        assert_eq!(GridLine::Auto.to_string(), "auto");
        assert_eq!(GridLine::Line(-1).to_string(), "-1");
        assert_eq!(GridLine::Span(2).to_string(), "span 2");
    }

    #[test]
    fn flex_properties_take_their_keywords() {
        let s = compute(
            "div { display: flex; flex-direction: column-reverse; flex-wrap: wrap-reverse; \
             justify-content: space-around; align-items: end; gap: 6px; }",
            &terminal_profile(),
        );

        assert_eq!(s.display, Display::Flex);
        assert_eq!(s.flex_direction, FlexDirection::ColumnReverse);
        assert!(s.flex_wrap);
        assert_eq!(s.justify_content, JustifyContent::SpaceAround);
        assert_eq!(s.align_items, AlignItems::End);
        assert_eq!((s.row_gap, s.column_gap), (6.0, 6.0));
    }

    #[test]
    fn viewport_units_need_a_height_axis() {
        let node = el("div");
        let ctx = ElemCtx {
            viewport_width_px: 600.0,
            ..ElemCtx::default()
        };

        let sheet = parse_stylesheet("div { width: 50vw; height: 50vh; }");
        let page = compute_style(&node, &sheet, None, &ctx, &page_profile());
        assert_eq!(page.width, Dimension::Length(225.0)); // 50% of 600px in pt
        assert_eq!(page.height, Dimension::Length(318.15)); // 50vh of a 4:3 page

        // The terminal has no height axis: `vh` leaves the height alone.
        let sheet = parse_stylesheet("div { height: 50vh; }");
        let terminal = compute_style(&node, &sheet, None, &ctx, &terminal_profile());
        assert_eq!(terminal.height, Dimension::Auto);
    }

    #[test]
    fn content_parses_strings_and_counters() {
        assert_eq!(
            parse_content(&declared("div { content: \"Page \"; }", "content")),
            vec![ContentPart::Str("Page ".to_string())]
        );
        assert_eq!(
            parse_content(&declared("div { content: counter(page); }", "content")),
            vec![ContentPart::PageCounter]
        );
        assert!(parse_content(&declared("div { content: none; }", "content")).is_empty());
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

    #[test]
    fn grid_tracks_are_parsed_and_repeats_expanded() {
        let style = compute(
            "div { display: grid; \
                 grid-template-columns: repeat(2, 1fr) 200px; \
                 grid-template-rows: auto minmax(10px, 1fr); \
                 grid-auto-rows: 40px; \
                 grid-auto-flow: column dense; }",
            &terminal_profile(),
        );

        assert_eq!(style.display, Display::Grid);
        assert_eq!(
            style.grid_template_columns,
            vec![
                TrackSize::Fr(1.0),
                TrackSize::Fr(1.0),
                TrackSize::Length(200.0)
            ]
        );
        assert_eq!(
            style.grid_template_rows,
            vec![
                TrackSize::Auto,
                TrackSize::MinMax(
                    Box::new(TrackSize::Length(10.0)),
                    Box::new(TrackSize::Fr(1.0))
                )
            ]
        );
        assert_eq!(style.grid_auto_rows, TrackSize::Length(40.0));
        assert_eq!(style.grid_auto_flow, GridAutoFlow::ColumnDense);
    }

    #[test]
    fn grid_placement_reads_lines_and_spans() {
        let style = compute(
            "div { grid-column-start: 2; grid-column-end: span 3; \
                  grid-row-start: auto; grid-row-end: -1; }",
            &terminal_profile(),
        );

        assert_eq!(style.grid_column_start, GridLine::Line(2));
        assert_eq!(style.grid_column_end, GridLine::Span(3));
        assert_eq!(style.grid_row_start, GridLine::Auto);
        assert_eq!(style.grid_row_end, GridLine::Line(-1));
    }

    #[test]
    fn grid_distribution_maps_to_the_two_axes() {
        let style = compute(
            "div { align-content: space-evenly; justify-content: center; justify-items: end; }",
            &terminal_profile(),
        );

        assert_eq!(style.align_content, AlignContent::SpaceEvenly);
        assert_eq!(style.justify_content, JustifyContent::Center);
        assert_eq!(style.justify_items, AlignItems::End);
    }

    #[test]
    fn direction_inherits_but_bidi_does_not() {
        let sheet = parse_stylesheet("div { direction: rtl; unicode-bidi: isolate; }");
        let parent = compute_style(
            &el("div"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );

        let child_sheet = parse_stylesheet("div {}");
        let child = compute_style(
            &el("div"),
            &child_sheet,
            Some(&parent),
            &ElemCtx::default(),
            &terminal_profile(),
        );

        assert_eq!(parent.direction, Direction::Rtl);
        assert_eq!(parent.unicode_bidi, UnicodeBidi::Isolate);
        assert_eq!(child.direction, Direction::Rtl);
        assert_eq!(child.unicode_bidi, UnicodeBidi::Normal);
    }

    #[test]
    fn the_whole_font_family_list_is_kept() {
        let style = compute(
            "div { font-family: Inter, \"Helvetica Neue\", sans-serif; }",
            &terminal_profile(),
        );

        assert_eq!(style.font_family, "Inter");
        assert_eq!(
            style.font_family_list.first().map(String::as_str),
            Some("Inter")
        );
        assert!(
            style.font_family_list.iter().any(|f| f == "Helvetica Neue"),
            "{:?}",
            style.font_family_list
        );
    }

    #[test]
    fn an_ordered_list_item_gets_its_marker() {
        let ol = el("ol");
        let first = el("li");
        let ancestors = [&ol];
        let previous = [&first];
        let ctx = ElemCtx {
            ancestors: &ancestors,
            prev_elements: &previous,
            ..ElemCtx::default()
        };

        let sheet = parse_stylesheet("li {}");
        let second = compute_style(&el("li"), &sheet, None, &ctx, &terminal_profile());
        assert_eq!(second.list_style_marker.as_deref(), Some("2. "));

        // Outside an ordered list there is no marker to compute.
        let plain = compute_style(
            &el("li"),
            &sheet,
            None,
            &ElemCtx::default(),
            &terminal_profile(),
        );
        assert_eq!(plain.list_style_marker, None);
    }

    #[test]
    fn grid_shorthands_split_on_the_slash() {
        let style = compute(
            "div { grid-column: 1 / 3; grid-row: span 2 / 4; }",
            &terminal_profile(),
        );
        assert_eq!(style.grid_column_start, GridLine::Line(1));
        assert_eq!(style.grid_column_end, GridLine::Line(3));
        assert_eq!(style.grid_row_start, GridLine::Span(2));
        assert_eq!(style.grid_row_end, GridLine::Line(4));

        // A single value means one explicit line and an automatic end.
        let single = compute("div { grid-column: 2; }", &terminal_profile());
        assert_eq!(single.grid_column_start, GridLine::Line(2));
        assert_eq!(single.grid_column_end, GridLine::Auto);
    }

    #[test]
    fn nested_functions_inside_repeat_are_read_from_source_text() {
        // The parser flattens `repeat(3, minmax(0, 1fr))` into loose
        // arguments; the track list is rebuilt from the value's own text.
        let style = compute(
            "div { grid-template-columns: repeat(3, minmax(0, 1fr)); }",
            &terminal_profile(),
        );
        assert_eq!(
            style.grid_template_columns,
            vec![
                TrackSize::MinMax(
                    Box::new(TrackSize::Length(0.0)),
                    Box::new(TrackSize::Fr(1.0))
                );
                3
            ]
        );
    }
}
