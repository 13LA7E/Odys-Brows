//! uBlock Origin's page scripts ("scriptlets"), read from its own source files, and the `!#if`
//! lines of its filter lists (N-07).
//!
//! uBlock publishes its scriptlets as JavaScript modules, not in the form `adblock-rust` loads.
//! Its code is consistently laid out (a top-level function or class ends with a `}` in the first
//! column, a registration with `});`), so they are cut apart by those lines. Nothing is run here:
//! the text is only handed to pages, as uBlock itself does.

use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use base64::Engine as _;
use std::collections::{HashMap, HashSet};

/// The permission that trusted scriptlets need; only trusted lists are parsed with it.
pub fn trusted() -> PermissionMask {
    PermissionMask::from_bits(1)
}

struct Registration {
    name: String,
    function: String,
    aliases: Vec<String>,
    dependencies: Vec<String>,
    requires_trust: bool,
}

/// The name of the top-level function or class that starts on this line.
fn declared_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("export ").unwrap_or(line);
    let rest = rest
        .strip_prefix("async function")
        .or_else(|| rest.strip_prefix("function"))
        .map(|r| r.trim_start_matches('*'))
        .or_else(|| rest.strip_prefix("class"))?;
    if !rest.starts_with(' ') {
        return None;
    }
    let rest = rest.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

fn quoted(s: &str) -> Option<&str> {
    let s = s.trim().trim_end_matches(',').trim();
    let q = s.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    s.strip_prefix(q)?.strip_suffix(q)
}

/// The value of `key:` inside a registration: what follows it up to the end of its line, or for a
/// list everything between the brackets.
fn value_of<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    let at = body
        .match_indices(key)
        .find(|(i, _)| body[..*i].ends_with(|c: char| c.is_whitespace() || c == '{' || c == ','))?
        .0;
    let rest = body[at + key.len()..].trim_start();
    if let Some(list) = rest.strip_prefix('[') {
        return list.find(']').map(|end| &list[..end]);
    }
    let end = rest.find(['\n', ',']).unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn list_of(body: &str, key: &str) -> Vec<String> {
    value_of(body, key)
        .unwrap_or_default()
        .split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("//"))
        .map(str::to_string)
        .collect()
}

fn registration(function: Option<&str>, body: &str) -> Option<Registration> {
    Some(Registration {
        name: quoted(value_of(body, "name:")?)?.to_string(),
        function: match function {
            Some(f) => f.to_string(),
            None => value_of(body, "fn:")?.to_string(),
        },
        aliases: list_of(body, "aliases:")
            .iter()
            .filter_map(|a| quoted(a).map(str::to_string))
            .collect(),
        dependencies: list_of(body, "dependencies:"),
        requires_trust: value_of(body, "requiresTrust:") == Some("true"),
    })
}

/// Turns the source files into resources `adblock-rust` can inject.
pub fn scriptlets(files: &[String]) -> Vec<Resource> {
    let mut functions: HashMap<String, String> = HashMap::new();
    let mut registrations = Vec::new();
    for text in files {
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if let Some(name) = declared_name(line) {
                let first = line.strip_prefix("export ").unwrap_or(line);
                let mut source = first.to_string();
                if !line.trim_end().ends_with('}') {
                    for l in lines.by_ref() {
                        source.push('\n');
                        source.push_str(l);
                        if l.trim_end() == "}" {
                            break;
                        }
                    }
                }
                functions.insert(name.to_string(), source);
                continue;
            }
            let function = if let Some(rest) = line.strip_prefix("registerScriptlet(") {
                rest.split(',').next().map(str::trim)
            } else if line.starts_with("builtinScriptlets.push(") {
                None
            } else {
                continue;
            };
            let mut body = line.to_string();
            if !line.trim_end().ends_with("});") {
                for l in lines.by_ref() {
                    body.push('\n');
                    body.push_str(l);
                    if l.trim_end() == "});" {
                        break;
                    }
                }
            }
            registrations.extend(registration(function, &body));
        }
    }

    let names: HashMap<&str, &str> = registrations
        .iter()
        .map(|r| (r.function.as_str(), r.name.as_str()))
        .collect();
    let mut resources = Vec::new();
    // Functions that are only named as a dependency, never registered themselves.
    let mut unregistered: HashSet<String> = HashSet::new();
    let encode = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    for r in &registrations {
        let Some(source) = functions.get(&r.function) else {
            continue;
        };
        // A scriptlet is called by the name at the start of its text, which an async one hasn't.
        let source = if source.starts_with("async ") && r.name.ends_with(".js") {
            format!(
                "function {}Call() {{\n({source}).apply(this, arguments);\n}}",
                r.function
            )
        } else {
            source.clone()
        };
        let dependencies = r
            .dependencies
            .iter()
            .filter_map(|d| {
                if let Some(name) = quoted(d) {
                    Some(name.to_string())
                } else if let Some(name) = names.get(d.as_str()) {
                    Some((*name).to_string())
                } else if functions.contains_key(d) {
                    unregistered.insert(d.clone());
                    Some(format!("{d}.fn"))
                } else {
                    None
                }
            })
            .collect();
        resources.push(Resource {
            name: r.name.clone(),
            aliases: r.aliases.clone(),
            // Only a `.js` resource can be named by a filter; a `.fn` one is just used by others.
            kind: ResourceType::Mime(if r.name.ends_with(".js") {
                MimeType::ApplicationJavascript
            } else {
                MimeType::FnJavascript
            }),
            content: encode(&source),
            dependencies,
            permission: if r.requires_trust {
                trusted()
            } else {
                PermissionMask::default()
            },
        });
    }
    for function in unregistered {
        resources.push(Resource {
            name: format!("{function}.fn"),
            aliases: Vec::new(),
            kind: ResourceType::Mime(MimeType::FnJavascript),
            content: encode(&functions[&function]),
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        });
    }
    resources
}

/// One condition of a `!#if` line, for a Chromium desktop browser. Unknown names are false.
fn holds(expression: &str) -> bool {
    expression.split("||").any(|any| {
        any.split("&&").all(|one| {
            let one = one.trim().trim_matches(['(', ')']);
            let (negated, name) = match one.strip_prefix('!') {
                Some(n) => (true, n.trim()),
                None => (false, one),
            };
            matches!(name, "env_chromium" | "cap_user_stylesheet") != negated
        })
    })
}

/// Drops the lines of a filter list that are meant for other browsers (`adblock-rust` keeps both
/// sides of every `!#if`).
pub fn preprocess(list: &str) -> String {
    let mut out = String::with_capacity(list.len());
    // For each open `!#if`: whether its current branch is kept.
    let mut open: Vec<bool> = Vec::new();
    for line in list.lines() {
        if let Some(expression) = line.strip_prefix("!#if ") {
            open.push(holds(expression));
        } else if line.starts_with("!#else") {
            if let Some(branch) = open.last_mut() {
                *branch = !*branch;
            }
        } else if line.starts_with("!#endif") {
            open.pop();
        } else if open.iter().all(|kept| *kept) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use adblock::Engine;
    use adblock::lists::{FilterSet, ParseOptions};

    const SAMPLE: &str = r"import { registerScriptlet } from './base.js';

export function helperFn(x) {
    return x;
}
registerScriptlet(helperFn, {
    name: 'helper.fn',
});

function loose() {}

export function setThing(
    name = '',
) {
    window[helperFn(name)] = loose();
}
registerScriptlet(setThing, {
    name: 'set-thing.js',
    aliases: [
        'st.js',
    ],
    dependencies: [
        helperFn,
        loose,
    ],
});

async function secretFn() {
}
builtinScriptlets.push({
    name: 'secret.js',
    fn: secretFn,
    requiresTrust: true,
    dependencies: [ 'helper.fn' ],
});
";

    #[test]
    fn scriptlets_are_cut_out_with_their_dependencies() {
        let found = scriptlets(&[SAMPLE.to_string()]);
        let names: Vec<_> = found.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["helper.fn", "set-thing.js", "secret.js", "loose.fn"]
        );
        assert_eq!(found[1].aliases, ["st.js"]);
        assert_eq!(found[1].dependencies, ["helper.fn", "loose.fn"]);
        assert_eq!(found[2].dependencies, ["helper.fn"]);
        assert_eq!(format!("{:?}", found[2].permission), "PermissionMask(1)");

        let mut set = FilterSet::new(false);
        set.add_filter_list(
            "example.com##+js(st, hello)\nexample.com##+js(secret)".to_string(),
            ParseOptions::default(),
        );
        let mut engine = Engine::new_with_filter_set(set);
        engine.use_resources(found);
        let script = engine
            .url_cosmetic_resources("https://example.com/")
            .injected_script;
        assert!(script.contains("function setThing("), "{script}");
        assert!(script.contains("function helperFn("), "{script}");
        assert!(script.contains("setThing(\"hello\")"), "{script}");
        // A trusted scriptlet is not given to a list that isn't trusted.
        assert!(!script.contains("secretFn"), "{script}");
    }

    #[test]
    fn other_browsers_lines_are_dropped() {
        let list = "a\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if env_chromium && !env_mobile\nd\n!#endif\n!#if env_mv3 || env_safari\ne\n!#endif\nf";
        assert_eq!(preprocess(list), "a\nc\nd\nf\n");
    }
}
