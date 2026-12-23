//! Which edge of the window the pointer reaches for, so the hidden notch, Helm and floating trail
//! come back (AUDIT-28, Q-07). The hidden bars have no strip over the page: this goes by position.
//!
//! Looking 20 times a second is enough for a pointer that rests on the edge. It is not for one that
//! only touches it, or that flies past it out of a window that isn't at the edge of the screen. So
//! a moving pointer near an edge is looked at more often, and one that was on its way out counts.

use engine_cef::Pointer;

/// How far in from the edge still counts as the edge.
const DEPTH: f32 = 8.0;
/// How often to look: at a pointer that rests or is elsewhere, and at one that moves.
const SLOW_MS: i64 = 50;
const FAST_MS: i64 = 12;
/// After flying out over an edge, its bar stays this long for the pointer to come back to it.
const HOLD_MS: i64 = 1000;
/// How soon it would have been at the edge when it seemed to stop dead on its way there.
const FROZEN_MS: i64 = 14;
/// Under XWayland the last position seen is from before it left, up to about this long ago.
const AHEAD_MS: i64 = 30;

/// Where the Helm is (the setting `helmPosition`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum HelmAt {
    #[default]
    Bottom,
    BottomLeft,
    BottomRight,
    Top,
    TopLeft,
}

impl HelmAt {
    pub fn from_setting(name: &str) -> Self {
        match name {
            "Bottom left" => Self::BottomLeft,
            "Bottom right" => Self::BottomRight,
            "Top" => Self::Top,
            "Top left" => Self::TopLeft,
            _ => Self::Bottom,
        }
    }

    fn on_top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft)
    }

    /// The part of the edge (in shares of the width) that brings it back.
    fn span(self) -> (f32, f32) {
        match self {
            Self::Bottom | Self::Top => (0.25, 0.75),
            Self::BottomLeft | Self::TopLeft => (0.0, 0.5),
            Self::BottomRight => (0.5, 1.0),
        }
    }
}

#[derive(Default)]
pub struct Edges {
    pub helm: HelmAt,
    /// How wide the notch is now (more pinned extensions make it wider).
    pub notch_width: f32,
    last: Option<(f32, f32)>,
    /// How it moved up to `last`, in pixels a millisecond.
    speed: (f32, f32),
    held: &'static str,
    hold_ms: i64,
    delay: i64,
}

impl Edges {
    /// The zone for this look, and when to look again. Zones: "top" (the notch), "bottom" (the
    /// Helm, wherever it is), "left" (the trail), "page" and "".
    pub fn look(&mut self, pointer: Option<Pointer>) -> (&'static str, i64) {
        let elapsed = if self.delay > 0 { self.delay } else { SLOW_MS };
        let Some(p) = pointer else {
            self.last = None;
            self.held = "";
            self.delay = SLOW_MS;
            return ("", self.delay);
        };
        let from = self.last;
        self.last = p.over.then_some((p.x, p.y));
        let moved = from.is_some_and(|(x, y)| (p.x - x).abs() + (p.y - y).abs() > 1.0);
        let speed = std::mem::take(&mut self.speed);
        match from {
            Some((x, y)) if moved => {
                self.speed = ((p.x - x) / elapsed as f32, (p.y - y) / elapsed as f32);
                self.held = if p.over {
                    ""
                } else {
                    self.crossed((x, y), self.speed, elapsed + AHEAD_MS, &p)
                };
                self.hold_ms = HOLD_MS;
            }
            // XWayland says nothing when the pointer leaves for the desktop or a Wayland program:
            // it seems to stop dead where it was last seen. A hand slows down first.
            Some(at) if cfg!(target_os = "linux") && speed != (0.0, 0.0) => {
                self.held = self.crossed(at, speed, FROZEN_MS, &p);
                self.hold_ms = HOLD_MS;
            }
            _ if !self.held.is_empty() => {
                self.hold_ms -= elapsed;
                if self.hold_ms <= 0 {
                    self.held = "";
                }
            }
            _ => {}
        }
        self.delay = if moved && p.over { FAST_MS } else { SLOW_MS };
        if !p.over {
            return (self.held, self.delay);
        }
        let zone = match self.edge(p.x, p.y, p.width, p.height, DEPTH) {
            "" if !self.held.is_empty() => self.held,
            "" if p.on_page => "page",
            zone => zone,
        };
        (zone, self.delay)
    }

    fn edge(&self, x: f32, y: f32, w: f32, h: f32, depth: f32) -> &'static str {
        let (from, to) = self.helm.span();
        let helm = x >= w * from && x <= w * to;
        if y <= depth && x >= w - (self.notch_width + 20.0).max(260.0) {
            "top"
        } else if helm
            && if self.helm.on_top() {
                y <= depth
            } else {
                y >= h - depth
            }
        {
            "bottom"
        } else if x <= depth {
            "left"
        } else {
            ""
        }
    }

    /// Over which edge of `p`'s window the pointer went, seen at (`x`, `y`) with this speed, if it
    /// got to one within `ms`. One that rested went nowhere: another window came up over ours.
    fn crossed(
        &self,
        (x, y): (f32, f32),
        (vx, vy): (f32, f32),
        ms: i64,
        p: &Pointer,
    ) -> &'static str {
        let (w, h) = (p.width, p.height);
        if vx.abs() + vy.abs() < 0.1 {
            return "";
        }
        // The first edge on its way.
        let time = |distance: f32, speed: f32| {
            if speed > 0.0 {
                (distance / speed).max(0.0)
            } else {
                f32::MAX
            }
        };
        let first = time(y, -vy)
            .min(time(h - y, vy))
            .min(time(x, -vx))
            .min(time(w - x, vx));
        if first > ms as f32 {
            return "";
        }
        self.edge(
            (x + vx * first).clamp(0.0, w),
            (y + vy * first).clamp(0.0, h),
            w,
            h,
            1.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Option<Pointer> {
        Some(Pointer {
            x,
            y,
            width: 1000.0,
            height: 700.0,
            on_page: true,
            over: true,
        })
    }

    /// Over something that isn't ours, at this place.
    fn gone(x: f32, y: f32) -> Option<Pointer> {
        at(x, y).map(|p| Pointer {
            on_page: false,
            over: false,
            ..p
        })
    }

    #[test]
    fn resting_on_an_edge() {
        let mut e = Edges::default();
        assert_eq!(e.look(at(950.0, 3.0)).0, "top");
        assert_eq!(e.look(at(500.0, 3.0)).0, "page");
        assert_eq!(e.look(at(500.0, 695.0)).0, "bottom");
        assert_eq!(e.look(at(100.0, 695.0)).0, "page");
        assert_eq!(e.look(at(2.0, 300.0)).0, "left");
        // A pill made wide by pinned extensions, up to its left end.
        e.notch_width = 400.0;
        assert_eq!(e.look(at(610.0, 3.0)).0, "top");
    }

    #[test]
    fn flying_out_over_an_edge_counts() {
        let mut e = Edges::default();
        e.look(at(940.0, 300.0));
        assert_eq!(e.look(at(945.0, 120.0)), ("page", FAST_MS));
        assert_eq!(e.look(gone(950.0, -80.0)).0, "top");
        assert_eq!(
            e.look(gone(950.0, -80.0)).0,
            "top",
            "it waits for it to come back"
        );
        for _ in 0..25 {
            e.look(gone(950.0, -80.0));
        }
        assert_eq!(e.look(gone(950.0, -80.0)).0, "", "but not for ever");
        // In one jump, seen only before it.
        e.look(at(900.0, 300.0));
        assert_eq!(e.look(gone(960.0, -200.0)).0, "top");
        // XWayland: last seen a little before the edge.
        e.look(at(940.0, 300.0));
        assert_eq!(e.look(gone(945.0, 60.0)).0, "top");
        // The same at the bottom; and to the side brings nothing.
        e.look(at(500.0, 600.0));
        assert_eq!(e.look(gone(500.0, 790.0)).0, "bottom");
        e.look(at(900.0, 300.0));
        assert_eq!(e.look(gone(1080.0, 300.0)).0, "");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_pointer_that_freezes_on_its_way_out_counts() {
        let mut e = Edges::default();
        e.look(at(900.0, 200.0));
        e.look(at(920.0, 78.0));
        e.look(at(930.0, 36.0));
        assert_eq!(e.look(at(930.0, 36.0)).0, "top");
        assert_eq!(e.look(at(930.0, 36.0)).0, "top");
        for _ in 0..25 {
            e.look(at(930.0, 36.0));
        }
        assert_eq!(e.look(at(930.0, 36.0)).0, "page");
        // A hand that slows down and stops there stays on the page.
        for y in [200.0, 120.0, 70.0, 48.0, 40.0, 37.0, 36.0] {
            e.look(at(930.0, y));
        }
        assert_eq!(e.look(at(930.0, 36.0)).0, "page");
    }

    #[test]
    fn a_window_coming_up_over_ours_does_not_count() {
        let mut e = Edges::default();
        e.look(at(950.0, 30.0));
        assert_eq!(e.look(gone(950.0, 30.0)).0, "");
        assert_eq!(e.look(gone(950.0, 1.0)).0, "", "nor moving on that window");
        // Moving, but away from the edge.
        e.look(at(950.0, 30.0));
        assert_eq!(e.look(gone(900.0, 90.0)).0, "");
        assert_eq!(e.look(None).0, "");
    }

    #[test]
    fn the_helm_brings_itself_back_where_it_is() {
        let mut e = Edges {
            helm: HelmAt::from_setting("Top left"),
            ..Edges::default()
        };
        assert_eq!(e.look(at(200.0, 2.0)).0, "bottom");
        assert_eq!(e.look(at(950.0, 2.0)).0, "top");
        assert_eq!(e.look(at(200.0, 698.0)).0, "page");
        e.helm = HelmAt::from_setting("Bottom right");
        assert_eq!(e.look(at(900.0, 698.0)).0, "bottom");
        assert_eq!(e.look(at(200.0, 698.0)).0, "page");
        assert_eq!(HelmAt::from_setting("nonsense"), HelmAt::Bottom);
    }
}
