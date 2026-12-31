//! Linux: what CEF has no call for, done through Xlib and the SHAPE extension (both already
//! loaded by libcef).
//!
//! Page windows get two things: the "utility" window type, and a shape with holes where our UI
//! shows through (D-030). The shape has a second, smaller part for the pointer, which leaves the
//! main window's resize edges free. Chromium treats a CEF window on Linux as having a native frame, so it
//! clears the shape whenever the window's size or window-manager state (focus, for one) changes.
//! A small thread with its own connection is told by the X server each time that happens and puts
//! the shape back. It sleeps in `XNextEvent` otherwise.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use crate::shape::Band;

type Display = c_void;
type ErrorHandler = Option<unsafe extern "C" fn(*mut Display, *mut c_void) -> c_int>;

#[repr(C)]
#[derive(Clone, Copy)]
struct XRectangle {
    x: i16,
    y: i16,
    width: u16,
    height: u16,
}

/// An `XEvent` is a union of 24 longs; the first field is always its type.
#[repr(C)]
struct XEvent {
    words: [c_long; 24],
}

#[repr(C)]
struct XClientMessageEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: c_ulong,
    message_type: c_ulong,
    format: c_int,
    data: [c_long; 5],
}

#[repr(C)]
struct XDestroyWindowEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    event: c_ulong,
    window: c_ulong,
}

#[repr(C)]
struct XShapeEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: c_ulong,
    shape_kind: c_int,
    x: c_int,
    y: c_int,
    width: c_uint,
    height: c_uint,
    time: c_ulong,
    shaped: c_int,
}

#[link(name = "X11")]
unsafe extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut Display;
    fn XDefaultRootWindow(display: *mut Display) -> c_ulong;
    #[allow(clippy::too_many_arguments)]
    fn XCreateSimpleWindow(
        display: *mut Display,
        parent: c_ulong,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
        border_width: c_uint,
        border: c_ulong,
        background: c_ulong,
    ) -> c_ulong;
    fn XNextEvent(display: *mut Display, event: *mut XEvent) -> c_int;
    fn XSendEvent(
        display: *mut Display,
        window: c_ulong,
        propagate: c_int,
        mask: c_long,
        event: *mut XEvent,
    ) -> c_int;
    fn XSelectInput(display: *mut Display, window: c_ulong, mask: c_long) -> c_int;
    fn XInternAtom(display: *mut Display, name: *const c_char, only_if_exists: c_int) -> c_ulong;
    fn XFree(data: *mut c_void) -> c_int;
    fn XGetWMHints(display: *mut Display, window: c_ulong) -> *mut XWMHints;
    fn XAllocWMHints() -> *mut XWMHints;
    fn XSetWMHints(display: *mut Display, window: c_ulong, hints: *mut XWMHints) -> c_int;
    fn XDeleteProperty(display: *mut Display, window: c_ulong, property: c_ulong) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn XChangeProperty(
        display: *mut Display,
        window: c_ulong,
        property: c_ulong,
        kind: c_ulong,
        format: c_int,
        mode: c_int,
        data: *const u8,
        count: c_int,
    ) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn XGetWindowProperty(
        display: *mut Display,
        window: c_ulong,
        property: c_ulong,
        offset: c_long,
        length: c_long,
        delete: c_int,
        kind: c_ulong,
        kind_there: *mut c_ulong,
        format: *mut c_int,
        count: *mut c_ulong,
        left: *mut c_ulong,
        data: *mut *mut u8,
    ) -> c_int;
    #[allow(clippy::too_many_arguments)]
    fn XQueryPointer(
        display: *mut Display,
        window: c_ulong,
        root: *mut c_ulong,
        child: *mut c_ulong,
        root_x: *mut c_int,
        root_y: *mut c_int,
        window_x: *mut c_int,
        window_y: *mut c_int,
        mask: *mut c_uint,
    ) -> c_int;
    fn XQueryExtension(
        display: *mut Display,
        name: *const c_char,
        opcode: *mut c_int,
        event: *mut c_int,
        error: *mut c_int,
    ) -> c_int;
    fn XSync(display: *mut Display, discard: c_int) -> c_int;
    fn XFlush(display: *mut Display) -> c_int;
    fn XSetErrorHandler(handler: ErrorHandler) -> ErrorHandler;
}

// Loaded by libcef too.
#[link(name = "Xi")]
unsafe extern "C" {
    fn XIQueryVersion(display: *mut Display, major: *mut c_int, minor: *mut c_int) -> c_int;
    fn XISelectEvents(
        display: *mut Display,
        window: c_ulong,
        masks: *mut XIEventMask,
        count: c_int,
    ) -> c_int;
}

#[repr(C)]
struct XIEventMask {
    device: c_int,
    length: c_int,
    mask: *mut u8,
}

#[link(name = "Xext")]
unsafe extern "C" {
    fn XShapeQueryExtension(
        display: *mut Display,
        event_base: *mut c_int,
        error_base: *mut c_int,
    ) -> c_int;
    fn XShapeSelectInput(display: *mut Display, window: c_ulong, mask: c_ulong);
    #[allow(clippy::too_many_arguments)]
    fn XShapeCombineRectangles(
        display: *mut Display,
        window: c_ulong,
        kind: c_int,
        x_offset: c_int,
        y_offset: c_int,
        rectangles: *const XRectangle,
        count: c_int,
        operation: c_int,
        ordering: c_int,
    );
}

const XA_ATOM: c_ulong = 4;
const XA_CARDINAL: c_ulong = 6;
const PROP_MODE_REPLACE: c_int = 0;
const SHAPE_BOUNDING: c_int = 0;
const SHAPE_INPUT: c_int = 2;
const SHAPE_SET: c_int = 0;
const YX_BANDED: c_int = 3;
const SHAPE_NOTIFY_MASK: c_ulong = 1;
const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
const DESTROY_NOTIFY: c_int = 17;
const CLIENT_MESSAGE: c_int = 33;
const GENERIC_EVENT: c_int = 35;
const XI_ALL_MASTER_DEVICES: c_int = 1;
const XI_RAW_MOTION: usize = 17;

// ---- errors -----------------------------------------------------------------------------------

thread_local! {
    static FAILED: Cell<bool> = const { Cell::new(false) };
}
/// The connections whose errors are ours to handle, and the handler that was there before.
static OUR_DISPLAYS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static PREVIOUS: OnceLock<ErrorHandler> = OnceLock::new();

/// Xlib's default ends the process on any error, such as a window that has just been closed.
unsafe extern "C" fn on_error(display: *mut Display, event: *mut c_void) -> c_int {
    if OUR_DISPLAYS
        .iter()
        .any(|d| d.load(Ordering::SeqCst) == display as usize)
    {
        FAILED.set(true);
        return 0;
    }
    match PREVIOUS.get() {
        // SAFETY: the handler Xlib had before, called with what Xlib gave us.
        Some(Some(previous)) => unsafe { previous(display, event) },
        _ => 0,
    }
}

fn handle_errors_of(slot: usize, display: *mut Display) {
    OUR_DISPLAYS[slot].store(display as usize, Ordering::SeqCst);
    // SAFETY: installing a handler function; kept for the life of the process.
    PREVIOUS.get_or_init(|| unsafe { XSetErrorHandler(Some(on_error)) });
}

/// Send requests and wait for the server's answer. Returns false if one of them failed.
///
/// # Safety
/// `display` is an open Xlib display used on this thread.
unsafe fn checked(display: *mut Display, requests: impl FnOnce()) -> bool {
    FAILED.set(false);
    requests();
    // SAFETY: as above.
    unsafe { XSync(display, 0) };
    !FAILED.get()
}

/// Where a window is drawn, and where it takes the pointer.
#[derive(Clone)]
struct Shape {
    drawn: Vec<XRectangle>,
    pointer: Vec<XRectangle>,
}

/// # Safety
/// `display` is an open Xlib display used on this thread.
unsafe fn apply(display: *mut Display, window: c_ulong, shape: &Shape) -> bool {
    // SAFETY: each pointer and count describe the same vector.
    unsafe {
        checked(display, || {
            for (kind, rectangles) in [
                (SHAPE_BOUNDING, &shape.drawn),
                (SHAPE_INPUT, &shape.pointer),
            ] {
                XShapeCombineRectangles(
                    display,
                    window,
                    kind,
                    0,
                    0,
                    rectangles.as_ptr(),
                    rectangles.len() as c_int,
                    SHAPE_SET,
                    YX_BANDED,
                );
            }
        })
    }
}

// ---- the watcher ------------------------------------------------------------------------------

/// The shape each page window should have, by window id.
static WANTED: Mutex<Option<HashMap<c_ulong, Shape>>> = Mutex::new(None);
/// Windows the watcher has not subscribed to yet.
static NEW_WINDOWS: Mutex<Vec<c_ulong>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The watcher's wake-up window (0 if it could not start).
fn watcher() -> c_ulong {
    static WAKE: OnceLock<c_ulong> = OnceLock::new();
    *WAKE.get_or_init(|| {
        let (send, receive) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("x11-shapes".into())
            .spawn(move || watch(send));
        match spawned {
            Ok(_) => receive.recv().unwrap_or(0),
            Err(_) => 0,
        }
    })
}

fn watch(ready: mpsc::Sender<c_ulong>) {
    // SAFETY: a connection of this thread's own, used only here; the event structs match Xlib's.
    unsafe {
        let display = XOpenDisplay(std::ptr::null());
        let (mut shape_events, mut shape_errors) = (0, 0);
        if display.is_null()
            || XShapeQueryExtension(display, &mut shape_events, &mut shape_errors) == 0
        {
            let _ = ready.send(0);
            return;
        }
        handle_errors_of(1, display);
        // Never shown: the UI thread sends it a message to say there are new windows.
        let wake = XCreateSimpleWindow(display, XDefaultRootWindow(display), 0, 0, 1, 1, 0, 0, 0);
        XSync(display, 0);
        let _ = ready.send(wake);
        let mut event = XEvent { words: [0; 24] };
        loop {
            XNextEvent(display, &mut event);
            let kind = *(&raw const event).cast::<c_int>();
            if kind == CLIENT_MESSAGE {
                let new = std::mem::take(&mut *lock(&NEW_WINDOWS));
                for window in new {
                    checked(display, || {
                        XShapeSelectInput(display, window, SHAPE_NOTIFY_MASK);
                        XSelectInput(display, window, STRUCTURE_NOTIFY_MASK);
                    });
                    restore(display, window);
                }
            } else if kind == shape_events {
                let e = &*(&raw const event).cast::<XShapeEvent>();
                // `shaped` is false only when the shape was removed: our own changes set one.
                if matches!(e.shape_kind, SHAPE_BOUNDING | SHAPE_INPUT) && e.shaped == 0 {
                    restore(display, e.window);
                }
            } else if kind == DESTROY_NOTIFY {
                let e = &*(&raw const event).cast::<XDestroyWindowEvent>();
                if let Some(wanted) = lock(&WANTED).as_mut() {
                    wanted.remove(&e.window);
                }
            }
        }
    }
}

/// # Safety
/// `display` is the watcher's connection, on the watcher's thread.
unsafe fn restore(display: *mut Display, window: c_ulong) {
    let shape = lock(&WANTED).as_ref().and_then(|w| w.get(&window).cloned());
    if let Some(shape) = shape {
        // SAFETY: as above.
        unsafe { apply(display, window, &shape) };
    }
}

// ---- called on the UI thread ------------------------------------------------------------------

/// Limit a window to these rectangles, and keep it that way. Outside `drawn` it is not there at
/// all; outside `pointer` it is seen but the pointer goes to what is underneath. Both must be
/// ordered top to bottom, then left to right. `display` is CEF's Xlib display. Returns false if
/// the X server refused.
pub fn set_shape(display: *mut Display, window: c_ulong, drawn: &[Band], pointer: &[Band]) -> bool {
    if display.is_null() || window == 0 {
        return false;
    }
    handle_errors_of(0, display);
    let clamp = |v: i32| v.clamp(0, i32::from(i16::MAX)) as i16;
    let rectangles = |bands: &[Band]| -> Vec<XRectangle> {
        bands
            .iter()
            .map(|b| XRectangle {
                x: clamp(b.x),
                y: clamp(b.y),
                width: clamp(b.width) as u16,
                height: clamp(b.height) as u16,
            })
            .collect()
    };
    let shape = Shape {
        drawn: rectangles(drawn),
        pointer: rectangles(pointer),
    };
    let new = lock(&WANTED)
        .get_or_insert_default()
        .insert(window, shape.clone())
        .is_none();
    // SAFETY: CEF's display on the UI thread.
    let applied = unsafe { apply(display, window, &shape) };
    let wake = watcher();
    if new && wake != 0 {
        lock(&NEW_WINDOWS).push(window);
        let mut event = XEvent { words: [0; 24] };
        // SAFETY: a ClientMessage written into an event-sized buffer and sent to our own window.
        unsafe {
            let message = (&raw mut event).cast::<XClientMessageEvent>();
            (*message).kind = CLIENT_MESSAGE;
            (*message).window = wake;
            (*message).format = 32;
            XSendEvent(display, wake, 0, 0, &mut event);
            XFlush(display);
        }
    }
    applied && wake != 0
}

/// A property of a window as its bytes; numbers of format 32 come as longs, as Xlib has them.
fn property(display: *mut Display, window: c_ulong, name: &std::ffi::CStr) -> Vec<u8> {
    if display.is_null() || window == 0 {
        return Vec::new();
    }
    handle_errors_of(0, display);
    let (mut kind, mut format, mut count, mut left) = (0, 0, 0, 0);
    let mut data: *mut u8 = std::ptr::null_mut();
    // SAFETY: CEF's display on the UI thread. Xlib fills in the numbers and gives a buffer of its own
    // with `count` items, freed once. A window that is gone gives none.
    unsafe {
        let atom = XInternAtom(display, name.as_ptr(), 0);
        XGetWindowProperty(
            display,
            window,
            atom,
            0,
            256,
            0,
            0,
            &mut kind,
            &mut format,
            &mut count,
            &mut left,
            &mut data,
        );
        if data.is_null() {
            return Vec::new();
        }
        let size = match format {
            32 => std::mem::size_of::<c_long>(),
            16 => 2,
            _ => 1,
        };
        let bytes = std::slice::from_raw_parts(data, count as usize * size).to_vec();
        XFree(data.cast());
        bytes
    }
}

fn numbers(bytes: &[u8]) -> impl Iterator<Item = c_ulong> + '_ {
    let (each, _) = bytes.as_chunks::<{ std::mem::size_of::<c_ulong>() }>();
    each.iter().map(|b| c_ulong::from_ne_bytes(*b))
}

/// Whether the window manager has made this window full screen.
pub fn is_fullscreen(display: *mut Display, window: c_ulong) -> bool {
    let state = property(display, window, c"_NET_WM_STATE");
    if state.is_empty() {
        return false;
    }
    // SAFETY: CEF's display on the UI thread.
    let full = unsafe { XInternAtom(display, c"_NET_WM_STATE_FULLSCREEN".as_ptr(), 0) };
    numbers(&state).any(|a| a == full)
}

/// Whether the desktop's window manager is KDE's.
pub fn is_kwin(display: *mut Display) -> bool {
    if display.is_null() {
        return false;
    }
    // SAFETY: CEF's display on the UI thread.
    let root = unsafe { XDefaultRootWindow(display) };
    let check = property(display, root, c"_NET_SUPPORTING_WM_CHECK");
    numbers(&check)
        .next()
        .is_some_and(|w| property(display, w, c"_NET_WM_NAME") == b"KWin")
}

/// Ask the window manager to make a page window full screen, or to end it (`_NET_WM_STATE`, EWMH).
/// CEF's own call does nothing for one, and the manager does either for normal windows only, so it is
/// one until that is done: then call [`make_utility_window`]. Returns false if the X server does not
/// know it.
pub fn set_fullscreen(display: *mut Display, window: c_ulong, on: bool) -> bool {
    // Substructure redirect and notify: what a request to the window manager is sent with.
    const TO_WINDOW_MANAGER: c_long = (1 << 20) | (1 << 19);
    if display.is_null() || window == 0 {
        return false;
    }
    if !set_window_type(display, window, c"_NET_WM_WINDOW_TYPE_NORMAL") {
        return false;
    }
    let mut event = XEvent { words: [0; 24] };
    // SAFETY: CEF's display on the UI thread. A ClientMessage written into an event-sized buffer
    // and sent to the root window.
    unsafe {
        let atom = |name: &std::ffi::CStr| XInternAtom(display, name.as_ptr(), 0);
        let message = (&raw mut event).cast::<XClientMessageEvent>();
        (*message).kind = CLIENT_MESSAGE;
        (*message).window = window;
        (*message).message_type = atom(c"_NET_WM_STATE");
        (*message).format = 32;
        // Add or remove, the state, no second state, asked by an application.
        (*message).data = [
            c_long::from(on),
            atom(c"_NET_WM_STATE_FULLSCREEN") as c_long,
            0,
            1,
            0,
        ];
        let root = XDefaultRootWindow(display);
        checked(display, || {
            XSendEvent(display, root, 0, TO_WINDOW_MANAGER, &mut event);
        })
    }
}

/// Which of `ours` is under the pointer (None: something else), and where the pointer is on the
/// screen (pixels). Under XWayland nothing changes any more once the pointer has left for the
/// desktop or a Wayland window: it seems to rest where it was last seen, still over ours (seen on
/// KWin; edges.rs in the shell deals with it).
pub fn pointer_over(
    display: *mut Display,
    ours: &[c_ulong],
) -> Option<(Option<c_ulong>, i32, i32)> {
    if display.is_null() {
        return None;
    }
    handle_errors_of(0, display);
    // SAFETY: CEF's display on the UI thread; every out pointer is a local of the right type.
    unsafe {
        let mut window = XDefaultRootWindow(display);
        // Down from the root to the deepest window under the pointer (a few levels at most).
        for _ in 0..16 {
            let (mut root, mut child, mut mask) = (0, 0, 0);
            let (mut x, mut y, mut window_x, mut window_y) = (0, 0, 0, 0);
            let answered = XQueryPointer(
                display,
                window,
                &mut root,
                &mut child,
                &mut x,
                &mut y,
                &mut window_x,
                &mut window_y,
                &mut mask,
            );
            if answered == 0 {
                return None;
            }
            if child == 0 {
                return Some((None, x, y));
            }
            if ours.contains(&child) {
                return Some((Some(child), x, y));
            }
            window = child;
        }
        None
    }
}

// ---- waiting for the pointer to move -----------------------------------------------------------

type Moved = Box<dyn FnOnce() + Send>;

/// Who wants to know, and whether the thread below is already waiting.
static MOVED: Mutex<(Option<Moved>, bool)> = Mutex::new((None, false));

/// Calls `then` once, on a thread of its own, when the pointer next moves anywhere the X server sees
/// it. A second call takes the place of the first. Costs nothing until then, unlike asking for the
/// pointer again and again. False: this X server can't, `then` is not kept.
pub fn when_pointer_moves(then: Moved) -> bool {
    static THREAD: OnceLock<Option<mpsc::Sender<()>>> = OnceLock::new();
    let thread = THREAD.get_or_init(|| {
        let (send, receive) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("x11-pointer".into())
            .spawn(move || wait_for_motion(&receive, &ready))
            .ok()?;
        started.recv().ok().map(|()| send)
    });
    let Some(thread) = thread else {
        return false;
    };
    let mut moved = lock(&MOVED);
    moved.0 = Some(then);
    if !moved.1 {
        moved.1 = thread.send(()).is_ok();
    }
    moved.1
}

/// The browser ends: nobody wants to know any more.
pub fn forget_pointer() {
    lock(&MOVED).0 = None;
}

fn wait_for_motion(asked: &mpsc::Receiver<()>, ready: &mpsc::Sender<()>) {
    // SAFETY: a connection of this thread's own, used only here; the structs match Xlib's.
    unsafe {
        let display = XOpenDisplay(std::ptr::null());
        if display.is_null() {
            return;
        }
        let (mut opcode, mut event, mut error) = (0, 0, 0);
        let (mut major, mut minor) = (2, 2);
        if XQueryExtension(
            display,
            c"XInputExtension".as_ptr(),
            &mut opcode,
            &mut event,
            &mut error,
        ) == 0
            || XIQueryVersion(display, &mut major, &mut minor) != 0
        {
            return;
        }
        handle_errors_of(2, display);
        let select = |on: bool| {
            let mut bits = [0u8; 3];
            if on {
                bits[XI_RAW_MOTION / 8] |= 1 << (XI_RAW_MOTION % 8);
            }
            let mut mask = XIEventMask {
                device: XI_ALL_MASTER_DEVICES,
                length: bits.len() as c_int,
                mask: bits.as_mut_ptr(),
            };
            checked(display, || {
                XISelectEvents(display, XDefaultRootWindow(display), &mut mask, 1);
            })
        };
        // Try it before promising anything.
        if !select(true) || !select(false) {
            return;
        }
        let _ = ready.send(());
        while asked.recv().is_ok() {
            // Only while someone waits: a fast mouse says something 1000 times a second.
            select(true);
            let mut event = XEvent { words: [0; 24] };
            while *(&raw const event).cast::<c_int>() != GENERIC_EVENT {
                XNextEvent(display, &mut event);
            }
            select(false);
            XSync(display, 1);
            let then = {
                let mut moved = lock(&MOVED);
                moved.1 = false;
                moved.0.take()
            };
            if let Some(then) = then {
                then();
            }
        }
    }
}

/// Mark a page window as a "utility" window. Chromium makes it a dialog, and window managers
/// animate dialogs when they appear: KWin would zoom the page in on every tab switch. A utility
/// window of the main window stays above it, takes the keyboard, and is not animated or listed
/// in the task switcher. Takes effect the next time the window is shown.
/// Returns false if the X server does not know the window yet.
pub fn make_utility_window(display: *mut Display, window: c_ulong) -> bool {
    set_window_type(display, window, c"_NET_WM_WINDOW_TYPE_UTILITY")
}

fn set_window_type(display: *mut Display, window: c_ulong, kind: &std::ffi::CStr) -> bool {
    if display.is_null() || window == 0 {
        return false;
    }
    handle_errors_of(0, display);
    // SAFETY: CEF's display on the UI thread. The data is one atom, passed as the long Xlib
    // expects for format 32.
    unsafe {
        let name = XInternAtom(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), 0);
        let value: c_ulong = XInternAtom(display, kind.as_ptr(), 0);
        checked(display, || {
            XChangeProperty(
                display,
                window,
                name,
                XA_ATOM,
                32,
                PROP_MODE_REPLACE,
                (&raw const value).cast(),
                1,
            );
        })
    }
}

#[repr(C)]
struct XWMHints {
    flags: c_long,
    input: c_int,
    initial_state: c_int,
    icon_pixmap: c_ulong,
    icon_window: c_ulong,
    icon_x: c_int,
    icon_y: c_int,
    icon_mask: c_ulong,
    window_group: c_ulong,
}

const INPUT_HINT: c_long = 1;

/// Whether the window manager may give this window the keyboard (ICCCM `WM_HINTS`).
///
/// # Safety
/// `display` is a live connection and `window` a window of it.
unsafe fn accept_keyboard(display: *mut Display, window: c_ulong, accept: bool) {
    // SAFETY: Xlib returns null or a structure of its own, freed once; `XSetWMHints` only reads it.
    unsafe {
        let mut hints = XGetWMHints(display, window);
        if hints.is_null() {
            hints = XAllocWMHints();
        }
        if hints.is_null() {
            return;
        }
        (*hints).flags |= INPUT_HINT;
        (*hints).input = accept as c_int;
        XSetWMHints(display, window, hints);
        XFree(hints.cast());
    }
}

/// Make a page window all but invisible (opacity 1/255, as on Windows) so that it can draw for a
/// screenshot, or solid again. An invisible one must not get the keyboard when it is shown, which
/// the window's `WM_HINTS` say. Returns false if the X server refused.
pub fn set_ghost(display: *mut Display, window: c_ulong, on: bool) -> bool {
    if display.is_null() || window == 0 {
        return false;
    }
    handle_errors_of(0, display);
    // SAFETY: CEF's display on the UI thread. The data is one number, passed as the long Xlib
    // expects for format 32.
    unsafe {
        let opacity = XInternAtom(display, c"_NET_WM_WINDOW_OPACITY".as_ptr(), 0);
        checked(display, || {
            accept_keyboard(display, window, !on);
            if on {
                let barely: c_ulong = 0x0101_0101;
                XChangeProperty(
                    display,
                    window,
                    opacity,
                    XA_CARDINAL,
                    32,
                    PROP_MODE_REPLACE,
                    (&raw const barely).cast(),
                    1,
                );
            } else {
                XDeleteProperty(display, window, opacity);
            }
        })
    }
}

/// Keep a window of Chromium's own from being seen (one an extension opened; it is closed again
/// right away): fully transparent, clicks and keys don't reach it, and not in the task switcher. Returns
/// false if the X server refused.
pub fn make_invisible(display: *mut Display, window: c_ulong) -> bool {
    if display.is_null() || window == 0 {
        return false;
    }
    handle_errors_of(0, display);
    // SAFETY: CEF's display on the UI thread. Format 32 data is passed as the longs Xlib
    // expects, and each count matches its array; an empty shape has no rectangles to read.
    unsafe {
        let atom = |name: &std::ffi::CStr| XInternAtom(display, name.as_ptr(), 0);
        let opacity = atom(c"_NET_WM_WINDOW_OPACITY");
        let state = atom(c"_NET_WM_STATE");
        let skip: [c_ulong; 2] = [
            atom(c"_NET_WM_STATE_SKIP_TASKBAR"),
            atom(c"_NET_WM_STATE_SKIP_PAGER"),
        ];
        let none: c_ulong = 0;
        checked(display, || {
            // It has Chromium's own address bar: nobody should type in there unseen (Q-70).
            accept_keyboard(display, window, false);
            XChangeProperty(
                display,
                window,
                opacity,
                XA_CARDINAL,
                32,
                PROP_MODE_REPLACE,
                (&raw const none).cast(),
                1,
            );
            XChangeProperty(
                display,
                window,
                state,
                XA_ATOM,
                32,
                PROP_MODE_REPLACE,
                skip.as_ptr().cast(),
                skip.len() as c_int,
            );
            XShapeCombineRectangles(
                display,
                window,
                SHAPE_INPUT,
                0,
                0,
                std::ptr::null(),
                0,
                SHAPE_SET,
                YX_BANDED,
            );
        })
    }
}
