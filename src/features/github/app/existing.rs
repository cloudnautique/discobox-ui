//! An App the person already has on GitHub (made on another Mac, or by an earlier try): its page
//! address and client ID are all Discobox needs. No client secret is asked for or kept.

/// What was read from the two fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Existing {
    pub client_id: String,
    pub slug: String,
    /// The org the address names, or empty: the person's own account (an App's public page doesn't say).
    pub owner: String,
}

const SLUG_MAX: usize = 60;
const ID_MAX: usize = 60;

fn slug_ok(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= SLUG_MAX
        && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !slug.starts_with('-')
}

fn owner_ok(owner: &str) -> bool {
    owner.len() <= 39 && !owner.is_empty() && owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `Iv1.` or `Iv23` (GitHub writes the newer ones with or without the dot) and letters or digits.
pub fn client_id_problem(id: &str) -> Option<&'static str> {
    let rest = id.strip_prefix("Iv1.").or_else(|| id.strip_prefix("Iv23.")).or_else(|| id.strip_prefix("Iv23"));
    match rest {
        Some(rest) if !rest.is_empty() && id.len() <= ID_MAX && rest.bytes().all(|b| b.is_ascii_alphanumeric()) => None,
        _ => Some(
            "That doesn’t look like a client ID. It starts with Iv1. or Iv23 and is shown on the app’s settings page.",
        ),
    }
}

/// What the address field holds: a bare slug, or an App's page or settings address. Returns the
/// slug and the organisation an org settings address names (a hint, never taken as the answer).
fn from_address(input: &str, web_host: &str) -> Result<(String, Option<String>), &'static str> {
    const BAD: &str = "Enter the App’s page address (https://github.com/apps/your-app) or just its slug.";
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter the App’s page address or its slug.");
    }
    if !input.contains(['/', '.', ':']) {
        return if slug_ok(input) { Ok((input.to_owned(), None)) } else { Err(BAD) };
    }
    let rest = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://").filter(|_| web_host != "github.com"))
        .unwrap_or(input);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let mut parts = rest.split('/');
    if !parts.next().is_some_and(|host| host.eq_ignore_ascii_case(web_host)) {
        return Err(BAD);
    }
    let path: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    let (org, slug) = match path.as_slice() {
        ["apps", slug, ..] | ["settings", "apps", slug, ..] => (None, *slug),
        ["organizations", org, "settings", "apps", slug, ..] if owner_ok(org) => (Some((*org).to_owned()), *slug),
        _ => return Err(BAD),
    };
    if !slug_ok(slug) {
        return Err(BAD);
    }
    Ok((slug.to_owned(), org))
}

/// What the form's owner choice says: `None` is the person's own account, `Some(login)` an organisation.
fn owner_of(choice: Option<&str>) -> Result<String, &'static str> {
    let Some(login) = choice else { return Ok(String::new()) };
    let login = login.trim();
    if login.is_empty() {
        return Err("Enter the organisation’s login.");
    }
    if !owner_ok(login) {
        return Err("An organisation’s login is letters, digits and hyphens.");
    }
    Ok(login.to_owned())
}

/// Each field's problem, in words, as the person types. Nothing is assumed: the owner is what the
/// form says, and an address that names a different organisation is a mismatch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub address: Option<&'static str>,
    pub client_id: Option<&'static str>,
    pub owner: Option<&'static str>,
}

impl Problems {
    pub fn none(&self) -> bool {
        self.address.is_none() && self.client_id.is_none() && self.owner.is_none()
    }
}

pub fn problems(address: &str, client_id: &str, owner: Option<&str>, web_host: &str) -> Problems {
    let mut out = Problems::default();
    let named = match from_address(address, web_host) {
        Ok((_, org)) => org,
        Err(e) => {
            out.address = Some(e);
            None
        }
    };
    out.client_id = client_id_problem(client_id.trim());
    match owner_of(owner) {
        Err(e) => out.owner = Some(e),
        Ok(chosen) => {
            if out.address.is_none()
                && let Some(org) = named
                && !org.eq_ignore_ascii_case(&chosen)
            {
                out.address = Some(
                    "This address belongs to an organisation. Choose Organisation as the owner and enter its login.",
                );
            }
        }
    }
    out
}

/// Reads the form, against GitHub's own address (`web_host`, `github.com` in a real run).
pub fn parse(address: &str, client_id: &str, owner: Option<&str>, web_host: &str) -> Result<Existing, &'static str> {
    let found = problems(address, client_id, owner, web_host);
    if let Some(e) = found.address.or(found.client_id).or(found.owner) {
        return Err(e);
    }
    let (slug, _) = from_address(address, web_host)?;
    Ok(Existing { client_id: client_id.trim().to_owned(), slug, owner: owner_of(owner)? })
}

/// What a hand-made App needs, one line each: the form shows these and the setup guide lists the
/// same lines (a test keeps the two together, and keeps the permissions equal to the manifest's).
pub fn checklist() -> Vec<String> {
    vec![
        "Device Flow is enabled (tick “Enable Device Flow”).".to_owned(),
        "“Expire user authorization tokens” is on.".to_owned(),
        "No webhook (untick “Active” under Webhook).".to_owned(),
        format!("Repository permissions: {}", super::permission_words(false)),
        "Only if Discobox should create repositories and forks: administration (read and write).".to_owned(),
        "The Client ID is at the top of the App’s settings page, under “About”.".to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(address: &str) -> Existing {
        parse(address, "Iv23liAbC123", None, "github.com").unwrap_or_else(|e| panic!("{address}: {e}"))
    }

    #[test]
    fn the_apps_page_settings_address_or_bare_slug_name_its_slug() {
        for address in [
            "https://github.com/apps/discobox-me",
            "  https://github.com/apps/discobox-me/installations/new?x=1 ",
            "github.com/apps/discobox-me",
            "https://github.com/settings/apps/discobox-me",
            "discobox-me",
        ] {
            assert_eq!(ok(address).slug, "discobox-me", "{address}");
        }
        let e = parse("discobox-me", "Iv23liAbC123", Some(" acme "), "github.com").unwrap();
        assert_eq!((e.slug.as_str(), e.owner.as_str(), e.client_id.as_str()), ("discobox-me", "acme", "Iv23liAbC123"));
        assert_eq!(ok("discobox-me").owner, "", "own account unless the form says otherwise");
    }

    #[test]
    fn the_owner_is_what_the_form_says_and_an_address_naming_another_is_a_mismatch() {
        let org = "https://github.com/organizations/acme/settings/apps/mine";
        assert!(parse(org, "Iv23liAbC123", Some("acme"), "github.com").is_ok());
        let wrong = parse(org, "Iv23liAbC123", None, "github.com").unwrap_err();
        assert!(wrong.contains("organisation"), "{wrong}");
        assert!(parse(org, "Iv23liAbC123", Some("other"), "github.com").is_err());
        assert!(parse("mine", "Iv23liAbC123", Some(""), "github.com").is_err(), "an organisation needs a login");
        assert!(parse("mine", "Iv23liAbC123", Some("a b"), "github.com").is_err());
    }

    #[test]
    fn each_field_has_its_own_problem_as_it_is_typed() {
        let p = problems("https://example.com/apps/x", "nope", Some("a b"), "github.com");
        assert!(p.address.is_some() && p.client_id.is_some() && p.owner.is_some());
        assert!(problems("mine", "Iv1.0123456789abcdef", None, "github.com").none());
        assert!(problems("", "", None, "github.com").address.is_some());
    }

    #[test]
    fn anything_else_is_not_an_app_address() {
        for bad in [
            "",
            "https://example.com/apps/x",
            "https://github.com.evil.test/apps/x",
            "https://github.com/acme/web",
            "https://github.com/apps/",
            "https://github.com/apps/x y",
            "https://github.com/apps/-x",
            "https://github.com/apps/../settings",
            "https://github.com/organizations/a b/settings/apps/x",
            "-x",
            "a b",
            &format!("https://github.com/apps/{}", "a".repeat(200)),
            &"a".repeat(200),
        ] {
            assert!(parse(bad, "Iv1.0123456789abcdef", None, "github.com").is_err(), "{bad:?}");
        }
        assert!(parse("http://github.com/apps/x", "Iv1.0123456789abcdef", None, "github.com").is_err(), "plain http");
    }

    #[test]
    fn a_client_id_has_the_prefix_and_only_letters_and_digits() {
        for good in ["Iv1.0123456789abcdef", "Iv23liAbC123", "Iv23.liAbC123"] {
            assert_eq!(client_id_problem(good), None, "{good}");
        }
        for bad in [
            "",
            "Iv1.",
            "Iv23",
            "abc",
            "Iv1.ab cd",
            "Iv1.ab/cd",
            "iv1.abc",
            "Iv2.abc",
            &format!("Iv1.{}", "a".repeat(100)),
        ] {
            assert!(client_id_problem(bad).is_some(), "{bad:?}");
        }
    }

    /// The setup guide lists exactly what the form's checklist says, and the permissions it names
    /// are the ones the manifest asks for, so a hand-made App and a made one cannot drift apart.
    #[test]
    fn the_setup_guide_lists_the_forms_checklist_and_the_manifests_permissions() {
        let guide = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/GITHUB-ACCOUNTS-SETUP.md"))
            .expect("the guide");
        let section = guide.split("## Build the App yourself").nth(1).expect("the Build the App yourself section");
        for line in checklist() {
            assert!(section.contains(&format!("- {line}")), "the guide lacks: {line}");
        }
        let asked: Vec<String> = super::super::manifest("n", "http://x", false, true)["default_permissions"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| format!("{k}={}", v.as_str().unwrap()))
            .collect();
        let words = super::super::permission_words(true).to_lowercase();
        for permission in &asked {
            let (name, level) = permission.split_once('=').unwrap();
            let name = name.replace('_', " ");
            assert!(words.contains(&name), "{name} is in the manifest but not in the words");
            assert!(level == "read" || level == "write");
        }
        assert_eq!(asked.len(), 5, "a new permission must be added to permission_words and the guide");
    }
}
