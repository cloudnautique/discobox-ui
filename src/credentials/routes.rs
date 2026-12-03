//! The Discobox route editor's text syntax. The server is authoritative when
//! it validates and normalizes the structured routes on save.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Route {
    hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    methods: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graphql: Option<Graphql>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mcp: Option<Mcp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<Places<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    websocket: Option<Places<MessagePlace>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    blocked: bool,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Graphql {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    operations: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Mcp {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tools: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Places<T> {
    places: Vec<T>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct MessagePlace {
    at: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    when: std::collections::BTreeMap<String, Value>,
}

impl Route {
    fn parse(line: &str) -> Result<Self, String> {
        let (line, blocked) = line.strip_suffix("=blocked").map_or((line, false), |s| (s.trim_end(), true));
        let (prefix, websocket) = if let Some((words, payload)) = line.split_once(" ws=") {
            let places: Vec<MessagePlace> =
                serde_json::from_str(payload).map_err(|_| "Enter a JSON array after ws=".to_string())?;
            if places.is_empty()
                || places.len() > 64
                || places.iter().any(|p| {
                    !pointer(&p.at) || p.when.len() > 16 || p.when.values().any(|v| v.is_array() || v.is_object())
                })
            {
                return Err("Each WebSocket message place needs a JSON pointer and optional scalar conditions.".into());
            }
            (words, Some(Places { places }))
        } else {
            (line, None)
        };
        let mut words = prefix.split_ascii_whitespace();
        let first = words.next().ok_or("A route must name a host.")?;
        let known_methods = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
        let method_word = first.split(',').all(|method| {
            !method.is_empty()
                && method.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
        });
        let known = first.split(',').all(|method| known_methods.contains(&method.to_ascii_uppercase().as_str()));
        if known && (!method_word || words.clone().next().is_none()) {
            return Err("Write uppercase methods followed by a host.".into());
        }
        let mut route = Route { blocked, websocket, ..Self::default() };
        let address = if method_word && words.clone().next().is_some() {
            route.methods = comma(first)?;
            words.next().unwrap()
        } else {
            first
        };
        let (hosts, paths) = address.find('/').map_or((address, ""), |i| address.split_at(i));
        route.hosts = comma(&hosts.to_ascii_lowercase())?;
        for host in &route.hosts {
            let name = host.strip_prefix("*.").unwrap_or(host);
            if host != "*"
                && (name.is_empty()
                    || name.split('.').any(str::is_empty)
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')))
            {
                return Err(format!("Invalid route host {host:?}."));
            }
        }
        if !paths.is_empty() {
            route.paths = split_paths(paths)
                .into_iter()
                .map(|path| if path == "/" { path } else { path.trim_end_matches('/').into() })
                .collect();
            for path in &route.paths {
                let mut segments = path.split('/').skip(1).peekable();
                while let Some(segment) = segments.next() {
                    if path != "/"
                        && (segment.is_empty()
                            || matches!(segment, "." | "..")
                            || segment == "**" && segments.peek().is_some()
                            || segment.contains('*') && !matches!(segment, "*" | "**")
                            || segment.contains(['?', '#', '=', '\\'])
                            || segment.chars().any(char::is_control))
                    {
                        return Err(format!("Invalid route path {path:?}."));
                    }
                }
            }
        }
        for word in words {
            let (key, value) = word.split_once('=').ok_or("Expected a protocol block such as graphql=query.")?;
            if route.graphql.is_some() || route.mcp.is_some() || route.body.is_some() || route.websocket.is_some() {
                return Err("Use a single protocol block per route.".into());
            }
            match key {
                "graphql" => {
                    let (operations, fields) = value.split_once(':').unwrap_or((value, "*"));
                    let operations = wild(operations)?;
                    if operations.iter().any(|op| !matches!(op.as_str(), "query" | "mutation" | "subscription")) {
                        return Err("Choose query, mutation, subscription or *.".into());
                    }
                    route.graphql = Some(Graphql { operations, fields: names(fields, false)? });
                }
                "mcp" => route.mcp = Some(Mcp { tools: names(value, true)? }),
                "body" => {
                    let places = split_paths(value);
                    if places.iter().any(|place| !pointer(place)) {
                        return Err("Enter valid JSON pointers after body=.".into());
                    }
                    route.body = Some(Places { places });
                }
                _ => return Err(format!("Unknown route qualifier {key:?}.")),
            }
        }
        for values in [&mut route.methods, &mut route.hosts, &mut route.paths] {
            values.sort_unstable();
            values.dedup();
        }
        Ok(route)
    }

    fn line(&self) -> String {
        let list = |v: &[String]| if v.is_empty() { "*".into() } else { v.join(",") };
        let mut out = String::new();
        if !self.methods.is_empty() {
            out.push_str(&format!("{} ", self.methods.join(",")));
        }
        out.push_str(&self.hosts.join(","));
        out.push_str(&self.paths.join(","));
        if let Some(g) = &self.graphql {
            out.push_str(&format!(" graphql={}", list(&g.operations)));
            if !g.fields.is_empty() {
                out.push_str(&format!(":{}", list(&g.fields)));
            }
        }
        if let Some(m) = &self.mcp {
            out.push_str(&format!(" mcp={}", list(&m.tools)));
        }
        if let Some(b) = &self.body {
            out.push_str(&format!(" body={}", b.places.join(",")));
        }
        if let Some(ws) = &self.websocket {
            out.push_str(&format!(" ws={}", serde_json::to_string(&ws.places).unwrap()));
        }
        if self.blocked {
            out.push_str("=blocked");
        }
        out
    }
}

fn comma(text: &str) -> Result<Vec<String>, String> {
    if text.split(',').any(str::is_empty) {
        return Err("A route list contains an empty item.".into());
    }
    let mut list: Vec<_> = text.split(',').map(str::to_string).collect();
    list.sort_unstable();
    list.dedup();
    Ok(list)
}

fn wild(text: &str) -> Result<Vec<String>, String> {
    if text == "*" { Ok(Vec::new()) } else { comma(text) }
}

fn names(text: &str, mcp: bool) -> Result<Vec<String>, String> {
    let names = wild(text)?;
    if names.iter().any(|name| {
        let base = name.strip_suffix('*').unwrap_or(name);
        base.is_empty()
            || !base.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || mcp && matches!(b, b'-' | b'.' | b'/'))
    }) {
        return Err("Enter names optionally ending in *.".into());
    }
    Ok(names)
}

fn split_paths(paths: &str) -> Vec<String> {
    paths.split(",/").enumerate().map(|(i, part)| if i == 0 { part.into() } else { format!("/{part}") }).collect()
}

fn pointer(value: &str) -> bool {
    value.starts_with('/')
        && !value.contains('=')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
        && value.split('~').skip(1).all(|part| part.starts_with(['0', '1']))
}

pub fn parse_routes(text: &str) -> Result<Value, String> {
    let mut routes = Vec::new();
    for (line, content) in text.lines().map(str::trim).enumerate() {
        if content.is_empty() {
            continue;
        }
        let route = Route::parse(content).map_err(|error| format!("Route {}: {error}", line + 1))?;
        if !routes.contains(&route) {
            routes.push(route);
        }
    }
    Ok(json!(routes))
}

pub fn display_routes(data: &Value) -> Result<String, String> {
    let routes: Vec<Route> = if data.is_null() {
        Vec::new()
    } else {
        serde_json::from_value(data.clone())
            .map_err(|_| "This credential uses route fields this client cannot edit.".to_string())?
    };
    Ok(routes.iter().map(Route::line).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_editor_preserves_structured_restrictions() {
        let input = "GET api.example.test/repos/demo/** graphql=query:issue\napi.example.test/post body=/key,/nested/token\nGET ws.example.test/ws ws=[{\"at\":\"/d/token\",\"when\":{\"op\":2}}]=blocked";
        let routes = parse_routes(input).unwrap();
        assert_eq!(routes[0]["graphql"]["fields"][0], "issue");
        assert_eq!(routes[2]["blocked"], true);
        assert_eq!(parse_routes(&display_routes(&routes).unwrap()).unwrap(), routes);
        assert!(parse_routes("GET").is_err());
        assert!(parse_routes("api.example.test/a/**/b").is_err());
        assert!(display_routes(&json!([{"hosts":["a.test"],"futureField":true}])).is_err());
    }
}
