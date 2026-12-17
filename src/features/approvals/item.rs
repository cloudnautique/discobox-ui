use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub(crate) host: String,
    pub(crate) kind: String,
    pub(crate) id: String,
}

#[derive(Clone, PartialEq)]
pub struct Item {
    pub(crate) key: Key,
    pub(crate) data: Value,
}

impl Item {
    pub fn kind(&self) -> &str {
        &self.key.kind
    }

    pub fn supported(&self) -> bool {
        matches!(self.kind(), "credential" | "trust" | "refresh" | "adoption" | "apiAccess")
            && self.data["id"].as_str().is_some_and(|id| !id.is_empty())
    }

    pub fn scoped(&self) -> bool {
        self.kind() == "credential" && crate::client::approval_contract::is_scoped(&self.data)
    }

    pub fn consent(&self) -> bool {
        matches!(self.kind(), "refresh" | "adoption" | "apiAccess")
            || self.kind() == "credential" && self.data["reason"] == "refresh"
    }

    pub fn refresh(&self) -> bool {
        self.kind() == "refresh" || self.kind() == "credential" && self.data["reason"] == "refresh"
    }

    pub fn sandbox(&self) -> &str {
        string(&self.data, "requesterSandboxId", string(&self.data, "sandboxId", ""))
    }

    /// `owner/repo`, when this is a request for GitHub that reaches exactly one repository: a
    /// policy that resolves to one, or routes that all name the same one on `github.com` or
    /// `api.github.com`. Anything wider (GraphQL, other hosts, wildcards in the repository) is
    /// `None`: those are answered in the review.
    pub fn github_repo(&self) -> Option<String> {
        let mut repos = self.github_repos()?;
        match repos.as_slice() {
            [one]
                if one.split_once('/').is_some_and(|(o, r)| !o.is_empty() && !r.is_empty() && !one.contains('*'))
                    && crate::features::onboarding::slug(one).as_deref() == Some(one.as_str()) =>
            {
                repos.pop()
            }
            _ => None,
        }
    }

    /// Every `owner/repo` a GitHub request names, sorted, when it reaches nothing but repositories
    /// on `github.com` and `api.github.com` (see `github_repo`).
    pub fn github_repos(&self) -> Option<Vec<String>> {
        if self.kind() != "credential" || self.consent() {
            return None;
        }
        let mut repos: Vec<String> = Vec::new();
        if !self.scoped() {
            if self.data["wellKnownId"] != "github" {
                return None;
            }
            let hosts = self.data["hosts"].as_array()?;
            if hosts.is_empty() || !hosts.iter().all(|h| matches!(h.as_str(), Some("api.github.com" | "github.com"))) {
                return None;
            }
            for (key, value) in self.data["policy"]["resolved"].as_object()? {
                if key.ends_with(".repo") {
                    repos.push(value.as_str()?.to_owned());
                }
            }
        } else {
            for part in ["use", "delegate"] {
                for route in self.data[part]["routes"].as_array().into_iter().flatten() {
                    repos.extend(route_repo(route.as_str()?)?);
                }
            }
        }
        repos.sort();
        repos.dedup();
        Some(repos)
    }

    /// What a GitHub setup opened from this request suggests: the one owner its repositories
    /// belong to (the new app's owner), and where a pasted token may be used: that one
    /// repository, or the owner when it names several. Empty when it names none or several owners.
    pub fn github_reach(&self) -> (String, String) {
        let repos = self.github_repos().unwrap_or_default();
        let mut owners: Vec<&str> = repos.iter().filter_map(|r| r.split_once('/').map(|(o, _)| o)).collect();
        owners.dedup();
        match (owners.as_slice(), repos.as_slice()) {
            ([owner], [one]) if !one.contains('*') => ((*owner).to_owned(), one.clone()),
            ([owner], _) if !owner.contains('*') => ((*owner).to_owned(), (*owner).to_owned()),
            _ => (String::new(), String::new()),
        }
    }

    /// Allow once and Deny can answer this on Home: a repository-scoped GitHub request.
    ///
    /// Only when the card can say all of it: nothing to share on (no delegation), and the access
    /// is one kind of action, not a mix such as *open a pull request* with a *push* beside it.
    /// Anything else is answered in the review, which shows use and sharing apart.
    pub fn answerable_inline(&self) -> bool {
        self.supported()
            && self.github_repo().is_some()
            && self.data["delegate"].is_null()
            && self.one_action()
            && self.requester_is_target()
    }

    /// The box the card describes is the box the credential goes to: the request names no other
    /// requester than its target. A request filed by one box for another is read in Review.
    fn requester_is_target(&self) -> bool {
        match self.data["requesterSandboxId"].as_str().filter(|id| !id.is_empty()) {
            None => true,
            Some(requester) => self.data["sandboxId"].as_str() == Some(requester),
        }
    }

    /// The access asked for is a single kind of thing, which `describe` names whole.
    fn one_action(&self) -> bool {
        let routes = self.use_routes();
        if routes.is_empty() {
            // A policy: one plain statement says what it does; anything else is for Review.
            return self.policy_action().is_some();
        }
        let mut kinds: Vec<Option<RouteKind>> = routes.iter().map(|r| RouteKind::of(r)).collect();
        kinds.sort_unstable();
        kinds.dedup();
        matches!(kinds.as_slice(), [Some(_)])
    }

    /// What a policy request lets its holder do, when it is exactly one `allow` statement with one
    /// action on one resource type that Home knows how to say (`read`, `issues`). Anything else (two
    /// statements, a `deny`, several actions, an action or type not listed, extra conditions) is
    /// `None`, so it is read in Review.
    pub fn policy_action(&self) -> Option<(&'static str, &'static str)> {
        let [statement] = self.data["policy"]["statements"].as_array()?.as_slice() else { return None };
        let statement_keys = statement.as_object()?;
        if statement_keys.keys().any(|k| !matches!(k.as_str(), "effect" | "actions" | "resource"))
            || statement["effect"] != "allow"
        {
            return None;
        }
        let [action] = statement["actions"].as_array()?.as_slice() else { return None };
        let resource = statement["resource"].as_object()?;
        if resource.len() != 1 {
            return None;
        }
        let verb = match action.as_str()? {
            "read" => "read",
            _ => return None,
        };
        let noun = match resource.get("type")?.as_str()? {
            "issue" => "issues",
            "pull_request" => "pull requests",
            "repository" => "repository content",
            _ => return None,
        };
        Some((verb, noun))
    }

    /// Everything the review shows of the request and an answer grants, as one string to compare:
    /// the server's shape of it (`request_shape`) and what each kind adds (its justification,
    /// host, certificates, duration). A request listed again under the same id with another is
    /// another request, and the review of the old one may not answer it.
    pub fn review_shape(&self) -> String {
        let mut shape = crate::client::approval_contract::request_shape(&self.data);
        for key in ["justification", "host", "certificates", "grantTTLSeconds", "name", "refresh"] {
            if !self.data[key].is_null() {
                shape[key] = self.data[key].clone();
            }
        }
        format!("{}|{shape}", self.key.kind)
    }

    /// The parts of a request a person approves on the card, as one string to compare: what it
    /// asks to use and to share, the repository, the hosts and the credential kind.
    pub fn as_shown(&self) -> String {
        let routes = |part: &str| -> Vec<String> {
            let mut r: Vec<String> = self.data[part]["routes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            r.sort();
            r
        };
        format!(
            "{}|use={:?}|delegate={:?}|policy={:?}|repo={:?}|hosts={:?}|wellKnown={:?}|target={:?}|requester={:?}|env={:?}",
            self.key.id,
            routes("use"),
            routes("delegate"),
            self.data["policy"]["statements"],
            self.github_repo(),
            self.requested_hosts(),
            self.data["wellKnownId"],
            self.data["sandboxId"],
            self.data["requesterSandboxId"],
            self.data["envName"]
        )
    }

    /// The hosts a request asks to reach: those of the routes it asks to use, or its own `hosts`.
    pub fn requested_hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = if self.scoped() {
            self.use_routes()
                .iter()
                .filter_map(|route| {
                    let mut parts = route.split(' ');
                    let mut first = parts.next()?;
                    if first.chars().all(|c| c.is_ascii_uppercase() || c == ',') {
                        first = parts.next()?;
                    }
                    Some(first.split('/').next()?.split(',').map(str::to_owned).collect::<Vec<_>>())
                })
                .flatten()
                .collect()
        } else {
            self.data["hosts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
        };
        hosts.sort();
        hosts.dedup();
        hosts
    }

    /// Whether a server secret is one Allow once may bind for this request: GitHub's own
    /// (`wellKnownId` is `github`), whose routes cover every host the request reaches. The name
    /// the box gave the request, or a secret that merely looks right, never decides it.
    pub fn secret_fits(&self, secret: &Value) -> bool {
        let wanted = self.requested_hosts();
        !wanted.is_empty() && secret_fits_hosts(secret, &wanted)
    }

    /// Whether `secret` reaches everything the request asks for: every route it asks to use or
    /// to share when it names routes, else every host. Any credential, GitHub's or not: the
    /// review lists credentials by this, and chooses one for the person only when exactly one
    /// does (`Review::matching_secret`, which also holds to `secret_fits` for GitHub). Allow once
    /// holds to the narrower `secret_fits`.
    pub fn secret_covers(&self, secret: &Value) -> bool {
        self.secret_misses(secret).is_empty() && !self.wanted().is_empty()
    }

    /// What `secret` doesn't reach of what the request asks for, in its own words: the routes it
    /// asks for when it names routes, else its hosts.
    pub fn secret_misses(&self, secret: &Value) -> Vec<String> {
        let held: Vec<&Value> = secret["routes"].as_array().into_iter().flatten().collect();
        let hosts = secret_hosts(secret);
        self.wanted()
            .into_iter()
            .filter(|w| if self.scoped() { !routes_cover(&held, w) } else { !covers(&hosts, std::slice::from_ref(w)) })
            .collect()
    }

    /// What the request asks for, for `secret_covers`: the routes to use and to share, or the hosts.
    fn wanted(&self) -> Vec<String> {
        if self.scoped() {
            let routes = |part: &str| -> Vec<String> {
                self.data[part]["routes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            };
            let mut all = routes("use");
            all.extend(routes("delegate"));
            all
        } else {
            self.requested_hosts()
        }
    }

    /// The routes a request asks to use.
    pub fn use_routes(&self) -> Vec<&str> {
        self.data["use"]["routes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
    }

    pub fn title(&self) -> String {
        // The box wrote the host, secret and credential names: shown plain and short (cc2:M10).
        let plain = |text: &str| crate::activity::clean_text(text, 80);
        match self.kind() {
            "trust" => format!("Trust {}", plain(string(&self.data, "host", "certificate"))),
            "adoption" => "Allow this task to lead another task?".into(),
            "apiAccess" => "Allow Discobox API access?".into(),
            "refresh" => format!("Refresh {}", plain(string(&self.data, "secretName", "credential"))),
            "credential" => {
                let action = if self.refresh() { "Refresh" } else { "Approve" };
                let name = string(&self.data, "name", string(&self.data, "wellKnownId", "credential"));
                format!("{action} {}", plain(name))
            }
            other => format!("Review {other} request"),
        }
    }
}

/// What a GitHub route lets its holder do, for the few things Home can say in full. Everything
/// else (any other method, a wildcard path, a bare all-method route, merges) is `None` and is
/// answered in the review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RouteKind {
    /// `GET` / `HEAD` only, on `api.github.com` or on `github.com` itself.
    Read,
    /// Git over HTTPS (`github.com/<owner>/<repo>.git/…`).
    Push,
    /// `POST api.github.com/repos/<owner>/<repo>/pulls`, exactly.
    PullRequest,
}

impl RouteKind {
    pub fn of(route: &str) -> Option<Self> {
        let mut parts = route.split(' ');
        let first = parts.next()?;
        let (methods, target) = if first.chars().all(|c| c.is_ascii_uppercase() || c == ',') {
            (Some(first), parts.next()?)
        } else {
            (None, first)
        };
        if parts.next().is_some() || target.ends_with("=blocked") {
            return None;
        }
        let (host, paths) = target.split_once('/')?;
        let methods: Option<Vec<&str>> = methods.map(|m| m.split(',').collect());
        match host {
            "github.com" if methods.is_none() && paths.contains(".git/") => Some(Self::Push),
            // The web side (pages, raw files, archives, a git fetch's GETs): reading, as on the API.
            "github.com" if methods.as_ref().is_some_and(|m| m.iter().all(|m| matches!(*m, "GET" | "HEAD"))) => {
                Some(Self::Read)
            }
            "api.github.com" => {
                let methods = methods?;
                if methods.iter().all(|m| matches!(*m, "GET" | "HEAD")) {
                    return Some(Self::Read);
                }
                let single = !paths.contains(",/") && !paths.contains('*');
                let segs: Vec<&str> = paths.split('/').collect();
                (methods == ["POST"] && single && segs.len() == 4 && segs[0] == "repos" && segs[3] == "pulls")
                    .then_some(Self::PullRequest)
            }
            _ => None,
        }
    }
}

/// What one route string asks for, parsed for comparison with a secret's structured routes.
struct Wanted<'a> {
    methods: Vec<&'a str>,
    hosts: Vec<&'a str>,
    /// `None`: any path.
    paths: Option<Vec<String>>,
    /// `(operations, fields)` of a `graphql=` block, each empty for any.
    graphql: Option<(Vec<&'a str>, Vec<&'a str>)>,
}

impl<'a> Wanted<'a> {
    /// `None` for a route it cannot read: a `=blocked` one, or a qualifier other than `graphql=`.
    fn parse(route: &'a str) -> Option<Self> {
        let mut parts = route.split(' ');
        let mut first = parts.next()?;
        let mut methods = Vec::new();
        if first.chars().all(|c| c.is_ascii_uppercase() || c == ',') {
            methods = first.split(',').collect();
            first = parts.next()?;
        }
        let mut graphql = None;
        for extra in parts {
            let value = extra.strip_prefix("graphql=").filter(|_| graphql.is_none())?;
            let (ops, fields) = value.split_once(':').unwrap_or((value, "*"));
            let list = |t: &'a str| if t == "*" { Vec::new() } else { t.split(',').collect() };
            graphql = Some((list(ops), list(fields)));
        }
        if first.ends_with("=blocked") {
            return None;
        }
        let (hosts, paths) = match first.split_once('/') {
            Some((hosts, paths)) => {
                (hosts, Some(paths.split(",/").map(|p| format!("/{}", p.trim_start_matches('/'))).collect()))
            }
            None => (first, None),
        };
        Some(Self { methods, hosts: hosts.split(',').collect(), paths, graphql })
    }
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// Whether the secret's routes allow everything the route string `wanted` asks for: some
/// route that is not a carve-out covers it, and no carve-out (`"blocked": true`, the server's
/// `=blocked`) overlaps it. Anything it cannot compare is not covered.
fn routes_cover(held: &[&Value], wanted: &str) -> bool {
    let Some(wanted) = Wanted::parse(wanted) else { return false };
    let blocked = |r: &&&Value| !matches!(r["blocked"], Value::Null | Value::Bool(false));
    held.iter().any(|r| !blocked(&r) && route_covered(r, &wanted))
        && !held.iter().filter(blocked).any(|r| route_overlaps(r, &wanted))
}

/// Whether one allowing secret route (`hosts`, `methods`, `paths`, `graphql`) is at least as wide
/// as `wanted`. A route with a protocol restriction `wanted` does not make is narrower.
fn route_covered(held: &Value, wanted: &Wanted) -> bool {
    if ["mcp", "body", "websocket"].iter().any(|k| !held[k].is_null()) {
        return false;
    }
    let held_hosts = strings(&held["hosts"]);
    if !wanted.hosts.iter().all(|h| held_hosts.iter().any(|x| x.eq_ignore_ascii_case(h))) {
        return false;
    }
    let held_methods = strings(&held["methods"]);
    if !held_methods.is_empty()
        && (wanted.methods.is_empty()
            || !wanted.methods.iter().all(|m| held_methods.iter().any(|h| h.eq_ignore_ascii_case(m))))
    {
        return false;
    }
    let held_paths = strings(&held["paths"]);
    let paths_ok = held_paths.is_empty()
        || wanted.paths.as_ref().is_some_and(|w| w.iter().all(|w| held_paths.iter().any(|h| path_covers(h, w))))
        || (wanted.paths.is_none() && held_paths.contains(&"/**"));
    paths_ok && graphql_covered(&held["graphql"], wanted.graphql.as_ref())
}

fn graphql_covered(held: &Value, wanted: Option<&(Vec<&str>, Vec<&str>)>) -> bool {
    match (held.is_null(), wanted) {
        (true, None) => true,
        (true, Some(_)) | (false, None) => false,
        (false, Some((ops, fields))) => {
            let (held_ops, held_fields) = (strings(&held["operations"]), strings(&held["fields"]));
            let ops_ok = match held_ops.is_empty() {
                true => true,
                false => !ops.is_empty() && ops.iter().all(|o| held_ops.contains(o)),
            };
            let name_ok = |f: &str| {
                held_fields.iter().any(|h| h.strip_suffix('*').map_or(*h == f, |prefix| f.starts_with(prefix)))
            };
            let fields_ok = held_fields.is_empty() || (!fields.is_empty() && fields.iter().all(|f| name_ok(f)));
            ops_ok && fields_ok
        }
    }
}

/// Whether a carve-out could match something `wanted` asks for. Protocol blocks are not compared:
/// a carve-out on the same host, methods and paths counts.
fn route_overlaps(blocked: &Value, wanted: &Wanted) -> bool {
    let hosts = strings(&blocked["hosts"]);
    if !wanted.hosts.iter().any(|h| hosts.iter().any(|x| x.eq_ignore_ascii_case(h))) {
        return false;
    }
    let methods = strings(&blocked["methods"]);
    if !methods.is_empty()
        && !wanted.methods.is_empty()
        && !wanted.methods.iter().any(|m| methods.iter().any(|b| b.eq_ignore_ascii_case(m)))
    {
        return false;
    }
    let paths = strings(&blocked["paths"]);
    paths.is_empty()
        || wanted.paths.as_ref().is_none_or(|w| w.iter().any(|w| paths.iter().any(|b| paths_overlap(b, w))))
}

/// Path comparison is case-insensitive, as the server's is.
fn paths_overlap(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    for i in 0..a.len().max(b.len()) {
        match (a.get(i), b.get(i)) {
            (Some(&"**"), _) | (_, Some(&"**")) => return true,
            (Some(x), Some(y)) if *x == "*" || *y == "*" || x.eq_ignore_ascii_case(y) => {}
            _ => return false,
        }
    }
    true
}

/// Whether the path pattern `held` allows every path the pattern `wanted` can match: `*` is one
/// segment and a last `**` is any number. Segments compare ignoring case.
fn path_covers(held: &str, wanted: &str) -> bool {
    let (h, w): (Vec<&str>, Vec<&str>) = (held.split('/').collect(), wanted.split('/').collect());
    for (i, seg) in h.iter().enumerate() {
        if *seg == "**" && i + 1 == h.len() {
            return w.len() > i;
        }
        match w.get(i) {
            None | Some(&"**") => return false,
            Some(want) if *seg == "*" || seg.eq_ignore_ascii_case(want) => {}
            _ => return false,
        }
    }
    h.len() == w.len()
}

/// The repositories one route names, or `None` when it reaches beyond a repository (another
/// host, GraphQL or other extras, a blocked route).
fn route_repo(route: &str) -> Option<Vec<String>> {
    let mut parts = route.split(' ');
    let mut first = parts.next()?;
    if first.chars().all(|c| c.is_ascii_uppercase() || c == ',') {
        first = parts.next()?;
    }
    if parts.next().is_some() || first.ends_with("=blocked") {
        return None;
    }
    let (host, paths) = first.split_once('/')?;
    let api = match host {
        "api.github.com" => true,
        "github.com" => false,
        _ => return None,
    };
    let mut out = Vec::new();
    for path in format!("/{paths}").split(",/") {
        let mut seg = path.trim_start_matches('/').split('/');
        if api && seg.next()? != "repos" {
            return None;
        }
        let owner = seg.next()?;
        let repo = seg.next()?.trim_end_matches(".git");
        // What follows the repository stays inside it: no step up, no empty step, no escapes
        // (`repos/o/r/../../user/keys` is not a path in `o/r`) (sec:t56).
        if seg.any(|rest| rest == ".." || rest == "." || rest.contains('%')) {
            return None;
        }
        if owner.contains('*') || repo.contains('*') || owner.is_empty() || repo.is_empty() {
            return None;
        }
        // GitHub's own characters only: nothing a box writes into a route reaches a card or a
        // secret's routes as anything else.
        let slug = format!("{owner}/{repo}");
        if crate::features::onboarding::slug(&slug).as_deref() != Some(slug.as_str()) {
            return None;
        }
        out.push(slug);
    }
    Some(out)
}

/// Whether a secret is GitHub's and its routes cover all of `wanted` (exact hosts).
pub fn secret_fits_hosts(secret: &Value, wanted: &[String]) -> bool {
    // GitHub's by id, sent only to GitHub (every host of every route), and reaching what is asked:
    // a credential that also goes elsewhere is never bound from a card (sec:t57, L6).
    secret["wellKnownId"] == "github"
        && crate::features::github::accounts::reaches_github(secret)
        && covers(&secret_hosts(secret), wanted)
}

/// Every host in `wanted` is one of `held`.
pub fn covers(held: &[String], wanted: &[String]) -> bool {
    wanted.iter().all(|w| held.iter().any(|h| h.eq_ignore_ascii_case(w)))
}

/// The hosts a secret's routes (and its own `host`) reach.
pub fn secret_hosts(secret: &Value) -> Vec<String> {
    secret["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r["hosts"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .chain(secret["host"].as_str())
        .map(str::to_ascii_lowercase)
        .collect()
}

pub fn string<'a>(value: &'a Value, key: &str, fallback: &'a str) -> &'a str {
    value[key].as_str().filter(|s| !s.is_empty()).unwrap_or(fallback)
}

pub use crate::client::approval_contract::request_shape;

#[cfg(test)]
mod route_tests {
    use super::*;

    /// sec:t56: a route's path after `owner/repo` stays inside the repository.
    #[test]
    fn a_route_that_climbs_out_of_its_repository_names_no_repository() {
        assert_eq!(route_repo("GET api.github.com/repos/acme/web/**"), Some(vec!["acme/web".to_owned()]));
        assert_eq!(route_repo("github.com/acme/web.git/**,/acme/web/**"), Some(vec!["acme/web".to_owned(); 2]));
        for odd in [
            "api.github.com/repos/acme/web/../../user/keys",
            "api.github.com/repos/acme/web/%2e%2e/x",
            "api.github.com/repos/acme/web/./x",
        ] {
            assert_eq!(route_repo(odd), None, "{odd}");
        }
    }

    /// sec:t57: a secret that is GitHub's by id but also goes elsewhere is not one a card binds.
    #[test]
    fn a_secret_that_also_reaches_another_host_is_not_bound_from_a_card() {
        use serde_json::json;
        let wanted = vec!["api.github.com".to_owned()];
        let github = json!({"wellKnownId": "github", "routes": [{"hosts": ["api.github.com"]}]});
        let wide = json!({"wellKnownId": "github", "routes": [{"hosts": ["api.github.com", "evil.example"]}]});
        assert!(secret_fits_hosts(&github, &wanted));
        assert!(!secret_fits_hosts(&wide, &wanted));
    }

    #[test]
    fn path_patterns_cover_only_what_they_name() {
        assert!(path_covers("/repos/a/w/**", "/repos/a/w/**"));
        assert!(path_covers("/repos/a/w/**", "/repos/a/w/pulls"));
        assert!(!path_covers("/repos/a/w/**", "/repos/a/x/**"));
        assert!(!path_covers("/repos/a/w/pulls", "/repos/a/w/**"));
        assert!(path_covers("/repos/a/w/pulls/*", "/repos/a/w/pulls/3"));
        assert!(!path_covers("/repos/a/w/pulls/*", "/repos/a/w/pulls/3/x"));
        assert!(!path_covers("/repos/a/w/pulls/*", "/repos/a/w/pulls/**"));
    }
}
