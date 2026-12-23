//! Extension side panels (N-12). CEF has none, so the panel's page is shown in a window of ours.
//! Each tab here is a window of its own, so "the current window" would mean the panel: the shim
//! points those questions at the tab on screen.

/// What runs in the panel before the extension's own scripts.
/// `add_tab`: the panel expects `?tabId=` of the tab it was opened for, and refuses to work without
/// it. `target` is Chromium's name for that tab (empty if unknown): two empty tabs look the same.
pub fn shim(page_url: &str, add_tab: bool, target: &str) -> String {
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
  const tabs = (await query({{}})).sort((a, b) => (b.lastAccessed || 0) - (a.lastAccessed || 0));
  const page = window.__constellationsPage;
  // Our own pages (a new tab, the settings) have no address for an extension.
  const blank = !/^(https?|file|ftp|data|blob|chrome-extension):/.test(page);
  return tabs.find((t) => (blank ? !t.url : t.url === page)) || tabs[0];
}};
const own = async () => {{
  const target = {target};
  if (target && api.debugger && api.debugger.getTargets) {{
    const found = (await api.debugger.getTargets()).find((t) => t.id === target && t.tabId !== undefined);
    if (found) return {{ id: found.tabId }};
  }}
  return shown();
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
  own().catch(shown).then((t) => {{ if (t) location.replace(location.pathname + '?tabId=' + t.id); }});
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
        add_tab = add_tab,
        target = js_string(target)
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
            shim(odd, false, "")
                .contains(r#"window.__constellationsPage = "https://a.test/\"};alert(1)//";"#)
        );
    }
}
