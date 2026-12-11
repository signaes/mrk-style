//! Shared property values: the enums every renderer folds into pixels,
//! cells, or `PdfOp`s.
//!
//! These are the keywords of the supported CSS subset, parsed once here
//! so that a page, a screen, and a terminal all read `display: flex` the
//! same way. How a keyword is *drawn* stays with the medium — a terminal
//! cannot dash a border, so it draws every non-`none` [`BorderStyle`] as
//! a solid box, while a page honours only `solid`.

/// How an element participates in layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// The element and its children generate no boxes.
    None,
    /// A block-level box, laid out in the block direction.
    Block,
    /// An inline box, flowing with the surrounding text.
    Inline,
    /// A flex container laying out its children along one axis.
    Flex,
    /// A grid container laying out its children into rows and columns.
    Grid,
}

/// How an element is placed in its containing block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    /// The element sits where the flow puts it.
    #[default]
    Static,
    /// The element sits where the flow puts it, offset by its own insets.
    Relative,
    /// The element is taken out of the flow and placed by its insets.
    Absolute,
    /// The element is placed by its insets against the viewport.
    Fixed,
    /// The element stays in the flow until it is scrolled past.
    Sticky,
}

impl Position {
    /// True when the element is placed by its own insets rather than by
    /// the flow.
    pub fn is_out_of_flow(self) -> bool {
        matches!(self, Position::Absolute | Position::Fixed)
    }

    /// True when the element is a containing block for its descendants.
    pub fn is_containing_block(self) -> bool {
        !matches!(self, Position::Static)
    }
}

/// Alignment of text along the inline axis.
///
/// `Start` and `End` are logical: which physical edge they mean depends on the
/// paragraph's `direction`. They are kept unresolved here so that
/// `text-align: left` and `text-align: start` stay different things — in an
/// RTL paragraph they are opposite edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// Toward the line start (left in LTR, right in RTL).
    #[default]
    Start,
    /// Toward the physical left edge.
    Left,
    /// Centered on the line.
    Center,
    /// Toward the physical right edge.
    Right,
    /// Toward the line end (right in LTR, left in RTL).
    End,
}

impl TextAlign {
    /// Resolve a logical alignment against a paragraph direction.
    ///
    /// Returns one of `Left`, `Center`, `Right` — the physical placements a
    /// layout engine can act on.
    pub fn resolve(self, direction: Direction) -> TextAlign {
        match (self, direction) {
            (TextAlign::Start, Direction::Ltr) | (TextAlign::End, Direction::Rtl) => {
                TextAlign::Left
            }
            (TextAlign::Start, Direction::Rtl) | (TextAlign::End, Direction::Ltr) => {
                TextAlign::Right
            }
            (other, _) => other,
        }
    }
}

/// Case transformation applied to an element's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransform {
    /// Text is rendered as authored.
    None,
    /// Every letter uppercased.
    Uppercase,
    /// Every letter lowercased.
    Lowercase,
    /// The first letter of each word capitalized.
    Capitalize,
}

/// Direction of a flex container's main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    /// Inline axis, start to end.
    Row,
    /// Inline axis, end to start.
    RowReverse,
    /// Block axis, top to bottom.
    Column,
    /// Block axis, bottom to top.
    ColumnReverse,
}

impl FlexDirection {
    /// Whether the main axis runs inline (left to right in a horizontal
    /// writing mode).
    pub fn is_row(&self) -> bool {
        matches!(self, FlexDirection::Row | FlexDirection::RowReverse)
    }

    /// Whether the main axis runs in the block direction.
    pub fn is_column(&self) -> bool {
        matches!(self, FlexDirection::Column | FlexDirection::ColumnReverse)
    }
}

/// Main-axis distribution of a flex container's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JustifyContent {
    /// Packed toward the start.
    Start,
    /// Centred.
    Center,
    /// Packed toward the end.
    End,
    /// First and last items flush, space distributed between.
    SpaceBetween,
    /// Equal space around every item.
    SpaceAround,
    /// Equal space between the items and the edges: the three kinds of space are the same size.
    ///
    /// Distinct from `SpaceAround`, which halves the edge spaces. Folding the two together made
    /// `justify-content: space-evenly` render as `space-around`, and the difference is the whole margin
    /// around the first and last item.
    SpaceEvenly,
}

/// Cross-axis alignment of a flex container's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignItems {
    /// Aligned to the cross-axis start.
    Start,
    /// Centred on the cross axis.
    Center,
    /// Aligned to the cross-axis end.
    End,
    /// Stretched to fill the cross axis.
    Stretch,
    /// Aligned so the items' first baselines agree.
    ///
    /// The one alignment a renderer cannot fake with a coordinate: it needs where the text's baseline falls
    /// inside each item, which is why it is stated here and answered by the target that knows the font.
    Baseline,
}

/// The interaction state of an element.
///
/// The cascade needs it to match the state pseudo-classes — `:hover`,
/// `:focus`, `:active` — which is how a UI says "this button looks
/// different while the pointer is on it".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementState {
    /// The pointer is over the element.
    pub hovered: bool,
    /// The element holds keyboard focus.
    pub focused: bool,
    /// A press is in progress on the element.
    pub active: bool,
}

impl ElementState {
    /// The state of an element that is in none of the states.
    pub const NONE: ElementState = ElementState {
        hovered: false,
        focused: false,
        active: false,
    };
}

/// The same choices as `align-items`, plus `auto` — which means "use the
/// container's".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignSelf {
    /// Use the container's `align-items`.
    #[default]
    Auto,
    /// Aligned to the cross-axis start.
    Start,
    /// Centred on the cross axis.
    Center,
    /// Aligned to the cross-axis end.
    End,
    /// Stretched to fill the cross axis.
    Stretch,
    /// Aligned so the item's first baseline agrees with its line's.
    Baseline,
}

impl AlignSelf {
    /// The alignment to use, given the container's `align-items`.
    pub fn resolve(self, container: AlignItems) -> AlignItems {
        match self {
            AlignSelf::Auto => container,
            AlignSelf::Start => AlignItems::Start,
            AlignSelf::Center => AlignItems::Center,
            AlignSelf::End => AlignItems::End,
            AlignSelf::Stretch => AlignItems::Stretch,
            AlignSelf::Baseline => AlignItems::Baseline,
        }
    }
}

/// Whether an element is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    /// The element is painted.
    #[default]
    Visible,
    /// The element is not painted, but it still takes up its space.
    Hidden,
}
impl Visibility {
    /// True when the element is painted.
    pub fn is_visible(self) -> bool {
        matches!(self, Visibility::Visible)
    }
}

/// One function of a `transform`, with its lengths in the medium's units.
///
/// A transform is a *list* of functions, applied left to right. The 3-D
/// functions are not here: a 2-D medium has no depth to project them
/// onto, so they are dropped rather than half-honoured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transform {
    /// `translate(x, y)`.
    Translate(f32, f32),
    /// `translateX(x)`.
    TranslateX(f32),
    /// `translateY(y)`.
    TranslateY(f32),
    /// `scale(x, y)`.
    Scale(f32, f32),
    /// `scaleX(x)`.
    ScaleX(f32),
    /// `scaleY(y)`.
    ScaleY(f32),
    /// `rotate(a)`, in degrees.
    Rotate(f32),
    /// `skew(x, y)`, in degrees.
    Skew(f32, f32),
    /// `skewX(x)`, in degrees.
    SkewX(f32),
    /// `skewY(y)`, in degrees.
    SkewY(f32),
}

impl Transform {
    /// Whether the function leaves the element where it is.
    ///
    /// A transform of `none` — or of nothing at all — is not a transform,
    /// and a medium that can skip the work should.
    pub fn is_identity(&self) -> bool {
        match self {
            Transform::Translate(x, y) => *x == 0.0 && *y == 0.0,
            Transform::TranslateX(x) => *x == 0.0,
            Transform::TranslateY(y) => *y == 0.0,
            Transform::Scale(x, y) => *x == 1.0 && *y == 1.0,
            Transform::ScaleX(x) => *x == 1.0,
            Transform::ScaleY(y) => *y == 1.0,
            Transform::Rotate(a) => *a == 0.0,
            Transform::Skew(x, y) => *x == 0.0 && *y == 0.0,
            Transform::SkewX(x) => *x == 0.0,
            Transform::SkewY(y) => *y == 0.0,
        }
    }
}

/// Border line style.
///
/// A terminal has no dashes, so it collapses every drawn style to a solid
/// box (`!= BorderStyle::None`); a page draws `solid` and leaves the rest
/// as no border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    /// No border is drawn, whatever its width.
    None,
    /// A continuous line.
    Solid,
    /// A dashed line.
    Dashed,
    /// A dotted line.
    Dotted,
    /// Two parallel lines.
    Double,
    /// A sunken pair of lines.
    Groove,
    /// A raised pair of lines.
    Ridge,
}

impl BorderStyle {
    /// Parse a `border-style` keyword. `None` means the keyword was not
    /// recognised and the current style should stand (an invalid value
    /// is ignored, per CSS).
    pub fn from_keyword(kw: &str) -> Option<BorderStyle> {
        Some(match kw {
            "none" | "hidden" => BorderStyle::None,
            "solid" => BorderStyle::Solid,
            "dashed" => BorderStyle::Dashed,
            "dotted" => BorderStyle::Dotted,
            "double" => BorderStyle::Double,
            "groove" => BorderStyle::Groove,
            "ridge" => BorderStyle::Ridge,
            _ => return None,
        })
    }

    /// Whether a border of this style is drawn at all.
    pub fn draws(&self) -> bool {
        *self != BorderStyle::None
    }
}

/// How a replaced element is fitted into its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectFit {
    /// Fills the box, distorting the aspect ratio.
    Fill,
    /// Fills the box, cropping to preserve the aspect ratio.
    Cover,
    /// Fits entirely inside the box, letterboxed.
    Contain,
    /// Rendered at its intrinsic size.
    None,
}

/// A forced or automatic break between boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Break {
    /// The renderer decides.
    #[default]
    Auto,
    /// Break before this box (page media).
    Page,
    /// Break before this box, odd page preferred (page media).
    Left,
    /// Break before this box, even page preferred (page media).
    Right,
}

/// How white space in the source is treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteSpace {
    /// Collapse runs of white space, wrap to fit the line.
    Normal,
    /// Preserve white space exactly, never wrap.
    Pre,
    /// Collapse white space, never wrap.
    NoWrap,
}

/// A resolved box size: one of the keyword, a length in the profile's
/// units, or a percentage of the parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dimension {
    /// The size the content and layout rules produce.
    Auto,
    /// A length in the medium's own units (points, CSS pixels).
    Length(f32),
    /// A fraction of the parent's size (`0.5` = 50%).
    Percent(f32),
}

impl Dimension {
    /// The length, when this is an absolute `Dimension::Length`.
    pub fn length(&self) -> Option<f32> {
        match *self {
            Dimension::Length(v) => Some(v),
            _ => None,
        }
    }

    /// Whether this is `auto`.
    pub fn is_auto(&self) -> bool {
        matches!(self, Dimension::Auto)
    }
}

/// Style variant of a font face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontStyle {
    /// Roman.
    #[default]
    Normal,
    /// Heavy strokes.
    Bold,
    /// Slanted strokes.
    Italic,
    /// Slanted and heavy.
    BoldItalic,
}

impl FontStyle {
    /// Whether this variant renders with heavy strokes.
    pub fn is_bold(&self) -> bool {
        matches!(self, FontStyle::Bold | FontStyle::BoldItalic)
    }

    /// Whether this variant renders slanted.
    pub fn is_italic(&self) -> bool {
        matches!(self, FontStyle::Italic | FontStyle::BoldItalic)
    }

    /// Return this variant with the bold axis set or cleared, keeping the
    /// italic axis — the way `font-weight` and `font-style` each modify
    /// only their own axis.
    pub fn with_bold(self, bold: bool) -> FontStyle {
        match (self, bold) {
            (FontStyle::Normal, true) => FontStyle::Bold,
            (FontStyle::Italic, true) => FontStyle::BoldItalic,
            (FontStyle::Bold, false) => FontStyle::Normal,
            (FontStyle::BoldItalic, false) => FontStyle::Italic,
            (s, _) => s,
        }
    }

    /// Return this variant with the italic axis set or cleared, keeping
    /// the bold axis.
    pub fn with_italic(self, italic: bool) -> FontStyle {
        match (self, italic) {
            (FontStyle::Normal, true) => FontStyle::Italic,
            (FontStyle::Bold, true) => FontStyle::BoldItalic,
            (FontStyle::Italic, false) => FontStyle::Normal,
            (FontStyle::BoldItalic, false) => FontStyle::Bold,
            (s, _) => s,
        }
    }
}

/// Inline-base direction of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Left-to-right (Latin, Greek, Cyrillic, CJK, etc.).
    #[default]
    Ltr,
    /// Right-to-left (Arabic, Hebrew, Syriac, etc.).
    Rtl,
}

impl Direction {
    /// True when text and inline layout run right-to-left.
    pub fn is_rtl(self) -> bool {
        matches!(self, Direction::Rtl)
    }
}

/// `unicode-bidi` override level for an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnicodeBidi {
    /// Normal bidirectional resolution.
    #[default]
    Normal,
    /// Treat the element as a single directional run.
    Embed,
    /// Create an isolated directional run.
    Isolate,
    /// Override directional properties inside the element.
    BidiOverride,
    /// Resolve direction using plaintext heuristics.
    Plaintext,
}

/// A single grid track size: fixed length, flexible fraction, content-based,
/// or a minmax combination.
#[derive(Debug, Clone, PartialEq)]
pub enum TrackSize {
    /// `auto` — sized by content (max of max-content contributions).
    Auto,
    /// `<length>` already resolved to the medium's units.
    Length(f32),
    /// `<percentage>` as a fraction of the containing block's inline size.
    ///
    /// Kept as a fraction rather than a length because the box that resolves it is not known while a style
    /// is computed: a percentage track against the parent's font size is wrong by whatever the two differ
    /// by, and `30%` was becoming 4.8 at 16px.
    Percentage(f32),
    /// `<flex>` — fraction of leftover space after non-flex tracks.
    Fr(f32),
    /// `minmax(min, max)`.
    MinMax(Box<TrackSize>, Box<TrackSize>),
}

/// A grid line reference: a line index or a span, without named areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridLine {
    /// No explicit line (`auto` placement).
    #[default]
    Auto,
    /// 1-based line index; negative values count from the end.
    Line(i32),
    /// `span <n>` — occupy N tracks.
    Span(usize),
}

/// Automatic placement direction for grid items without explicit placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GridAutoFlow {
    /// Fill rows first, then columns.
    #[default]
    Row,
    /// Fill columns first, then rows.
    Column,
    /// Also pack items densely (MVP treats dense like sparse).
    RowDense,
    /// Fill columns first, then rows, packing densely (MVP: like sparse).
    ColumnDense,
}

/// Distribution of grid tracks inside the container's content box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignContent {
    /// Pack tracks at the start of the container.
    #[default]
    Start,
    /// Pack tracks at the end of the container.
    End,
    /// Center tracks.
    Center,
    /// Distribute free space between tracks.
    SpaceBetween,
    /// Distribute free space around tracks.
    SpaceAround,
    /// Distribute free space evenly.
    SpaceEvenly,
    /// Stretch tracks to fill the container.
    Stretch,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_helpers_keep_the_other_axis() {
        assert_eq!(FontStyle::Italic.with_bold(true), FontStyle::BoldItalic);
        assert_eq!(FontStyle::BoldItalic.with_bold(false), FontStyle::Italic);
        assert_eq!(FontStyle::Bold.with_italic(false), FontStyle::Bold);
        assert_eq!(FontStyle::Normal.with_italic(true), FontStyle::Italic);

        assert!(FontStyle::BoldItalic.is_bold() && FontStyle::BoldItalic.is_italic());
        assert!(!FontStyle::Normal.is_bold() && !FontStyle::Normal.is_italic());
    }

    #[test]
    fn border_styles_parse_and_report_drawing() {
        assert_eq!(BorderStyle::from_keyword("solid"), Some(BorderStyle::Solid));
        assert_eq!(BorderStyle::from_keyword("none"), Some(BorderStyle::None));
        assert_eq!(BorderStyle::from_keyword("bogus"), None);

        assert!(BorderStyle::Dashed.draws());
        assert!(!BorderStyle::None.draws());
    }

    #[test]
    fn flex_direction_axes() {
        assert!(FlexDirection::Row.is_row() && FlexDirection::RowReverse.is_row());
        assert!(FlexDirection::Column.is_column() && FlexDirection::ColumnReverse.is_column());
        assert!(!FlexDirection::ColumnReverse.is_row());
    }
}
