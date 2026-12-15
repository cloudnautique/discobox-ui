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

/// The slug (and an org owner, from an org settings address) in the App's page or settings address.
fn from_address(address: &str, web_host: &str) -> Result<(String, String), &'static str> {
    const BAD: &str = "That isn’t the address of a GitHub app. It looks like https://github.com/apps/your-app.";
    let address = address.trim();
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://").filter(|_| web_host != "github.com"))
        .unwrap_or(address);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let mut parts = rest.split('/');
    if !parts.next().is_some_and(|host| host.eq_ignore_ascii_case(web_host)) {
        return Err(BAD);
    }
    let path: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    let (owner, slug) = match path.as_slice() {
        ["apps", slug, ..] | ["settings", "apps", slug, ..] => ("", *slug),
        ["organizations", org, "settings", "apps", slug, ..] if owner_ok(org) => (*org, *slug),
        _ => return Err(BAD),
    };
    if !slug_ok(slug) {
        return Err(BAD);
    }
    Ok((slug.to_owned(), owner.to_owned()))
}

/// Reads the two fields, against GitHub's own address (`web_host`, `github.com` in a real run).
pub fn parse(address: &str, client_id: &str, web_host: &str) -> Result<Existing, &'static str> {
    let client_id = client_id.trim();
    let (slug, owner) = from_address(address, web_host)?;
    if let Some(problem) = client_id_problem(client_id) {
        return Err(problem);
    }
    Ok(Existing { client_id: client_id.to_owned(), slug, owner })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(address: &str) -> Existing {
        parse(address, "Iv23liAbC123", "github.com").unwrap_or_else(|e| panic!("{address}: {e}"))
    }

    #[test]
    fn the_apps_page_and_its_settings_addresses_name_its_slug() {
        assert_eq!(ok("https://github.com/apps/discobox-me").slug, "discobox-me");
        assert_eq!(ok("  https://github.com/apps/discobox-me/installations/new?x=1 ").slug, "discobox-me");
        assert_eq!(ok("github.com/apps/discobox-me").slug, "discobox-me");
        let personal = ok("https://github.com/settings/apps/discobox-me");
        assert_eq!((personal.slug.as_str(), personal.owner.as_str()), ("discobox-me", ""));
        let org = ok("https://github.com/organizations/acme/settings/apps/discobox-me");
        assert_eq!((org.slug.as_str(), org.owner.as_str()), ("discobox-me", "acme"));
        assert_eq!(org.client_id, "Iv23liAbC123");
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
            &format!("https://github.com/apps/{}", "a".repeat(200)),
        ] {
            assert!(parse(bad, "Iv1.0123456789abcdef", "github.com").is_err(), "{bad:?}");
        }
        assert!(parse("http://github.com/apps/x", "Iv1.0123456789abcdef", "github.com").is_err(), "plain http");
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
}
