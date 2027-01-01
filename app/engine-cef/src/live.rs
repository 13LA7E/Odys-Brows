//! What goes on in a page, for the Helm and its card: what plays, the camera and the microphone, how far
//! an article is read. `live_page.js` runs in every document and says it in the console; what is pressed
//! in the card goes back to it ([`page_script`]). That the camera or the microphone is in use comes from
//! there as well: CEF tells of it only when it is CEF, not Chromium, that asks for the permission.

use super::*;

pub(crate) const SAYS: &str = "__ody_live__:";
const SCRIPT: &str = "live";

/// Page process: for websites only. Which video is the page's film, and how far an article is read, is
/// found the same way as on the phone.
pub(crate) fn guard(context: &mut V8Context) {
    page_script::run(
        SCRIPT,
        concat!(
            "((globalThis) => { if (!/^https?:$/.test(location.protocol)) return;\n",
            include_str!("../../../android/app/src/main/assets/shields/film.js"),
            include_str!("../../../android/app/src/main/assets/shields/read.js"),
            include_str!("live_page.js"),
            "\n})({})"
        ),
        context,
    );
}

/// What the script said. The page could say it too: the shell reads it with care.
pub(crate) fn heard(view: ViewId, text: &str) {
    if text.len() <= 16_000 {
        emit(Event::PageLive {
            view,
            json: text.to_string(),
        });
    }
}

impl CefEngine {
    /// A button of the card: `word` is JSON for `live_page.js`.
    pub fn tell_live(&self, view: ViewId, word: &str) {
        with_browser(view, |b| page_script::tell(b, SCRIPT, word));
    }

    /// The picture of what plays, fetched by the page's own browser, as its icon is.
    pub fn fetch_cover(&self, view: ViewId, url: &str) {
        with_browser(view, |b| {
            if let Some(host) = b.host() {
                let mut callback = PageIcon::new(view, true);
                host.download_image(
                    Some(&CefString::from(url)),
                    0,
                    COVER_PIXELS,
                    0,
                    Some(&mut callback),
                );
            }
        });
    }
}
