//! Where the flyout goes. Pure math in physical pixels.

/// Distance between the flyout and the taskbar or screen edges, matching the
/// system's own flyouts. In logical pixels.
const MARGIN: f32 = 12.0;
/// How far the flyout travels while opening. In logical pixels.
const TRAVEL: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    fn center(self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }

    fn inset(self, by: i32) -> Self {
        Self {
            left: self.left + by,
            top: self.top + by,
            right: self.right - by,
            bottom: self.bottom - by,
        }
    }

    fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }
}

/// Screen edge the taskbar sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// The surroundings the flyout is placed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub edge: Edge,
    pub monitor: Rect,
    pub work: Rect,
    /// Set when the taskbar hides automatically: the area it covers when shown.
    pub hidden_taskbar: Option<Rect>,
    /// Tray icon, if its position is known.
    pub icon: Option<Rect>,
    pub scale: f32,
}

impl Anchor {
    /// The area the flyout may cover.
    fn area(&self) -> Rect {
        let mut area = self.work;
        if let Some(bar) = self.hidden_taskbar {
            // An auto-hidden taskbar is parked off-screen, so use its thickness.
            match self.edge {
                Edge::Bottom => area.bottom = area.bottom.min(self.monitor.bottom - bar.height()),
                Edge::Top => area.top = area.top.max(self.monitor.top + bar.height()),
                Edge::Left => area.left = area.left.max(self.monitor.left + bar.width()),
                Edge::Right => area.right = area.right.min(self.monitor.right - bar.width()),
            }
        }
        area.inset(self.px(MARGIN))
    }

    fn px(&self, logical: f32) -> i32 {
        (logical * self.scale).round() as i32
    }

    /// Tallest flyout that fits, in logical pixels.
    pub fn max_height(&self) -> f32 {
        self.area().height().max(0) as f32 / self.scale
    }

    /// Resting place of a flyout of the given logical size.
    pub fn place(&self, width: f32, height: f32) -> Rect {
        let area = self.area();
        let width = self.px(width).min(area.width());
        let height = self.px(height).min(area.height());
        let icon = self
            .icon
            .filter(|icon| icon.width() > 0 && icon.height() > 0)
            .map(Rect::center);

        // Centered on the icon along the taskbar, but never past the margins.
        // Without an icon position, the end of the taskbar is where the tray is.
        let along = |center: Option<i32>, size: i32, low: i32, high: i32| {
            center
                .map_or(high - size, |c| c - size / 2)
                .clamp(low, high - size)
        };
        let (left, top) = match self.edge {
            Edge::Bottom => (
                along(icon.map(|c| c.0), width, area.left, area.right),
                area.bottom - height,
            ),
            Edge::Top => (
                along(icon.map(|c| c.0), width, area.left, area.right),
                area.top,
            ),
            Edge::Left => (
                area.left,
                along(icon.map(|c| c.1), height, area.top, area.bottom),
            ),
            Edge::Right => (
                area.right - width,
                along(icon.map(|c| c.1), height, area.top, area.bottom),
            ),
        };
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    /// `rect` displaced toward the taskbar. `openness` 1 is the resting place,
    /// 0 the start of the opening motion.
    pub fn slide(&self, rect: Rect, openness: f32) -> Rect {
        let distance = (self.px(TRAVEL) as f32 * (1.0 - openness.clamp(0.0, 1.0))).round() as i32;
        match self.edge {
            Edge::Bottom => rect.offset(0, distance),
            Edge::Top => rect.offset(0, -distance),
            Edge::Left => rect.offset(-distance, 0),
            Edge::Right => rect.offset(distance, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const WIDTH: f32 = 372.0;
    const HEIGHT: f32 = 500.0;

    fn anchor(edge: Edge) -> Anchor {
        let work = match edge {
            Edge::Bottom => Rect {
                bottom: 1032,
                ..MONITOR
            },
            Edge::Top => Rect { top: 48, ..MONITOR },
            Edge::Left => Rect {
                left: 48,
                ..MONITOR
            },
            Edge::Right => Rect {
                right: 1872,
                ..MONITOR
            },
        };
        Anchor {
            edge,
            monitor: MONITOR,
            work,
            hidden_taskbar: None,
            icon: None,
            scale: 1.0,
        }
    }

    fn icon_at(x: i32, y: i32) -> Option<Rect> {
        Some(Rect {
            left: x - 8,
            top: y - 8,
            right: x + 8,
            bottom: y + 8,
        })
    }

    #[test]
    fn hugs_the_taskbar_edge_with_a_margin() {
        let bottom = anchor(Edge::Bottom).place(WIDTH, HEIGHT);
        assert_eq!((bottom.right, bottom.bottom), (1908, 1020));
        let top = anchor(Edge::Top).place(WIDTH, HEIGHT);
        assert_eq!((top.right, top.top), (1908, 60));
        let left = anchor(Edge::Left).place(WIDTH, HEIGHT);
        assert_eq!((left.left, left.bottom), (60, 1068));
        let right = anchor(Edge::Right).place(WIDTH, HEIGHT);
        assert_eq!((right.right, right.bottom), (1860, 1068));
    }

    #[test]
    fn centers_on_the_icon_when_there_is_room() {
        let rect = Anchor {
            icon: icon_at(1200, 1056),
            ..anchor(Edge::Bottom)
        }
        .place(WIDTH, HEIGHT);
        assert_eq!(rect.left, 1200 - 186);
        let rect = Anchor {
            icon: icon_at(24, 500),
            ..anchor(Edge::Left)
        }
        .place(WIDTH, HEIGHT);
        assert_eq!(rect.top, 250);
    }

    #[test]
    fn icon_near_the_corner_is_clamped_to_the_margin() {
        for x in [1900, 5000] {
            let rect = Anchor {
                icon: icon_at(x, 1056),
                ..anchor(Edge::Bottom)
            }
            .place(WIDTH, HEIGHT);
            assert_eq!(rect.right, 1908);
        }
        let rect = Anchor {
            icon: icon_at(10, 1056),
            ..anchor(Edge::Bottom)
        }
        .place(WIDTH, HEIGHT);
        assert_eq!(rect.left, 12);
    }

    #[test]
    fn an_empty_icon_rect_counts_as_unknown() {
        let empty = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let rect = Anchor {
            icon: Some(empty),
            ..anchor(Edge::Bottom)
        }
        .place(WIDTH, HEIGHT);
        assert_eq!(rect.right, 1908);
    }

    #[test]
    fn scales_with_dpi() {
        let rect = Anchor {
            scale: 1.5,
            ..anchor(Edge::Bottom)
        }
        .place(WIDTH, HEIGHT);
        assert_eq!((rect.width(), rect.height()), (558, 750));
        assert_eq!((rect.right, rect.bottom), (1920 - 18, 1032 - 18));
    }

    #[test]
    fn works_on_a_monitor_with_negative_coordinates() {
        let monitor = Rect {
            left: -1080,
            top: -270,
            right: 0,
            bottom: 1650,
        };
        let anchor = Anchor {
            monitor,
            work: Rect {
                bottom: 1602,
                ..monitor
            },
            icon: icon_at(-40, 1626),
            ..anchor(Edge::Bottom)
        };
        let rect = anchor.place(WIDTH, HEIGHT);
        assert_eq!((rect.right, rect.bottom), (-12, 1590));
    }

    #[test]
    fn never_exceeds_the_available_area() {
        let anchor = anchor(Edge::Bottom);
        assert_eq!(anchor.max_height(), 1008.0);
        let rect = anchor.place(5000.0, 5000.0);
        assert_eq!(
            rect,
            Rect {
                left: 12,
                top: 12,
                right: 1908,
                bottom: 1020
            }
        );
    }

    #[test]
    fn leaves_room_for_an_auto_hidden_taskbar() {
        let parked = Rect {
            left: 0,
            top: 1078,
            right: 1920,
            bottom: 1126,
        };
        let anchor = Anchor {
            work: MONITOR,
            hidden_taskbar: Some(parked),
            ..anchor(Edge::Bottom)
        };
        assert_eq!(anchor.place(WIDTH, HEIGHT).bottom, 1080 - 48 - 12);
    }

    #[test]
    fn slides_in_from_the_taskbar() {
        for (edge, dx, dy) in [
            (Edge::Bottom, 0, 28),
            (Edge::Top, 0, -28),
            (Edge::Left, -28, 0),
            (Edge::Right, 28, 0),
        ] {
            let anchor = anchor(edge);
            let rest = anchor.place(WIDTH, HEIGHT);
            assert_eq!(anchor.slide(rest, 1.0), rest);
            assert_eq!(anchor.slide(rest, 0.0), rest.offset(dx, dy));
        }
    }
}
