//! The visible shape of a page window on Linux, where X11 wants it as a list of rectangles
//! (Windows builds the same shape with GDI regions, see `update_page_window_region`).

/// A rectangle cut out of a page window, in window pixels. It may stick out of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Radius of the corners: top left, top right, bottom left, bottom right.
    pub radius: [f32; 4],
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
fn inset(r: f32, from_edge: f32) -> f32 {
    if r <= 0.0 || from_edge >= r {
        return 0.0;
    }
    let d = r - from_edge;
    r - (r * r - d * d).max(0.0).sqrt()
}

/// The pixels `[start, end)` of row `y` that `cut` removes.
fn span(cut: &Cut, y: i32) -> Option<(i32, i32)> {
    let mid = y as f32 + 0.5;
    if mid < cut.top || mid >= cut.bottom {
        return None;
    }
    let (from_top, from_bottom) = (mid - cut.top, cut.bottom - mid);
    let [tl, tr, bl, br] = cut.radius;
    let left = cut.left + inset(tl, from_top).max(inset(bl, from_bottom));
    let right = cut.right - inset(tr, from_top).max(inset(br, from_bottom));
    let (start, end) = ((left - 0.5).ceil() as i32, (right - 0.5).floor() as i32 + 1);
    (end > start).then_some((start, end))
}

/// The window's visible part: `width` x `height` with its left corners rounded by `corner`
/// (DESIGN.md §4: 16 0 0 16), minus every cut. Rows with the same spans are joined, so the result
/// is ordered top to bottom and left to right ("YXBanded").
pub fn visible(width: i32, height: i32, corner: f32, cuts: &[Cut]) -> Vec<Band> {
    let mut out: Vec<Band> = Vec::new();
    let mut previous: Vec<(i32, i32)> = Vec::new();
    let mut band_start = 0; // index in `out` of the band that the next row may extend
    for y in 0..height {
        let mid = y as f32 + 0.5;
        let from_edge = mid.min(height as f32 - mid);
        let left = ((inset(corner, from_edge) - 0.5).ceil() as i32).max(0);
        let mut row = vec![(left, width)];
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

    fn cut(left: f32, top: f32, right: f32, bottom: f32, r: f32) -> Cut {
        Cut {
            left,
            top,
            right,
            bottom,
            radius: [r; 4],
        }
    }

    #[test]
    fn a_plain_window_is_one_rectangle() {
        assert_eq!(
            visible(300, 200, 0.0, &[]),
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
        let s = visible(300, 200, 16.0, &[]);
        assert!(!covered(&s, 0, 0) && !covered(&s, 0, 199));
        assert!(covered(&s, 0, 100) && covered(&s, 16, 0) && covered(&s, 16, 199));
        assert!(covered(&s, 299, 0) && covered(&s, 299, 199));
    }

    #[test]
    fn a_hole_is_cut_with_rounded_corners_and_nothing_else_changes() {
        let s = visible(300, 200, 0.0, &[cut(100.0, 50.0, 200.0, 150.0, 20.0)]);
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
        };
        let s = visible(300, 200, 0.0, &[notch]);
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
        let s = visible(300, 200, 0.0, &cuts);
        assert!(!covered(&s, 0, 0) && !covered(&s, 70, 70));
        assert!(covered(&s, 60, 0) && covered(&s, 0, 60) && covered(&s, 80, 70));
        assert!(
            s.iter()
                .all(|b| b.x >= 0 && b.x + b.width <= 300 && b.y + b.height <= 200)
        );
        assert!(visible(300, 200, 0.0, &[cut(-1.0, -1.0, 301.0, 201.0, 0.0)]).is_empty());
        assert!(visible(0, 0, 16.0, &[]).is_empty());
    }

    #[test]
    fn bands_are_ordered_as_x11_requires() {
        let s = visible(
            300,
            200,
            16.0,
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
        let bands = visible(100, 60, 0.0, &[cut(60.0, 0.0, 100.0, 10.0, 0.0)]);
        let inner = inside(&bands, 0, 4, 96, 56);
        assert!(covered(&inner, 0, 4) && covered(&inner, 95, 55));
        for (x, y) in [(96, 30), (30, 3), (30, 56), (70, 5)] {
            assert!(!covered(&inner, x, y), "({x}, {y})");
        }
        assert!(inner.iter().all(|b| b.width > 0 && b.height > 0));
        assert_eq!(inside(&bands, 0, 0, 100, 60), bands);
    }
}
