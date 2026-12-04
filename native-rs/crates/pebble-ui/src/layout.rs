// Flexbox layout (taffy), with text leaves measured by DirectWrite: the toolkit's answer to CSS's display: flex.
// A view builds a tree of boxes each frame it changes, lays it out, then draws from the computed rectangles.
use crate::gfx::{Font, Gfx};
pub use taffy::prelude::*;
use taffy::{LayoutInput, LayoutOutput};

/// What a leaf holds: text measures itself; anything else has the size its style gives.
pub enum Leaf {
    Text(String, Font),
}

pub struct Tree {
    pub taffy: TaffyTree<Leaf>,
}

/// A rectangle in app px, relative to the tree's root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

impl Default for Tree {
    fn default() -> Self { Tree { taffy: TaffyTree::new() } }
}

impl Tree {
    pub fn text(&mut self, s: &str, font: Font, style: Style) -> NodeId {
        self.taffy.new_leaf_with_context(style, Leaf::Text(s.into(), font)).expect("taffy leaf")
    }
    pub fn node(&mut self, style: Style, children: &[NodeId]) -> NodeId {
        self.taffy.new_with_children(style, children).expect("taffy node")
    }

    /// Lays the tree out in `width` app px (height grows to fit). Give the root a definite width (as pages have) when
    /// its children should fill it: a root without one shrinks to fit its content, like CSS's fit-content.
    pub fn compute(&mut self, gfx: &Gfx, root: NodeId, width: f32) {
        let space = Size { width: AvailableSpace::Definite(width), height: AvailableSpace::MaxContent };
        let _ = self.taffy.compute_layout_with_measure(root, space, |input: LayoutInput, _id, leaf, _style| {
            let known = input.known_dimensions;
            let Some(Leaf::Text(s, font)) = leaf else {
                // an empty box (a spacer): the size the flex algorithm gave it
                return LayoutOutput::from_outer_size(Size { width: known.width.unwrap_or(0.0), height: known.height.unwrap_or(0.0) });
            };
            let max_w = input.known_dimensions.width.unwrap_or(match input.available_space.width {
                AvailableSpace::Definite(w) => w,
                AvailableSpace::MinContent => 0.0, // as narrow as its longest word
                AvailableSpace::MaxContent => f32::INFINITY,
            });
            let Ok(t) = gfx.text(s, font, max_w) else { return LayoutOutput::from_outer_size(Size::ZERO) };
            let width = input.known_dimensions.width.unwrap_or(if font.wrap { t.width } else { t.width.min(max_w) });
            LayoutOutput::from_outer_size(Size { width, height: input.known_dimensions.height.unwrap_or(t.height) })
        });
    }

    /// Where a node ended up, relative to the root.
    pub fn frame(&self, mut id: NodeId) -> Frame {
        let l = self.taffy.layout(id).expect("laid out");
        let (w, h) = (l.size.width, l.size.height);
        let (mut x, mut y) = (0.0, 0.0);
        loop {
            let l = self.taffy.layout(id).expect("laid out");
            x += l.location.x;
            y += l.location.y;
            match self.taffy.parent(id) { Some(p) => id = p, None => break }
        }
        Frame { x, y, w, h }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_and_a_wrapped_paragraph() {
        let gfx = Gfx::new().unwrap();
        let mut t = Tree::default();
        let font = Font::new("Segoe UI", 13.0);
        let title = t.text("Agents", font.clone().semibold(), Style::default());
        let spacer = t.node(Style { flex_grow: 1.0, ..Default::default() }, &[]);
        let clock = t.text("14:05", font.clone(), Style::default());
        let row = t.node(Style { flex_direction: FlexDirection::Row, align_items: AlignItems::CENTER, ..Default::default() }, &[title, spacer, clock]);
        let words = "fix the cart total when a coupon is used, and keep the old total in the receipt so refunds still add up";
        let para = t.text(words, font.clone().wrapped(), Style::default());
        let root = t.node(Style {
            flex_direction: FlexDirection::Column, size: Size { width: length(300.0), height: auto() }, padding: Rect { left: length(18.0), right: length(18.0), top: length(10.0), bottom: length(10.0) },
            gap: Size { width: length(0.0), height: length(8.0) }, ..Default::default()
        }, &[row, para]);
        t.compute(&gfx, root, 300.0);

        let (r, c, p, all) = (t.frame(row), t.frame(clock), t.frame(para), t.frame(root));
        assert_eq!((r.x, r.y, r.w), (18.0, 10.0, 264.0));
        assert!((c.x + c.w - 282.0).abs() < 0.6, "the clock sits at the right edge: {c:?}");
        assert!(t.frame(title).w > 30.0 && t.frame(title).w < 60.0);
        assert!(p.w <= 264.0 && p.h > 2.0 * r.h, "the paragraph wraps onto several lines: {p:?}");
        assert!((all.h - (10.0 + r.h + 8.0 + p.h + 10.0)).abs() < 1.0);
    }
}
