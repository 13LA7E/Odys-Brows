//! Extension side panels (N-12). CEF has none, so the panel's page is shown in a window of ours.
//! Each tab here is a window of its own, so "the current window" would mean the panel: the shim
//! points those questions at the tab on screen.

/// What runs in the panel before the extension's own scripts.
/// `add_tab`: the panel expects `?tabId=` of the tab it was opened for.
pub fn shim(page_url: &str, add_tab: bool) -> String {
    format!(
        r#"(()=>{{
if (location.protocol !== 'chrome-extension:') return;
window.__constellationsPage = {url};
const api = globalThis.chrome;
if (!api || !api.tabs || !api.tabs.query) return;
// A side panel is not a tab: Chrome answers "none", and Claude's panel refuses to run when it is
// told it is one ("Claude isn't available on this page").
if (api.tabs.getCurrent) {{
  api.tabs.getCurrent = (callback) => {{
    if (callback) {{ callback(undefined); return; }}
    return Promise.resolve(undefined);
  }};
}}
const isPanel = (address) => (address || '').split(/[?#]/)[0] === location.origin + location.pathname;
const allTabs = api.tabs.query.bind(api.tabs);
// Nor is it in the list of tabs.
const query = (info) => allTabs(info).then((t) => t.filter((x) => !isPanel(x.url || x.pendingUrl)));
// Chrome calls it SIDE_PANEL among the extension's open pages.
if (api.runtime.getContexts) {{
  const contexts = api.runtime.getContexts.bind(api.runtime);
  api.runtime.getContexts = (filter, callback) => {{
    const {{ contextTypes, tabIds, ...rest }} = filter || {{}};
    const run = contexts(rest).then((all) => all
      .map((c) => (c.contextType === 'TAB' && isPanel(c.documentUrl) ? {{ ...c, contextType: 'SIDE_PANEL', tabId: -1, frameId: -1 }} : c))
      .filter((c) => (!contextTypes || contextTypes.includes(c.contextType)) && (!tabIds || tabIds.includes(c.tabId))));
    if (!callback) return run;
    run.then(callback);
  }};
}}
const shown = async () => {{
  const web = (await query({{}})).filter((t) => /^(https?|file):/.test(t.url || ''));
  return web.find((t) => t.url === window.__constellationsPage) || web[0];
}};
api.tabs.query = (info, callback) => {{
  const here = info && (info.currentWindow || info.lastFocusedWindow || info.windowId === -2);
  const run = !here ? query(info) : shown().then((t) => {{
    if (!t) return [];
    const rest = {{ ...info, windowId: t.windowId }};
    delete rest.currentWindow;
    delete rest.lastFocusedWindow;
    return query(rest);
  }});
  if (!callback) return run;
  run.then(callback);
}};
if ({add_tab} && !new URLSearchParams(location.search).has('tabId')) {{
  shown().then((t) => {{ if (t) location.replace(location.pathname + '?tabId=' + t.id); }});
}}
if (api.windows && api.windows.getCurrent) {{
  const current = api.windows.getCurrent.bind(api.windows);
  api.windows.getCurrent = (info, callback) => {{
    if (typeof info === 'function') {{ callback = info; info = undefined; }}
    const run = shown().then((t) => (t ? api.windows.get(t.windowId, info || {{}}) : current(info || {{}})));
    if (!callback) return run;
    run.then(callback);
  }};
}}
}})();"#,
        url = js_string(page_url),
        add_tab = add_tab
    )
}

/// Tells the open panel which page is on screen now.
pub fn page_changed(page_url: &str) -> String {
    format!("window.__constellationsPage = {};", js_string(page_url))
}

fn js_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_cannot_break_out_of_the_script() {
        let odd = "https://a.test/\"};alert(1)//";
        assert!(page_changed(odd).ends_with(r#""https://a.test/\"};alert(1)//";"#));
        assert!(
            shim(odd, false)
                .contains(r#"window.__constellationsPage = "https://a.test/\"};alert(1)//";"#)
        );
    }
}
