//! Which edge of the window the pointer reaches for, so the hidden notch, Helm and floating trail
//! come back (AUDIT-28, Q-07). The hidden bars have no strip over the page: this goes by position.
//!
//! Looking 20 times a second is enough for a pointer that rests on the edge. It is not for one that
//! only touches it, or that flies past it out of a window that isn't at the edge of the screen. So
//! a moving pointer near an edge is looked at more often, and one that was on its way out counts.

use engine_cef::Pointer;

/// How far in from the edge still counts as the edge.
const DEPTH: f32 = 8.0;
/// Linux: a desktop panel may lie over the top of our window by up to this much, and the pointer is
/// never seen there. KDE's floating panels take the mouse 16 pixels further down than the room they
/// reserve (Q-38).
const COVERED: f32 = if cfg!(target_os = "linux") { 22.0 } else { 0.0 };
/// A pointer that went under such a panel has this long to come down on to the bar.
const COVERED_HOLD_MS: i64 = 4000;
/// How often to look: at a pointer that rests or is elsewhere, and at one that moves.
const SLOW_MS: i64 = 50;
const FAST_MS: i64 = 12;
/// After flying out over an edge, its bar stays this long for the pointer to come back to it.
const HOLD_MS: i64 = 1000;
/// Under XWayland a pointer that left seems to stop dead. A mouse may also say nothing for a look or
/// two while it moves, so only this long without news counts as stopped.
const STILL_MS: i64 = 36;
/// How soon it would have been at the edge when it seemed to stop dead on its way there.
const FROZEN_MS: i64 = 30;
/// It is looked at often until it has been still for this long, and then not before it moves again
/// where the desktop tells us (`CefEngine::when_pointer_moves`).
const SETTLE_MS: i64 = 150;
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
    /// How it moved up to `last`, in pixels a millisecond. Zero once it was judged to have stopped.
    speed: (f32, f32),
    /// Since it was last seen somewhere else.
    still_ms: i64,
    held: &'static str,
    hold_ms: i64,
    /// The highest the pointer was ever seen at the notch, for the window at this place and size:
    /// what is above may lie under a panel.
    highest: Option<((f32, f32, f32), f32)>,
}

impl Edges {
    /// The zone for this look, `elapsed` milliseconds after the one before, and when to look again.
    /// Zones: "top" (the notch), "bottom" (the Helm, wherever it is), "left" (the trail), "page"
    /// and "".
    pub fn look(&mut self, pointer: Option<Pointer>, elapsed: i64) -> (&'static str, i64) {
        let Some(p) = pointer else {
            self.last = None;
            self.speed = (0.0, 0.0);
            self.held = "";
            return ("", SLOW_MS);
        };
        let place = (p.window_top, p.width, p.height);
        let known = self.highest.filter(|(at, _)| *at == place);
        let mut highest = known.map_or(COVERED, |(_, y)| y);
        if p.over && p.y >= 0.0 && self.at_notch(p.x, p.width) {
            highest = highest.min(p.y);
        }
        self.highest = Some((place, highest));
        // Never on Windows: there it is 0 at most.
        let hold = if highest > DEPTH && highest != COVERED {
            COVERED_HOLD_MS
        } else {
            HOLD_MS
        };
        let from = self.last;
        self.last = p.over.then_some((p.x, p.y));
        let moved = from.is_some_and(|(x, y)| (p.x - x).abs() + (p.y - y).abs() > 1.0);
        // How long the way from the place before took. One that had stopped set off after the last
        // look: with its rest counted in, a quick flick seemed too slow to get to the edge (Q-72).
        let still = self.still_ms + elapsed;
        let took = if self.still_ms < STILL_MS {
            still
        } else {
            elapsed
        }
        .max(1);
        self.still_ms = if moved { 0 } else { still.max(1) };
        match from {
            Some((x, y)) if moved => {
                self.speed = ((p.x - x) / took as f32, (p.y - y) / took as f32);
                self.held = if p.over {
                    ""
                } else {
                    self.crossed((x, y), self.speed, took + AHEAD_MS, &p)
                };
                self.hold_ms = hold;
            }
            // XWayland says nothing when the pointer leaves for the desktop or a Wayland program:
            // it seems to stop dead where it was last seen. A hand slows down first.
            Some(at)
                if cfg!(target_os = "linux")
                    && self.speed != (0.0, 0.0)
                    && (self.still_ms >= STILL_MS || !p.over) =>
            {
                self.held = self.crossed(at, self.speed, FROZEN_MS, &p);
                self.hold_ms = hold;
                self.speed = (0.0, 0.0);
            }
            _ if !self.held.is_empty() => {
                self.hold_ms -= elapsed;
                if self.hold_ms <= 0 {
                    self.held = "";
                }
            }
            _ => {}
        }
        let next = if p.over && from.is_some() && self.still_ms < SETTLE_MS {
            FAST_MS
        } else {
            SLOW_MS
        };
        if !p.over {
            return (self.held, next);
        }
        let zone = match self.edge(p.x, p.y, p.width, p.height, DEPTH) {
            // It stopped where nothing above was ever seen: most likely it went on under a panel.
            // After a while it is somewhere else, and the bar no longer waits.
            "" if p.y > DEPTH
                && p.y <= highest + 2.0
                && self.still_ms < COVERED_HOLD_MS
                && !self.edge(p.x, 0.0, p.width, p.height, 0.0).is_empty() =>
            {
                return (self.edge(p.x, 0.0, p.width, p.height, 0.0), next);
            }
            "" if !self.held.is_empty() => self.held,
            "" if p.on_page => "page",
            zone => zone,
        };
        (zone, next)
    }

    /// The pointer has been still for a while and no bar waits for it to come back: nothing changes
    /// until it moves.
    pub fn resting(&self) -> bool {
        self.held.is_empty()
            && self.still_ms >= SETTLE_MS
            && (self.still_ms >= COVERED_HOLD_MS
                || self
                    .last
                    .is_none_or(|(_, y)| y <= DEPTH || y > COVERED + 2.0))
    }

    /// It moves again after a rest: watch it closely, however small its first step is.
    pub fn moves_again(&mut self) {
        self.still_ms = 0;
    }

    fn at_notch(&self, x: f32, w: f32) -> bool {
        x >= w - (self.notch_width + 20.0).max(260.0)
    }

    fn edge(&self, x: f32, y: f32, w: f32, h: f32, depth: f32) -> &'static str {
        let (from, to) = self.helm.span();
        let helm = x >= w * from && x <= w * to;
        if y <= depth && self.at_notch(x, w) {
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
        // The top edge may be where a panel begins.
        let top = self.highest.map_or(0.0, |(_, y)| y);
        let (w, h, y) = (p.width, p.height - top, y - top);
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
        let at = |t: f32| {
            let (x, y) = (x + vx * t, y + vy * t);
            self.edge(x.clamp(0.0, w), y.clamp(0.0, h), w, h, 1.0)
        };
        // Beside a bar where it crossed, but on its way along the edge to it.
        match at(first) {
            "" => at(ms as f32),
            zone => zone,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks just when the next look is due.
    #[derive(Default)]
    struct Watch {
        edges: Edges,
        due: i64,
    }

    impl Watch {
        fn step(&mut self, pointer: Option<Pointer>) -> (&'static str, i64) {
            let seen = self.edges.look(pointer, self.due.max(FAST_MS));
            self.due = seen.1;
            seen
        }
    }

    fn at(x: f32, y: f32) -> Option<Pointer> {
        Some(Pointer {
            x,
            y,
            width: 1000.0,
            height: 700.0,
            window_top: 44.0,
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
        let mut e = Watch::default();
        assert_eq!(e.step(at(950.0, 3.0)).0, "top");
        assert_eq!(e.step(at(500.0, 3.0)).0, "page");
        assert_eq!(e.step(at(500.0, 695.0)).0, "bottom");
        assert_eq!(e.step(at(100.0, 695.0)).0, "page");
        assert_eq!(e.step(at(2.0, 300.0)).0, "left");
        // A pill made wide by pinned extensions, up to its left end.
        e.edges.notch_width = 400.0;
        assert_eq!(e.step(at(610.0, 3.0)).0, "top");
    }

    #[test]
    fn flying_out_over_an_edge_counts() {
        let mut e = Watch::default();
        e.step(at(940.0, 300.0));
        assert_eq!(e.step(at(945.0, 120.0)), ("page", FAST_MS));
        assert_eq!(e.step(gone(950.0, -80.0)).0, "top");
        assert_eq!(
            e.step(gone(950.0, -80.0)).0,
            "top",
            "it waits for it to come back"
        );
        for _ in 0..25 {
            e.step(gone(950.0, -80.0));
        }
        assert_eq!(e.step(gone(950.0, -80.0)).0, "", "but not for ever");
        // In one jump, seen only before it.
        e.step(at(900.0, 300.0));
        assert_eq!(e.step(gone(960.0, -200.0)).0, "top");
        // XWayland: last seen a little before the edge.
        e.step(at(940.0, 300.0));
        assert_eq!(e.step(gone(945.0, 60.0)).0, "top");
        // The same at the bottom; and to the side brings nothing.
        e.step(at(500.0, 600.0));
        assert_eq!(e.step(gone(500.0, 790.0)).0, "bottom");
        e.step(at(900.0, 300.0));
        assert_eq!(e.step(gone(1080.0, 300.0)).0, "");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_pointer_that_freezes_on_its_way_out_counts() {
        let mut e = Watch::default();
        e.step(at(900.0, 200.0));
        e.step(at(920.0, 78.0));
        e.step(at(930.0, 36.0));
        assert_eq!(e.step(at(930.0, 36.0)).0, "page", "not yet: it may go on");
        e.step(at(930.0, 36.0));
        assert_eq!(e.step(at(930.0, 36.0)).0, "top");
        assert_eq!(e.step(at(930.0, 36.0)).0, "top");
        for _ in 0..35 {
            e.step(at(930.0, 36.0));
        }
        assert_eq!(e.step(at(930.0, 36.0)).0, "page");
        // A hand that slows down and stops there stays on the page.
        for y in [200.0, 120.0, 70.0, 48.0, 40.0, 37.0, 36.0] {
            e.step(at(930.0, y));
        }
        assert_eq!(e.step(at(930.0, 36.0)).0, "page");
    }

    /// Seen on a screen with a panel above the browser: a mouse that says something every 17 ms was
    /// taken for one that had stopped, and then looked at too seldom (24 Dec 2026).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_mouse_that_reports_seldom_counts_too() {
        let mut e = Watch::default();
        let mouse = [(640.0, 210.0), (720.0, 150.0), (800.0, 85.0), (880.0, 34.0)];
        e.step(at(560.0, 270.0));
        e.step(at(600.0, 240.0));
        for ms in (0..160).step_by(FAST_MS as usize) {
            let seen = e.step(at(mouse[(ms / 17).min(3)].0, mouse[(ms / 17).min(3)].1));
            assert_eq!(seen.1, FAST_MS, "looked at often until it is really still");
            assert_eq!(
                seen.0,
                if ms < 96 { "page" } else { "top" },
                "after {ms} ms"
            );
        }
        // Over the top edge just beside the pill, on its way to it.
        let mut e = Watch::default();
        e.step(at(560.0, 60.0));
        e.step(at(680.0, 30.0));
        e.step(at(715.0, 12.0));
        assert_eq!(e.step(gone(735.0, 0.0)).0, "top");
    }

    /// KDE's floating panel takes the mouse for 16 pixels more than it reserves: the browser under it
    /// never sees the pointer there (owner report, 24 Dec 2026).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_panel_over_the_top_of_the_window() {
        let mut e = Watch::default();
        let slowly = |e: &mut Watch, to: f32| {
            let mut y = 60.0;
            while y > to {
                y -= 1.0;
                e.step(at(930.0, y));
            }
            e.step(at(930.0, to)).0
        };
        assert_eq!(slowly(&mut e, 40.0), "page", "a button of the page");
        assert_eq!(slowly(&mut e, 16.0), "top");
        for _ in 0..40 {
            assert_eq!(e.step(at(930.0, 16.0)).0, "top", "time to come down");
        }
        for _ in 0..60 {
            e.step(at(930.0, 16.0));
        }
        assert_eq!(e.step(at(930.0, 16.0)).0, "page", "but not for ever");
        assert!(e.edges.resting());
        assert_eq!(slowly(&mut e, 20.0), "page", "it knows where the panel is");
        // Elsewhere on the top edge there is nothing to bring.
        e.step(at(400.0, 40.0));
        assert_eq!(e.step(at(400.0, 16.0)).0, "page");
        // Seen right at the top: nothing lies over it.
        assert_eq!(e.step(at(930.0, 1.0)).0, "top");
        assert_eq!(slowly(&mut e, 16.0), "page");
        // The window went somewhere else.
        let moved = |y| {
            at(930.0, y).map(|p| Pointer {
                window_top: 0.0,
                ..p
            })
        };
        e.step(moved(40.0));
        assert_eq!(e.step(moved(16.0)).0, "top");
    }

    #[test]
    fn it_rests_only_when_nothing_can_change() {
        let mut e = Watch::default();
        e.step(at(500.0, 300.0));
        e.step(at(520.0, 300.0));
        assert!(!e.edges.resting());
        for _ in 0..40 {
            e.step(at(520.0, 300.0));
        }
        assert!(e.edges.resting());
        e.edges.moves_again();
        assert!(!e.edges.resting());
        assert_eq!(e.step(at(520.0, 300.0)).1, FAST_MS, "looked at closely");
        // A bar that waits for the pointer goes away by the clock.
        e.step(at(900.0, 300.0));
        assert_eq!(e.step(gone(960.0, -200.0)).0, "top");
        while e.step(gone(960.0, -200.0)).0 == "top" {
            assert!(!e.edges.resting());
        }
    }

    /// Q-72: after a rest the whole way can lie between two looks.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_flick_after_a_rest_counts() {
        for rest in [200, 500, 900, 3000] {
            let mut e = Edges::default();
            e.look(at(400.0, 300.0), SLOW_MS);
            for _ in 0..rest / SLOW_MS {
                e.look(at(400.0, 300.0), SLOW_MS);
            }
            assert_eq!(e.look(at(800.0, 40.0), SLOW_MS).0, "page");
            let seen = (0..4).any(|_| e.look(at(800.0, 40.0), FAST_MS).0 == "top");
            assert!(seen, "after {rest} ms");
        }
    }

    #[test]
    fn a_window_coming_up_over_ours_does_not_count() {
        let mut e = Watch::default();
        e.step(at(950.0, 30.0));
        assert_eq!(e.step(gone(950.0, 30.0)).0, "");
        assert_eq!(e.step(gone(950.0, 1.0)).0, "", "nor moving on that window");
        // Moving, but away from the edge.
        e.step(at(950.0, 30.0));
        assert_eq!(e.step(gone(900.0, 90.0)).0, "");
        assert_eq!(e.step(None).0, "");
    }

    #[test]
    fn the_helm_brings_itself_back_where_it_is() {
        let mut e = Watch::default();
        e.edges.helm = HelmAt::from_setting("Top left");
        assert_eq!(e.step(at(200.0, 2.0)).0, "bottom");
        assert_eq!(e.step(at(950.0, 2.0)).0, "top");
        assert_eq!(e.step(at(200.0, 698.0)).0, "page");
        e.edges.helm = HelmAt::from_setting("Bottom right");
        assert_eq!(e.step(at(900.0, 698.0)).0, "bottom");
        assert_eq!(e.step(at(200.0, 698.0)).0, "page");
        assert_eq!(HelmAt::from_setting("nonsense"), HelmAt::Bottom);
    }
}
