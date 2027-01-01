//! Our own scripts in web pages that the browser can speak to. Each gives back a function, which is kept
//! here, in the page's process, beside its document: the page itself never gets hold of it.

use super::*;

pub(crate) const MESSAGE: &str = "constellations-page-script";

thread_local! {
    /// Page processes: name of the script, document, function.
    static PAGES: RefCell<Vec<(&'static str, V8Context, V8Value)>> = const { RefCell::new(Vec::new()) };
}

/// Page process: runs `source` in a new document, before the page's own scripts.
pub(crate) fn run(name: &'static str, source: &str, context: &mut V8Context) {
    let (mut result, mut exception) = (None, None);
    let from = format!("constellations://{name}");
    context.eval(
        Some(&CefString::from(source)),
        Some(&CefString::from(from.as_str())),
        1,
        Some(&mut result),
        Some(&mut exception),
    );
    if let Some(function) = result.filter(|f| f.is_function() != 0) {
        PAGES.with(|p| p.borrow_mut().push((name, context.clone(), function)));
    }
}

/// Page process: the document is gone.
pub(crate) fn released(context: &mut V8Context) {
    PAGES.with(|p| {
        p.borrow_mut()
            .retain(|(_, c, _)| c.is_same(Some(&mut context.clone())) == 0);
    });
}

/// Page process: what the browser says ([`MESSAGE`]).
pub(crate) fn told(frame: &Frame, message: &ProcessMessage) {
    let Some(args) = message.argument_list() else {
        return;
    };
    let name = CefString::from(&args.string(0)).to_string();
    let word = CefString::from(&args.string(1));
    let id = CefString::from(&frame.identifier()).to_string();
    let of = |c: &V8Context| {
        c.frame()
            .map(|f| CefString::from(&f.identifier()).to_string())
    };
    let here: Vec<(V8Context, V8Value)> = PAGES.with(|p| {
        p.borrow()
            .iter()
            .filter(|(n, c, _)| *n == name && of(c).as_ref() == Some(&id))
            .map(|(_, c, f)| (c.clone(), f.clone()))
            .collect()
    });
    for (mut context, function) in here {
        if context.enter() == 0 {
            continue;
        }
        let value = v8_value_create_string(Some(&word));
        function.execute_function_with_context(Some(&mut context), None, Some(&[value]));
        context.exit();
    }
}

pub(crate) fn frames(browser: &Browser) -> Vec<Frame> {
    let mut ids = CefStringList::new();
    browser.frame_identifiers(Some(&mut ids));
    ids.into_iter()
        .filter_map(|id| browser.frame_by_identifier(Some(&CefString::from(id.as_str()))))
        .collect()
}

/// Browser process: one word to the script `name` in every document of a tab.
pub(crate) fn tell(browser: &Browser, name: &str, word: &str) {
    for frame in frames(browser) {
        if let Some(mut message) = process_message_create(Some(&CefString::from(MESSAGE))) {
            if let Some(args) = message.argument_list() {
                args.set_string(0, Some(&CefString::from(name)));
                args.set_string(1, Some(&CefString::from(word)));
            }
            frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
        }
    }
}
