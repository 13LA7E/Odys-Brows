//! G-01 spike: can a piece of our own HTML blur a live page behind it, with the ready-made engine?
//! The page is the window's child (Chrome style); our piece is an Alloy style browser in an overlay
//! view of the same window, made see-through with DevTools' background override, and blurs with CSS.
//! `--url=` the page, `--ui=` our piece, `--opaque` leaves the override out (to compare).
use cef::*;
use std::cell::{Cell, RefCell};

thread_local! {
    static OPEN: Cell<i32> = const { Cell::new(0) };
    static OVERLAY: RefCell<Option<OverlayController>> = const { RefCell::new(None) };
}

fn switch(name: &str) -> Option<String> {
    let start = format!("--{name}=");
    std::env::args().find_map(|a| a.strip_prefix(&start).map(str::to_string))
}

fn see_through(browser: &Browser) {
    if std::env::args().any(|a| a == "--opaque") {
        return;
    }
    let (Some(host), Some(mut color), Some(mut params)) =
        (browser.host(), dictionary_value_create(), dictionary_value_create())
    else {
        return;
    };
    for part in ["r", "g", "b", "a"] {
        color.set_int(Some(&CefString::from(part)), 0);
    }
    params.set_dictionary(Some(&CefString::from("color")), Some(&mut color));
    let done = host.execute_dev_tools_method(
        0,
        Some(&CefString::from("Emulation.setDefaultBackgroundColorOverride")),
        Some(&mut params),
    );
    println!("see-through asked: {done}");
}

wrap_life_span_handler! {
    struct Life { ours: bool }
    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            OPEN.set(OPEN.get() + 1);
            if let Some(b) = browser && self.ours { see_through(b); }
        }
        fn on_before_close(&self, _b: Option<&mut Browser>) {
            OPEN.set(OPEN.get() - 1);
            if OPEN.get() == 0 { quit_message_loop(); }
        }
    }
}
wrap_load_handler! {
    struct Load { ours: bool }
    impl LoadHandler {
        fn on_load_end(&self, browser: Option<&mut Browser>, _f: Option<&mut Frame>, status: i32) {
            println!("loaded ours={} {status}", self.ours);
            if let Some(b) = browser && self.ours { see_through(b); }
        }
    }
}
wrap_client! {
    struct Ours { ours: bool }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(Life::new(self.ours)) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(Load::new(self.ours)) }
    }
}
wrap_browser_view_delegate! {
    struct Style { ours: bool }
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            if self.ours { RuntimeStyle::ALLOY } else { RuntimeStyle::CHROME }
        }
    }
}

fn view(ours: bool, url: &str) -> Option<BrowserView> {
    browser_view_create(
        Some(&mut Ours::new(ours)),
        Some(&CefString::from(url)),
        Some(&BrowserSettings { background_color: if ours { 0 } else { 0xFFFF_FFFF }, ..Default::default() }),
        None,
        None,
        Some(&mut Style::new(ours)),
    )
}

wrap_window_delegate! {
    struct Win { page: BrowserView, ours: Option<BrowserView> }
    impl ViewDelegate {
        fn preferred_size(&self, _v: Option<&mut View>) -> Size { Size { width: 1280, height: 800 } }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            // The Chrome style page first: CEF refuses it once any other browser is in the window.
            window.add_child_view(Some(&mut View::from(&self.page)));
            if let Some(ours) = &self.ours {
                let v = View::from(ours);
                v.set_background_color(0);
                let o = window.add_overlay_view(Some(&mut v.clone()), DockingMode::CUSTOM, 1);
                if let Some(o) = &o {
                    o.set_bounds(Some(&Rect { x: 240, y: 560, width: 800, height: 220 }));
                    o.set_visible(1);
                }
                OVERLAY.with(|s| *s.borrow_mut() = o);
            }
            window.show();
        }
        fn is_frameless(&self, _w: Option<&mut Window>) -> i32 { 1 }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::CHROME }
    }
}
wrap_browser_process_handler! {
    struct Ready {}
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let Some(page) = view(false, &switch("url").expect("--url=")) else { return };
            let ours = switch("ui").and_then(|u| view(true, &u));
            window_create_top_level(Some(&mut Win::new(page, ours)));
        }
    }
}
wrap_app! {
    struct Spike;
    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> { Some(Ready::new()) }
    }
}

fn main() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let cmd = args.as_cmd_line().expect("command line");
    let child = cmd.has_switch(Some(&CefString::from("type"))) == 1;
    let code = execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());
    if child {
        std::process::exit(code.max(0));
    }
    let profile = switch("profile").expect("--profile=");
    let settings = Settings { no_sandbox: 1, root_cache_path: CefString::from(profile.as_str()), ..Default::default() };
    assert_eq!(initialize(Some(args.as_main_args()), Some(&settings), Some(&mut Spike::new()), std::ptr::null_mut()), 1);
    run_message_loop();
    shutdown();
}
