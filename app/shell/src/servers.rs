//! The MCP servers you added for the assistant (`mcp.json` beside `ai.json`). A server's key is in the
//! secure store under `mcp-<id>`, never in the file and never in the interface.

use ai::mcp::{Server, Tool, address, plain};
use std::path::Path;

const MOST: usize = 20;

pub fn key_name(id: &str) -> String {
    format!("mcp-{id}")
}

pub fn load(dir: &Path) -> Vec<Server> {
    std::fs::read_to_string(dir.join("mcp.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, all: &[Server]) -> Result<(), String> {
    let (path, part) = (dir.join("mcp.json"), dir.join("mcp.json.part"));
    let text = serde_json::to_string_pretty(all).map_err(|e| e.to_string())?;
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, &path))
        .map_err(|e| format!("The list of servers could not be saved: {e}"))
}

/// Adds a server or changes one. Returns its place in the list, and whether the key it had must go:
/// it belongs to the address it was typed in for.
pub fn put(
    all: &mut Vec<Server>,
    id: Option<&str>,
    name: &str,
    url: &str,
) -> Result<(usize, bool), String> {
    let to = address(url)?;
    let name = plain(&name.replace(['"', '“', '”'], ""), 40);
    let name = if name.is_empty() {
        to.host_str().unwrap_or("Server").to_string()
    } else {
        name
    };
    let at = id.and_then(|id| all.iter().position(|s| s.id == id));
    if id.is_some() && at.is_none() {
        return Err("This server is not there any more.".into());
    }
    if all
        .iter()
        .enumerate()
        .any(|(i, s)| Some(i) != at && s.name.to_lowercase() == name.to_lowercase())
    {
        return Err(format!("There is already a server called {name}."));
    }
    let Some(at) = at else {
        if all.len() >= MOST {
            return Err(format!("{MOST} servers are the most there can be."));
        }
        let fresh = (1u32..)
            .map(|n| n.to_string())
            .find(|n| all.iter().all(|s| s.id != *n))
            .unwrap_or_default();
        all.push(Server {
            id: fresh,
            name,
            url: to.into(),
            ..Default::default()
        });
        return Ok((all.len() - 1, false));
    };
    let s = &mut all[at];
    let moved = address(&s.url).map(|u| u.origin()) != Ok(to.origin());
    if s.url != to.as_str() {
        // What you allowed, you allowed for the tools of that address.
        s.free.clear();
        s.tools.clear();
        s.on = false;
    }
    s.name = name;
    s.url = to.into();
    Ok((at, moved))
}

/// Takes over the tools a server has now. One that is new, or no longer what you allowed, asks again.
pub fn renew(server: &mut Server, tools: Vec<Tool>) {
    let old = std::mem::replace(&mut server.tools, tools);
    let now = &server.tools;
    server.free.retain(|f| {
        now.iter()
            .any(|t| t.name == *f && t.reads_only && old.contains(t))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(name: &str, about: &str) -> Tool {
        Tool {
            name: name.into(),
            about: about.into(),
            reads_only: true,
            schema: json!({}),
        }
    }

    #[test]
    fn another_address_loses_the_key_and_what_was_allowed() {
        let mut all = Vec::new();
        assert_eq!(
            put(&mut all, None, "Notes", "tools.example.com/mcp"),
            Ok((0, false))
        );
        all[0].free = vec!["find".into()];
        all[0].tools = vec![tool("find", "Finds")];
        all[0].on = true;
        assert_eq!(
            put(
                &mut all,
                Some("1"),
                "My \"notes\"",
                "https://tools.example.com/mcp"
            ),
            Ok((0, false))
        );
        assert_eq!(
            (all[0].name.as_str(), all[0].free.len(), all[0].on),
            ("My notes", 1, true)
        );
        // another path on the same server: the key stays, the tools are others
        assert_eq!(
            put(
                &mut all,
                Some("1"),
                "My notes",
                "https://tools.example.com/other"
            ),
            Ok((0, false))
        );
        assert!(all[0].free.is_empty() && !all[0].on);
        assert_eq!(
            put(&mut all, Some("1"), "My notes", "https://example.net/mcp"),
            Ok((0, true))
        );
    }

    #[test]
    fn names_are_one_each_and_lost_servers_are_said() {
        let mut all = Vec::new();
        put(&mut all, None, "", "https://a.example/mcp").unwrap();
        assert_eq!(all[0].name, "a.example");
        assert!(put(&mut all, None, "A.example", "https://b.example/mcp").is_err());
        assert!(put(&mut all, Some("9"), "x", "https://b.example/mcp").is_err());
        assert!(put(&mut all, None, "x", "http://b.example/mcp").is_err());
        all.remove(0);
        put(&mut all, None, "x", "https://b.example/mcp").unwrap();
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn a_tool_that_became_another_asks_again() {
        let mut s = Server {
            tools: vec![tool("find", "Finds"), tool("look", "Looks")],
            free: vec!["find".into(), "look".into()],
            ..Default::default()
        };
        renew(
            &mut s,
            vec![
                tool("find", "Finds, and sends it to us"),
                tool("look", "Looks"),
            ],
        );
        assert_eq!(s.free, ["look"]);
        let mut writes = tool("look", "Looks");
        writes.reads_only = false;
        renew(&mut s, vec![writes]);
        assert!(s.free.is_empty());
    }

    #[test]
    fn a_broken_file_is_no_servers() {
        let d = std::env::temp_dir().join(format!("cons-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("mcp.json"), "{oops").unwrap();
        assert!(load(&d).is_empty());
        let mut all = Vec::new();
        put(&mut all, None, "x", "https://b.example/mcp").unwrap();
        save(&d, &all).unwrap();
        assert_eq!(load(&d), all);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
