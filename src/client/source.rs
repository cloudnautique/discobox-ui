//! A repository for a new box, read and pinned the way `discobox run SOURCE` does: the source is
//! `LOCATION[@REF][//PATH]`, where LOCATION is a repository URL or GitHub `OWNER/REPO`, and the
//! create request names the commit the ref resolved to (`config.source`, `GitSource`).

use serde_json::{Value, json};
use std::process::{Command, Stdio};

/// A repository named by the Repository field, before anything is asked of the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub url: String,
    pub reference: Option<String>,
    /// `//PATH`: the directory of the repository the harness starts in.
    pub path: Option<String>,
}

/// What `git ls-remote` resolved a ref to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pinned {
    pub commit: String,
    pub name: Option<String>,
    pub kind: &'static str,
    pub default_branch: Option<String>,
}

const NOT_A_REPOSITORY: &str = "Enter a Git URL or owner/repo. Rune can’t send a folder from this computer yet.";

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Read the Repository field. Pure: it names the repository, it does not reach it.
pub fn parse(input: &str) -> Result<Repository, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a repository.".into());
    }
    if input.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("A repository can’t contain spaces. Use owner/repo or a Git URL.".into());
    }
    // `//PATH` comes after everything else, and is the only `//` outside a scheme.
    let scheme_end = input.find("://").map_or(0, |at| at + 3);
    let (location, path) = match input[scheme_end..].find("//") {
        Some(at) => {
            let (head, tail) = input.split_at(scheme_end + at);
            (head, Some(tail[2..].trim_matches('/').to_string()).filter(|p| !p.is_empty()))
        }
        None => (input, None),
    };
    if let Some(path) = &path
        && path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("The folder after // must be a path inside the repository.".into());
    }
    let (location, reference) = split_reference(location, scheme_end);
    if reference.as_deref().is_some_and(|r| r.is_empty() || r.starts_with('-') || r.contains("..")) {
        return Err("The branch, tag or commit after @ isn’t valid.".into());
    }
    let url = normalize(location)?;
    Ok(Repository { url, reference, path })
}

/// `@REF` sits in the repository path, never in `user@host`. A branch may contain `/`.
fn split_reference(location: &str, scheme_end: usize) -> (&str, Option<String>) {
    let search_from = if scheme_end > 0 {
        // Past the authority, so `https://user@host/...` keeps its user.
        location[scheme_end..].find('/').map_or(location.len(), |at| scheme_end + at)
    } else {
        scp_colon(location).unwrap_or_default()
    };
    match location[search_from..].find('@') {
        Some(at) => (&location[..search_from + at], Some(location[search_from + at + 1..].to_string())),
        None => (location, None),
    }
}

/// The colon of `user@host:path`, which has no scheme and no `/` before it.
fn scp_colon(location: &str) -> Option<usize> {
    let colon = location.find(':')?;
    (!location[..colon].contains('/') && colon > 1).then_some(colon)
}

fn normalize(location: &str) -> Result<String, String> {
    if location.starts_with(['/', '.', '~', '\\'])
        || location.starts_with("file:")
        || location.as_bytes().get(1) == Some(&b':') && location.contains('\\')
    {
        return Err(NOT_A_REPOSITORY.into());
    }
    if let Some(at) = location.find("://") {
        let (scheme, rest) = (&location[..at], &location[at + 3..]);
        return match scheme {
            "https" | "http" | "ssh" | "git"
                if rest.split('/').next().is_some_and(|host| !host.is_empty()) && rest.contains('/') =>
            {
                Ok(location.to_string())
            }
            "https" | "http" | "ssh" | "git" => Err("The repository URL needs a host and a path.".into()),
            _ => Err(format!("Rune can’t read {scheme}:// repositories. Use https, ssh or owner/repo.")),
        };
    }
    if let Some(colon) = scp_colon(location) {
        // scp-style `git@host:owner/repo` is spelled as the ssh:// URL the API stores.
        let (authority, remote) = (&location[..colon], &location[colon + 1..]);
        let host = authority.rsplit('@').next().unwrap_or(authority);
        if host.is_empty() || remote.is_empty() || authority.contains('/') {
            return Err("An ssh repository needs a host and a path, like git@github.com:owner/repo.".into());
        }
        let remote = if remote.starts_with('/') {
            remote.to_string()
        } else if remote.starts_with('~')
            || matches!(host.to_ascii_lowercase().as_str(), "github.com" | "gitlab.com" | "bitbucket.org")
        {
            format!("/{remote}")
        } else {
            format!("/~/{remote}")
        };
        return Ok(format!("ssh://{authority}{remote}"));
    }
    // GitHub shorthand: `owner/repo` or `github.com/owner/repo`.
    let parts: Vec<&str> = location.split('/').collect();
    let parts = match parts.as_slice() {
        ["github.com", owner, repo] | [owner, repo] => [*owner, *repo],
        _ => return Err(NOT_A_REPOSITORY.into()),
    };
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !valid_segment(parts[0]) || !valid_segment(repo) {
        return Err(NOT_A_REPOSITORY.into());
    }
    Ok(format!("https://github.com/{}/{repo}.git", parts[0]))
}

impl Repository {
    /// The repository's name: its last path segment without `.git`.
    pub fn name(&self) -> String {
        let path = self.url.split_once("://").map_or(self.url.as_str(), |(_, rest)| rest);
        let last = path.rsplit('/').next().unwrap_or("");
        last.strip_suffix(".git").unwrap_or(last).to_string()
    }

    /// Where the box puts it: `/workspace/<name>`, as `discobox run` places a remote source.
    pub fn directory(&self) -> String {
        let slug = slugify(&self.name());
        format!("/workspace/{}", if slug.is_empty() { "source" } else { &slug })
    }
}

/// Lowercase alphanumerics and dashes, at most 63 bytes, no leading or trailing dash.
pub fn slugify(value: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in value.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
        if out.len() >= 63 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

/// `config.source`: exactly the fields `discobox run` files for a remote primary source. The
/// server picks the slug and records that the source is delivered through the pool's cache.
pub fn source_json(repository: &Repository, pinned: &Pinned) -> Value {
    let directory = repository.directory();
    let working = match &repository.path {
        Some(path) => format!("{directory}/{path}"),
        None => directory.clone(),
    };
    let mut checkout = json!({ "commit": pinned.commit, "refType": pinned.kind });
    if let Some(name) = &pinned.name {
        checkout["refName"] = json!(name);
    }
    let mut source = json!({
        "kind": "git",
        "url": repository.url,
        "checkout": checkout,
        "workspace": { "mode": "clean" },
        "destination": { "directory": directory, "workingDirectory": working },
    });
    if let Some(branch) = &pinned.default_branch {
        source["defaultBranch"] = json!(branch);
    }
    source
}

/// `ls-remote --symref` for the ref, pinned the way the CLI does: the ref itself, `refs/heads/` and
/// `refs/tags/` when one was named, and the remote's HEAD for its default branch.
pub fn resolve(repository: &Repository) -> Result<Pinned, String> {
    resolve_url(&repository.url, repository.reference.as_deref())
}

pub fn resolve_url(url: &str, reference: Option<&str>) -> Result<Pinned, String> {
    let explicit = reference.is_some();
    let reference = reference.unwrap_or("HEAD");
    let mut refs = vec![reference.to_string()];
    if explicit {
        refs.push(format!("refs/heads/{reference}"));
        refs.push(format!("refs/tags/{reference}"));
    }
    if reference != "HEAD" {
        refs.push("HEAD".into());
    }
    let mut command = Command::new("git");
    command
        .args(["ls-remote", "--symref", "--", url])
        .args(&refs)
        // Git never asks: a prompt would hang a worker with nothing on screen to explain it.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_ASKPASS", "")
        .stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let output = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Rune needs Git installed to read a repository. Install Git and try again.".to_string()
        } else {
            format!("Couldn’t run Git: {e}")
        }
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(describe_failure(url, &stderr));
    }
    parse_ls_remote(&String::from_utf8_lossy(&output.stdout), reference, explicit)
}

/// What a failed `ls-remote` means for the person: a repository that isn't there, one that needs
/// a sign-in, or something else. Git says "not found" outright for some hosts; GitHub answers a
/// missing repository and a private one the same way (a refused sign-in), so for it the message
/// names both, leading with the one a new repository usually is.
fn describe_failure(url: &str, stderr: &str) -> String {
    // The address comes from a proposal or a manifest: it may carry a token as userinfo or query.
    let shown = crate::diag::redact_url(url);
    let url = shown.as_str();
    let lower = stderr.to_lowercase();
    let github = url.contains("github.com");
    let name = url
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit("github.com")
        .next()
        .map(|rest| rest.trim_start_matches(['/', ':']))
        .filter(|rest| github && !rest.is_empty())
        .unwrap_or(url);
    let missing = lower.contains("not found") || lower.contains("does not exist") || lower.contains("error: 404");
    // GitHub says "not found" for a private repository this computer can't see, too.
    if missing && !github {
        return format!("{name} doesn’t exist. Create it or drop it from the proposal.");
    }
    let needs_sign_in = lower.contains("could not read username")
        || lower.contains("authentication failed")
        || lower.contains("terminal prompts disabled");
    if (needs_sign_in || missing) && github {
        return format!(
            "{name} doesn’t exist on GitHub, or it’s private and Git on this computer can’t sign in to it. \
             Create it or drop it from the proposal."
        );
    }
    let why = stderr.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("it didn’t answer");
    let tail = if needs_sign_in { " Git on this computer must be able to sign in to it." } else { "" };
    format!("Couldn’t read {url}: {}.{tail}", redact(why))
}

/// Drop a password or token Git echoed from a URL.
fn redact(line: &str) -> String {
    line.split(' ')
        .map(|word| match (word.find("://"), word.find('@')) {
            (Some(scheme), Some(at)) if at > scheme => format!("{}<redacted>{}", &word[..scheme + 3], &word[at..]),
            _ => word.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_ls_remote(out: &str, reference: &str, explicit: bool) -> Result<Pinned, String> {
    let matches = |name: &str| name == reference || name.ends_with(&format!("/{reference}"));
    let (mut commit, mut symbolic, mut default_branch) = (None::<String>, None::<String>, None::<String>);
    for line in out.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["ref:", target, name] => {
                if *name == "HEAD" {
                    default_branch = target.strip_prefix("refs/heads/").map(str::to_string);
                }
                if symbolic.is_none() && matches(name) {
                    symbolic = Some((*target).to_string());
                }
            }
            [sha, name] if commit.is_none() && sha.len() == 40 && matches(name) => commit = Some((*sha).to_string()),
            _ => {}
        }
    }
    let commit = commit.ok_or_else(|| format!("The repository has no “{reference}”."))?;
    let has = |name: &str| out.lines().any(|l| l.split_whitespace().nth(1) == Some(name));
    let (name, kind) = if let Some(target) = &symbolic {
        (target.strip_prefix("refs/heads/").map(str::to_string), "branch")
    } else if !explicit {
        (None, "commit")
    } else if has(&format!("refs/heads/{reference}")) {
        (Some(reference.to_string()), "branch")
    } else if has(&format!("refs/tags/{reference}")) {
        (Some(reference.to_string()), "tag")
    } else {
        (None, "commit")
    };
    Ok(Pinned { commit, name, kind, default_branch })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(url: &str, reference: Option<&str>, path: Option<&str>) -> Repository {
        Repository { url: url.into(), reference: reference.map(Into::into), path: path.map(Into::into) }
    }

    #[test]
    fn a_failure_never_shows_the_token_in_the_address() {
        for url in ["https://user:tok3n@git.example/x.git", "https://git.example/x.git?access_token=tok3n"] {
            let said = describe_failure(url, "fatal: unable to access: Could not resolve host");
            assert!(!said.contains("tok3n"), "{said}");
            assert!(said.contains("git.example/x.git"), "{said}");
        }
    }

    #[test]
    fn reads_the_cli_source_forms() {
        let gh = "https://github.com/acme/discobox-ui.git";
        assert_eq!(parse("acme/discobox-ui"), Ok(repo(gh, None, None)));
        assert_eq!(parse(" github.com/acme/discobox-ui "), Ok(repo(gh, None, None)));
        assert_eq!(parse("acme/discobox-ui.git@v1.2"), Ok(repo(gh, Some("v1.2"), None)));
        assert_eq!(parse("acme/discobox-ui@feature/x//docs/ux"), Ok(repo(gh, Some("feature/x"), Some("docs/ux"))));
        assert_eq!(parse("acme/discobox-ui//docs"), Ok(repo(gh, None, Some("docs"))));
        assert_eq!(
            parse("https://example.com/a/b.git@main"),
            Ok(repo("https://example.com/a/b.git", Some("main"), None))
        );
        assert_eq!(
            parse("https://user@example.com/a/b//sub"),
            Ok(repo("https://user@example.com/a/b", None, Some("sub")))
        );
        assert_eq!(parse("git@github.com:o/r.git@dev"), Ok(repo("ssh://git@github.com/o/r.git", Some("dev"), None)));
        assert_eq!(parse("me@host.example:team/r"), Ok(repo("ssh://me@host.example/~/team/r", None, None)));
        assert_eq!(parse("ssh://git@host.example/o/r.git"), Ok(repo("ssh://git@host.example/o/r.git", None, None)));
    }

    #[test]
    fn refuses_what_a_server_cannot_reach() {
        for bad in [
            "",
            "  ",
            "./app",
            "/home/me/app",
            "~/app",
            "file:///tmp/app",
            "C:\\src\\app",
            "ftp://x/y",
            "a b/c",
            "one",
            "a/b/c",
            "o/r@",
            "o/r@-x",
            "o/r//../x",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn places_the_repository_by_name() {
        let r = repo("https://github.com/o/My.Repo_x.git", None, Some("a/b"));
        assert_eq!((r.name().as_str(), r.directory().as_str()), ("My.Repo_x", "/workspace/my-repo-x"));
        assert_eq!(repo("https://h/___.git", None, None).directory(), "/workspace/source");
        let source = source_json(
            &r,
            &Pinned {
                commit: "a".repeat(40),
                name: Some("main".into()),
                kind: "branch",
                default_branch: Some("main".into()),
            },
        );
        assert_eq!(
            source,
            json!({
                "kind": "git",
                "url": "https://github.com/o/My.Repo_x.git",
                "defaultBranch": "main",
                "checkout": {"commit": "a".repeat(40), "refType": "branch", "refName": "main"},
                "workspace": {"mode": "clean"},
                "destination": {"directory": "/workspace/my-repo-x", "workingDirectory": "/workspace/my-repo-x/a/b"},
            })
        );
    }

    #[test]
    fn a_missing_repository_is_told_apart_from_a_failed_sign_in() {
        let gh = "fatal: could not read Username for 'https://github.com': terminal prompts disabled";
        let url = "https://github.com/discobox-ai/test-manager-config.git";
        assert_eq!(
            describe_failure(url, gh),
            "discobox-ai/test-manager-config doesn’t exist on GitHub, or it’s private and Git on this computer \
             can’t sign in to it. Create it or drop it from the proposal."
        );
        // GitHub's "not found" is also what a private repository answers: never a flat "doesn't exist".
        assert_eq!(
            describe_failure(url, "remote: Repository not found.\nfatal: repository 'x' not found"),
            describe_failure(url, gh)
        );
        assert_eq!(
            describe_failure("https://git.example/x.git", "fatal: repository 'x' not found"),
            "https://git.example/x.git doesn’t exist. Create it or drop it from the proposal."
        );
        let other = describe_failure("https://git.example/x.git", "fatal: unable to access: Could not resolve host");
        assert!(other.starts_with("Couldn’t read https://git.example/x.git: fatal: unable to access"), "{other}");
    }

    #[test]
    fn pins_what_ls_remote_says() {
        let sha = |c: char| c.to_string().repeat(40);
        let head = format!("ref: refs/heads/trunk\tHEAD\n{}\tHEAD\n", sha('1'));
        assert_eq!(
            parse_ls_remote(&head, "HEAD", false),
            Ok(Pinned {
                commit: sha('1'),
                name: Some("trunk".into()),
                kind: "branch",
                default_branch: Some("trunk".into())
            })
        );
        let tag = format!("{}\trefs/tags/v1\nref: refs/heads/trunk\tHEAD\n{}\tHEAD\n", sha('2'), sha('1'));
        assert_eq!(
            parse_ls_remote(&tag, "v1", true),
            Ok(Pinned { commit: sha('2'), name: Some("v1".into()), kind: "tag", default_branch: Some("trunk".into()) })
        );
        let branch = format!("{}\trefs/heads/dev\nref: refs/heads/trunk\tHEAD\n{}\tHEAD\n", sha('3'), sha('1'));
        assert_eq!(parse_ls_remote(&branch, "dev", true).unwrap().kind, "branch");
        // HEAD, asked for beside an explicit ref, is no answer for that ref.
        assert!(parse_ls_remote(&head, "nope", true).is_err());
    }

    #[test]
    fn resolves_against_a_local_repository() {
        let git = |dir: &std::path::Path, args: &[&str]| {
            let out = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "init.defaultBranch=main"])
                .args(args)
                .current_dir(dir)
                .output()
                .expect("git");
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "."]);
        git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "one"]);
        let first = git(dir.path(), &["rev-parse", "HEAD"]);
        git(dir.path(), &["tag", "v1"]);
        git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "two"]);
        let second = git(dir.path(), &["rev-parse", "HEAD"]);
        let url = dir.path().to_str().unwrap();

        let head = resolve_url(url, None).unwrap();
        assert_eq!((head.commit, head.name.as_deref(), head.kind), (second.clone(), Some("main"), "branch"));
        let tag = resolve_url(url, Some("v1")).unwrap();
        assert_eq!((tag.commit, tag.name.as_deref(), tag.kind), (first, Some("v1"), "tag"));
        assert_eq!(tag.default_branch.as_deref(), Some("main"));
        let missing = resolve_url(url, Some("nope")).unwrap_err();
        assert!(missing.contains("no “nope”"), "{missing}");
        let unreachable = resolve_url(&format!("{url}-missing"), None).unwrap_err();
        assert!(unreachable.starts_with("Couldn’t read "), "{unreachable}");
    }
}
