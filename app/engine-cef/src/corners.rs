//! Smooth rounded corners between a page's window and ours (Q-52). A window's shape has whole pixels
//! only, so the pixels a curve runs through stay with the page, and small see-through views inside
//! the page's own window draw our share of them: Chromium blends those with the page, live.

use crate::shape::Piece;
use cef::*;
use engine_api::ViewId;
use std::cell::RefCell;
use std::collections::HashMap;

struct Slot {
    overlay: OverlayController,
    button: LabelButton,
    look: Option<Look>,
    rect: Rect,
    shown: bool,
}

/// All that a corner's picture depends on.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    piece: Piece,
    width: i32,
    height: i32,
    scale: f32,
}

thread_local! {
    static SLOTS: RefCell<HashMap<ViewId, Vec<Slot>>> = RefCell::default();
}

wrap_button_delegate! {
    struct CornerPicture {}
    impl ViewDelegate {}
    impl ButtonDelegate {}
}

/// Views have whole units for a place, pictures whole pixels: the smallest number of units that is
/// a whole number of pixels too (4 at 125%).
fn grid(scale: f32) -> i32 {
    (1..=20)
        .find(|&n| {
            let px = n as f32 * scale;
            (px - px.round()).abs() < 0.01
        })
        .unwrap_or(1)
}

/// The view's place in units, in a window of `size` units, and the same corner measured from the
/// view's own top left pixel.
fn placed(piece: &Piece, scale: f32, size: (i32, i32)) -> (Rect, Look) {
    let step = grid(scale);
    let down = |px: i32| (px as f32 / scale / step as f32 + 0.001).floor() as i32 * step;
    let up = |px: i32| (px as f32 / scale / step as f32 - 0.001).ceil() as i32 * step;
    let px = |unit: i32| (unit as f32 * scale).round() as i32;
    let (x, y) = (down(piece.x), down(piece.y));
    // CEF cuts off what sticks out of the window, and would then centre the picture in the rest.
    let right = up(piece.x + piece.size).min(size.0);
    let bottom = up(piece.y + piece.size).min(size.1);
    let rect = Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    };
    let look = Look {
        piece: Piece {
            x: piece.x - px(x),
            y: piece.y - px(y),
            ..*piece
        },
        width: px(right) - px(x),
        height: px(bottom) - px(y),
        scale,
    };
    (rect, look)
}

/// The picture: our colour, as opaque on each pixel as our share of it (BGRA, premultiplied).
fn pixels(look: &Look) -> Vec<u8> {
    let p = &look.piece;
    let mut out = Vec::with_capacity((look.width * look.height * 4) as usize);
    for (y, x) in (0..look.height).flat_map(|y| (0..look.width).map(move |x| (y, x))) {
        let (i, j) = (x - p.x, y - p.y);
        let within = (0..p.size).contains(&i) && (0..p.size).contains(&j);
        let share = if within { p.coverage(i, j) } else { 0.0 };
        let part = |shift: u32| (((p.colour >> shift) & 0xff) as f32 * share).round() as u8;
        out.extend([part(0), part(8), part(16), (share * 255.0).round() as u8]);
    }
    out
}

fn new_slot(window: &Window) -> Option<Slot> {
    let text = CefString::from("");
    let button = label_button_create(Some(&mut CornerPicture::new()), Some(&text))?;
    button.set_horizontal_alignment(HorizontalAlignment::CENTER);
    // The picture is all of it: a button's usual padding would crop it.
    button.set_insets(Some(&Insets::default()));
    button.set_focusable(0);
    button.set_enabled(0);
    let overlay =
        window.add_overlay_view(Some(&mut View::from(&button)), DockingMode::CUSTOM, 0)?;
    Some(Slot {
        overlay,
        button,
        look: None,
        rect: Rect::default(),
        shown: false,
    })
}

/// Draw these corners in the page's window, and no others.
pub fn draw(id: ViewId, window: &Window, pieces: &[Piece], scale: f32) {
    let size = window.bounds();
    let size = (size.width, size.height);
    // Taken out while CEF works: it may call back into us.
    let mut slots = SLOTS
        .with(|s| s.borrow_mut().remove(&id))
        .unwrap_or_default();
    slots.retain(|s| s.overlay.is_valid() != 0);
    while slots.len() < pieces.len() {
        match new_slot(window) {
            Some(slot) => slots.push(slot),
            None => break,
        }
    }
    for (i, slot) in slots.iter_mut().enumerate() {
        let Some(piece) = pieces.get(i) else {
            if slot.shown {
                slot.overlay.set_visible(0);
                slot.shown = false;
            }
            continue;
        };
        let (rect, look) = placed(piece, scale, size);
        if slot.look != Some(look) {
            let Some(mut image) = image_create() else {
                continue;
            };
            image.add_bitmap(
                scale,
                look.width,
                look.height,
                ColorType::BGRA_8888,
                AlphaType::PREMULTIPLIED,
                Some(&pixels(&look)),
            );
            for state in [ButtonState::NORMAL, ButtonState::DISABLED] {
                slot.button.set_image(state, Some(&mut image));
            }
            slot.look = Some(look);
        }
        let r = &slot.rect;
        if (r.x, r.y, r.width, r.height) != (rect.x, rect.y, rect.width, rect.height) {
            slot.overlay.set_bounds(Some(&rect));
            slot.rect = rect;
        }
        if !slot.shown {
            slot.overlay.set_visible(1);
            slot.shown = true;
        }
    }
    SLOTS.with(|s| s.borrow_mut().insert(id, slots));
}

/// The page's window is gone, and its views with it.
pub fn forget(id: ViewId) {
    SLOTS.with(|s| s.borrow_mut().remove(&id));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(x: i32, y: i32, size: i32) -> Piece {
        Piece {
            x,
            y,
            size,
            radius: size as f32,
            right: false,
            bottom: false,
            outside: false,
            colour: 0x112233,
        }
    }

    #[test]
    fn views_start_and_end_on_whole_pixels() {
        for (scale, step) in [(1.0, 1), (1.25, 4), (1.5, 2), (1.75, 4), (2.0, 1)] {
            assert_eq!(grid(scale), step, "{scale}");
            for x in 0..40 {
                let (rect, look) = placed(&piece(x, 2 * x, 26), scale, (500, 500));
                let left = rect.x as f32 * scale;
                assert!((left - left.round()).abs() < 0.01, "{scale}: {left}");
                // The corner is where it was asked for, and all of it fits in the view.
                assert_eq!(left.round() as i32 + look.piece.x, x);
                assert!(look.piece.x >= 0 && look.piece.x + 26 <= look.width);
                assert!(look.piece.y >= 0 && look.piece.y + 26 <= look.height);
            }
        }
    }

    #[test]
    fn a_view_never_sticks_out_of_the_window() {
        // 101 units at 125% are 126.25 pixels; the corner ends at the last whole one.
        let (rect, look) = placed(&piece(100, 100, 26), 1.25, (101, 101));
        assert_eq!((rect.x + rect.width, rect.y + rect.height), (101, 101));
        assert_eq!(look.piece.x + look.piece.size, look.width);
    }

    #[test]
    fn the_picture_is_our_colour_by_its_share() {
        let (_, look) = placed(&piece(10, 10, 14), 1.0, (500, 500));
        let data = pixels(&look);
        assert_eq!(data.len(), 14 * 14 * 4);
        assert_eq!(data[..4], [0, 0, 0, 0], "outside the curve");
        assert_eq!(data[data.len() - 4..], [0x33, 0x22, 0x11, 255], "inside it");
    }
}
