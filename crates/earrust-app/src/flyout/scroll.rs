//! Arithmetic of scrolled content. Positions count from the top of the content.

use std::ops::Range;

use gpui::{Pixels, px};

/// Space above and below the scroll indicator.
const INSET: Pixels = px(4.0);
const MIN_LENGTH: Pixels = px(24.0);

/// Position and length of a scroll indicator, if the content overflows.
pub fn indicator(visible: Pixels, content: Pixels, scrolled: Pixels) -> Option<(Pixels, Pixels)> {
    if visible <= px(0.0) || content <= visible + px(1.0) {
        return None;
    }
    let track = visible - INSET * 2.0;
    let length = (track * (visible / content)).max(MIN_LENGTH);
    let progress = (scrolled / (content - visible)).clamp(0.0, 1.0);
    Some((INSET + (track - length) * progress, length))
}

/// How far to scroll so that `target` is visible with `margin` around it,
/// moving as little as possible.
pub fn reveal(
    target: Range<Pixels>,
    margin: Pixels,
    visible: Pixels,
    content: Pixels,
    scrolled: Pixels,
) -> Pixels {
    let lowest = target.start - margin;
    let highest = target.end + margin - visible;
    let end = (content - visible).max(px(0.0));
    // The top wins if there is not enough room for all of it.
    scrolled.max(highest).min(lowest).clamp(px(0.0), end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_overflowing_content_has_an_indicator() {
        assert_eq!(indicator(px(0.0), px(500.0), px(0.0)), None);
        assert_eq!(indicator(px(300.0), px(300.5), px(0.0)), None);
        let (top, length) = indicator(px(300.0), px(600.0), px(0.0)).expect("overflows");
        assert_eq!((top, length), (px(4.0), px(146.0)));
        let (top, length) = indicator(px(300.0), px(600.0), px(300.0)).expect("overflows");
        assert_eq!(top + length, px(296.0));
    }

    #[test]
    fn a_hidden_target_is_brought_to_the_nearer_edge() {
        let scroll = |target, scrolled| reveal(target, px(8.0), px(200.0), px(600.0), scrolled);
        assert_eq!(scroll(px(300.0)..px(350.0), px(0.0)), px(158.0));
        assert_eq!(scroll(px(300.0)..px(350.0), px(400.0)), px(292.0));
        // Already in view.
        assert_eq!(scroll(px(300.0)..px(350.0), px(200.0)), px(200.0));
    }

    #[test]
    fn nothing_scrolls_past_the_ends() {
        let scroll = |target, scrolled| reveal(target, px(8.0), px(200.0), px(600.0), scrolled);
        assert_eq!(scroll(px(1.0)..px(50.0), px(300.0)), px(0.0));
        assert_eq!(scroll(px(560.0)..px(599.0), px(0.0)), px(400.0));
        // Everything fits.
        assert_eq!(
            reveal(px(10.0)..px(50.0), px(8.0), px(700.0), px(600.0), px(0.0)),
            px(0.0)
        );
    }

    #[test]
    fn a_target_too_big_for_the_view_starts_at_its_top() {
        assert_eq!(
            reveal(px(100.0)..px(200.0), px(8.0), px(60.0), px(600.0), px(0.0)),
            px(92.0)
        );
    }
}
