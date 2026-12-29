//! The visible shape of a page window, as a list of rectangles: X11 and GDI regions both take one.
//! A window's shape is all or nothing per pixel, so its curves have steps. A smooth cut leaves the
//! pixels a curve runs through to the page, and [`pieces`] says how much of our colour to draw on
//! each of them there (`corners.rs`).

/// A rectangle cut out of a page window, in window pixels. It may stick out of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Radius of the corners: top left, top right, bottom left, bottom right.
    pub radius: [f32; 4],
    /// What our side of the edge looks like (0xRRGGBB), if its corners are to be smooth.
    pub colour: Option<u32>,
}

/// Curves smaller than this have no steps worth smoothing (the 2 px guide lines).
const SMALLEST: f32 = 2.0;

/// The rounded left corners of the page itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub radius: f32,
    pub colour: Option<u32>,
}

/// One rounded corner to draw on the page: the square `[x, x + size)` by `[y, y + size)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub radius: f32,
    /// Which corner of its box this is: right rather than left, bottom rather than top.
    pub right: bool,
    pub bottom: bool,
    /// Our colour is outside the curve (the page's own corners), not inside it (a hole).
    pub outside: bool,
    pub colour: u32,
}

impl Piece {
    /// How much of the pixel in column `i`, row `j` of the square is ours, 0 to 1.
    pub fn coverage(&self, i: i32, j: i32) -> f32 {
        let across = if self.right { i } else { self.size - 1 - i };
        let down = if self.bottom { j } else { self.size - 1 - j };
        // From the curve's centre; the square may be a part of a pixel wider than the radius.
        let slack = self.size as f32 - self.radius;
        let at = |n: i32| (n as f32 + 0.5 - slack).max(0.0);
        let inside = (self.radius + 0.5 - at(across).hypot(at(down))).clamp(0.0, 1.0);
        if self.outside { 1.0 - inside } else { inside }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// How far a rounded corner of radius `r` pulls the edge in, `from_edge` pixels below (or above)
/// the straight top (or bottom) edge.
/// `grown` moves the curve out (or, negative, in) without moving its centre.
fn inset(r: f32, from_edge: f32, grown: f32) -> f32 {
    if r <= 0.0 || from_edge >= r {
        return 0.0;
    }
    let (d, reach) = (r - from_edge, r + grown);
    (r - (reach * reach - d * d).max(0.0).sqrt()).max(0.0)
}

/// The pixels `[start, end)` of row `y` that `cut` removes.
fn span(cut: &Cut, y: i32) -> Option<(i32, i32)> {
    let mid = y as f32 + 0.5;
    if mid < cut.top || mid >= cut.bottom {
        return None;
    }
    let (from_top, from_bottom) = (mid - cut.top, cut.bottom - mid);
    let [tl, tr, bl, br] = cut.radius;
    // A smooth corner removes only the pixels that are wholly ours.
    let pull = |r: f32, from_edge: f32| {
        let smooth = cut.colour.is_some() && r >= SMALLEST;
        inset(r, from_edge, if smooth { -0.5 } else { 0.0 })
    };
    let left = cut.left + pull(tl, from_top).max(pull(bl, from_bottom));
    let right = cut.right - pull(tr, from_top).max(pull(br, from_bottom));
    let (start, end) = ((left - 0.5).ceil() as i32, (right - 0.5).floor() as i32 + 1);
    (end > start).then_some((start, end))
}

/// The window's visible part: `width` x `height` with its left corners rounded by `corner`
/// (DESIGN.md §4: 16 0 0 16), minus every cut. Rows with the same spans are joined, so the result
/// is ordered top to bottom and left to right ("YXBanded").
pub fn visible(width: i32, height: i32, corner: Corner, cuts: &[Cut]) -> Vec<Band> {
    let grown = if corner.colour.is_some() { 0.5 } else { 0.0 };
    let mut out: Vec<Band> = Vec::new();
    let mut previous: Vec<(i32, i32)> = Vec::new();
    let mut band_start = 0; // index in `out` of the band that the next row may extend
    for y in 0..height {
        let mid = y as f32 + 0.5;
        let from_edge = mid.min(height as f32 - mid);
        let left = ((inset(corner.radius, from_edge, grown) - 0.5).ceil() as i32).max(0);
        let mut row = vec![(left, width)];
        // A page narrower than its corners has rows with nothing in them.
        row.retain(|(a, b)| b > a);
        for cut in cuts {
            let Some((from, to)) = span(cut, y) else {
                continue;
            };
            row = row
                .into_iter()
                .flat_map(|(a, b)| [(a, b.min(from)), (a.max(to), b)])
                .filter(|(a, b)| b > a)
                .collect();
        }
        if y > 0 && row == previous {
            for band in &mut out[band_start..] {
                band.height += 1;
            }
        } else {
            band_start = out.len();
            out.extend(row.iter().map(|&(a, b)| Band {
                x: a,
                y,
                width: b - a,
                height: 1,
            }));
            previous = row;
        }
    }
    out
}

/// The corners to draw on the page so that the curves of [`visible`] look smooth.
pub fn pieces(width: i32, height: i32, corner: Corner, cuts: &[Cut]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut add = |x: f32, y: f32, radius: f32, right: bool, bottom: bool, colour, outside| {
        let size = radius.ceil() as i32;
        if size > width.min(height) {
            return;
        }
        let x = x as i32 - if right { size } else { 0 };
        let y = y as i32 - if bottom { size } else { 0 };
        let fits = x >= 0 && y >= 0 && x + size <= width && y + size <= height;
        if let Some(colour) = colour
            && radius >= SMALLEST
            && fits
        {
            out.push(Piece {
                x,
                y,
                size,
                radius,
                right,
                bottom,
                outside,
                colour,
            });
        }
    };
    let (r, colour) = (corner.radius, corner.colour);
    add(0.0, 0.0, r, false, false, colour, true);
    add(0.0, height as f32, r, false, true, colour, true);
    for cut in cuts {
        let [tl, tr, bl, br] = cut.radius;
        add(cut.left, cut.top, tl, false, false, cut.colour, false);
        add(cut.right, cut.top, tr, true, false, cut.colour, false);
        add(cut.left, cut.bottom, bl, false, true, cut.colour, false);
        add(cut.right, cut.bottom, br, true, true, cut.colour, false);
    }
    out
}

/// The parts of `bands` inside the rectangle from (`left`, `top`) to (`right`, `bottom`).
pub fn inside(bands: &[Band], left: i32, top: i32, right: i32, bottom: i32) -> Vec<Band> {
    bands
        .iter()
        .filter_map(|b| {
            let (x, y) = (b.x.max(left), b.y.max(top));
            let width = (b.x + b.width).min(right) - x;
            let height = (b.y + b.height).min(bottom) - y;
            (width > 0 && height > 0).then_some(Band {
                x,
                y,
                width,
                height,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(bands: &[Band], x: i32, y: i32) -> bool {
        bands
            .iter()
            .any(|b| x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height)
    }

    fn steps(radius: f32) -> Corner {
        Corner {
            radius,
            colour: None,
        }
    }

    fn cut(left: f32, top: f32, right: f32, bottom: f32, r: f32) -> Cut {
        Cut {
            left,
            top,
            right,
            bottom,
            radius: [r; 4],
            colour: None,
        }
    }

    #[test]
    fn a_plain_window_is_one_rectangle() {
        assert_eq!(
            visible(300, 200, steps(0.0), &[]),
            vec![Band {
                x: 0,
                y: 0,
                width: 300,
                height: 200
            }]
        );
    }

    #[test]
    fn only_the_left_corners_are_rounded() {
        let s = visible(300, 200, steps(16.0), &[]);
        assert!(!covered(&s, 0, 0) && !covered(&s, 0, 199));
        assert!(covered(&s, 0, 100) && covered(&s, 16, 0) && covered(&s, 16, 199));
        assert!(covered(&s, 299, 0) && covered(&s, 299, 199));
    }

    #[test]
    fn a_hole_is_cut_with_rounded_corners_and_nothing_else_changes() {
        let s = visible(
            300,
            200,
            steps(0.0),
            &[cut(100.0, 50.0, 200.0, 150.0, 20.0)],
        );
        assert!(!covered(&s, 150, 100) && !covered(&s, 100, 100) && !covered(&s, 199, 100));
        assert!(covered(&s, 99, 100) && covered(&s, 200, 100) && covered(&s, 150, 49));
        assert!(
            covered(&s, 150, 150) && covered(&s, 100, 50),
            "the hole's corner stays"
        );
    }

    #[test]
    fn the_notch_rounds_only_its_bottom_left_corner() {
        let notch = Cut {
            left: 76.0,
            top: 0.0,
            right: 300.0,
            bottom: 34.0,
            radius: [0.0, 0.0, 14.0, 0.0],
            colour: None,
        };
        let s = visible(300, 200, steps(0.0), &[notch]);
        assert!(!covered(&s, 76, 0) && !covered(&s, 299, 0) && !covered(&s, 299, 33));
        assert!(covered(&s, 76, 33), "bottom left is rounded");
        assert!(covered(&s, 75, 0) && covered(&s, 299, 34));
    }

    #[test]
    fn cuts_outside_the_window_or_overlapping_are_harmless() {
        let cuts = [
            cut(-50.0, -50.0, 60.0, 60.0, 0.0),
            cut(40.0, 40.0, 80.0, 80.0, 0.0),
            cut(400.0, 0.0, 500.0, 100.0, 0.0),
            cut(10.0, 500.0, 20.0, 600.0, 0.0),
        ];
        let s = visible(300, 200, steps(0.0), &cuts);
        assert!(!covered(&s, 0, 0) && !covered(&s, 70, 70));
        assert!(covered(&s, 60, 0) && covered(&s, 0, 60) && covered(&s, 80, 70));
        assert!(
            s.iter()
                .all(|b| b.x >= 0 && b.x + b.width <= 300 && b.y + b.height <= 200)
        );
        assert!(visible(300, 200, steps(0.0), &[cut(-1.0, -1.0, 301.0, 201.0, 0.0)]).is_empty());
        assert!(visible(0, 0, steps(16.0), &[]).is_empty());
    }

    #[test]
    fn a_page_smaller_than_its_corners_has_no_rectangle_without_a_size() {
        for (width, height) in [
            (1, 1),
            (1, 900),
            (9, 40),
            (900, 1),
            (0, 50),
            (50, 0),
            (-5, 40),
        ] {
            for cuts in [vec![], vec![cut(-300.0, 0.0, -76.0, 34.0, 14.0)]] {
                let bands = visible(width, height, steps(16.0), &cuts);
                assert!(
                    bands.iter().all(|b| b.width > 0 && b.height > 0),
                    "{width}x{height}: {bands:?}"
                );
            }
        }
    }

    #[test]
    fn a_corner_larger_than_the_page_is_not_drawn() {
        for radius in [201.0, 1e9, f32::INFINITY, f32::NAN] {
            let hole = Cut {
                colour: Some(1),
                ..cut(5.0, 5.0, 60.0, 90.0, radius)
            };
            let page = Corner {
                radius,
                colour: Some(1),
            };
            assert_eq!(pieces(300, 200, page, &[hole]), [], "{radius}");
        }
    }

    #[test]
    fn bands_are_ordered_as_x11_requires() {
        let s = visible(
            300,
            200,
            steps(16.0),
            &[
                cut(50.0, 20.0, 90.0, 80.0, 8.0),
                cut(120.0, 40.0, 160.0, 90.0, 0.0),
            ],
        );
        for pair in s.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let same_band = a.y == b.y && a.height == b.height && a.x + a.width <= b.x;
            assert!(same_band || b.y >= a.y + a.height, "{a:?} then {b:?}");
        }
    }

    #[test]
    fn edges_can_be_left_to_the_window_underneath() {
        let bands = visible(100, 60, steps(0.0), &[cut(60.0, 0.0, 100.0, 10.0, 0.0)]);
        let inner = inside(&bands, 0, 4, 96, 56);
        assert!(covered(&inner, 0, 4) && covered(&inner, 95, 55));
        for (x, y) in [(96, 30), (30, 3), (30, 56), (70, 5)] {
            assert!(!covered(&inner, x, y), "({x}, {y})");
        }
        assert!(inner.iter().all(|b| b.width > 0 && b.height > 0));
        assert_eq!(inside(&bands, 0, 0, 100, 60), bands);
    }

    #[test]
    fn a_smooth_edge_has_every_pixel_either_cut_or_drawn() {
        for r in [2.0_f32, 14.0, 26.0, 32.5] {
            let hole = Cut {
                colour: Some(0x13161a),
                ..cut(100.0, 50.0, 220.0, 150.0, r)
            };
            let page = Corner {
                radius: r,
                colour: Some(0),
            };
            let bands = visible(300, 200, page, &[hole]);
            let pieces = pieces(300, 200, page, &[hole]);
            assert_eq!(pieces.len(), 6);
            let mut partly = 0;
            for p in &pieces {
                for (i, j) in (0..p.size).flat_map(|i| (0..p.size).map(move |j| (i, j))) {
                    let (shown, ours) = (covered(&bands, p.x + i, p.y + j), p.coverage(i, j));
                    // What is cut away is wholly ours, and what is wholly ours is cut away: the
                    // drawing never has to stand in for the window underneath.
                    assert_eq!(!shown, ours > 0.999, "r {r}: {p:?} at {i},{j}: {ours}");
                    partly += (ours > 0.001 && ours < 0.999) as i32;
                }
            }
            assert!(partly > 0);
        }
    }

    #[test]
    fn corners_that_stick_out_or_have_no_colour_are_not_drawn() {
        let hole = Cut {
            colour: Some(1),
            ..cut(-5.0, 50.0, 60.0, 90.0, 10.0)
        };
        let found = pieces(
            300,
            200,
            steps(16.0),
            &[hole, cut(100.0, 50.0, 160.0, 90.0, 10.0)],
        );
        assert!(
            found.len() == 2 && found.iter().all(|p| p.right),
            "{found:?}"
        );
    }
}
