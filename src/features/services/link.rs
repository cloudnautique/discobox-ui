//! Opening a forwarded port in the browser, and rewriting a `localhost` link a box printed to the
//! forward that reaches it.

use super::{Forward, Services, Slot, Wiring};
use crate::cx::Cx;
use rune::Tx;
use url::{Host, Url};

impl Services {
    /// Opens the forward for `key` in the browser, if the slot's forwards are available.
    pub fn open_port(&self, slot: Slot, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        let session = self.session(slot);
        if !session.is_available() {
            return;
        }
        if let Some(url) = session.bindings.forwards.get(&key).and_then(|f| f.url(scheme)) {
            let _ = tx.open_url(&url);
        }
    }

    pub fn open_terminal_url(&mut self, cx: &Cx, wiring: &Wiring, address: &str, tx: &mut Tx) {
        let Ok(url) = Url::parse(address) else { return };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        self.workspace.pending_link = None;
        if self.workspace.identity != wiring.identity(&cx.view(), Slot::Workspace) {
            return;
        }
        self.workspace.pending_link = Some((url, cx.now + 10.0));
        if self.finish_terminal_link(cx.hosts().iter().any(crate::app::Host::is_demo), cx.now)
            && let Some(url) = self.workspace.take_open_link()
        {
            let _ = tx.open_url(url.as_str());
        }
    }

    pub(super) fn finish_terminal_link(&mut self, demo: bool, now: f64) -> bool {
        let session = &mut self.workspace;
        let Some((url, deadline)) = session.pending_link.as_ref() else { return false };
        let rewritten = rewrite(url.clone(), session.ports().filter(|_| session.is_available()));
        if rewritten.is_none() && session.finding && now < *deadline {
            return false;
        }
        session.pending_link = None;
        match rewritten {
            Some(url) if !demo => session.open_link = Some(url),
            Some(_) => {}
            None => session.link_missing = Some(session.error().unwrap_or(
                "Open Services to check the reported ports for this task. The original localhost address wasn’t opened because it could belong to another app on this computer."
            ).to_string()),
        }
        true
    }
}

pub(super) fn rewrite<'a>(mut url: Url, mut forwards: impl Iterator<Item = &'a Forward>) -> Option<Url> {
    let is_local = match url.host() {
        Some(Host::Domain(host)) => host.trim_end_matches('.').eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(Host::Ipv6(ip)) => {
            ip.is_loopback() || ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
        }
        None => false,
    };
    if is_local {
        let local = forwards.find(|f| Some(f.report.port) == url.port_or_known_default() && !f.report.is_udp())?.local;
        url.set_host(Some("127.0.0.1")).ok()?;
        url.set_port(Some(local)).ok()?;
    }
    Some(url)
}

pub fn terminal_links(content: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    let mut offset = 0;
    content.split_inclusive(char::is_whitespace).filter_map(move |word| {
        let base = offset;
        offset += word.len();
        let start = word.find("https://").into_iter().chain(word.find("http://")).min()?;
        let url = word[start..].trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '.' | ',' | ';' | '"' | '\'' | ')' | '>' | '}' | '`')
        });
        Url::parse(url).ok()?;
        Some((base + start..base + start + url.len(), url))
    })
}
