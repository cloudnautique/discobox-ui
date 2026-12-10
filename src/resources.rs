//! Stored project pool and box resource reports.

use crate::activity::parse_server_date;
use crate::model::Sandbox;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CACHE_NOTE: &str =
    "Cache free space is unavailable. A separate cache disk can fill up while the data disk has space.";
pub const GIB: f64 = 1_073_741_824.0;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub pools: Vec<Pool>,
    pub default_pool_id: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pool {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub platform: Option<String>,
    pub schedulable: Option<bool>,
    pub cpu_vcpus: Option<f64>,
    pub memory_bytes: Option<f64>,
    #[serde(default)]
    pub resources: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Unknown,
    Healthy,
    Stale,
    Warning,
    Blocked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Disk,
    Cpu,
    Memory,
}

impl Sort {
    pub const OPTIONS: [Self; 3] = [Self::Disk, Self::Cpu, Self::Memory];

    pub fn name(self) -> &'static str {
        match self {
            Sort::Disk => "Disk",
            Sort::Cpu => "CPU",
            Sort::Memory => "Memory",
        }
    }

    pub fn reading(self, b: &Sandbox) -> Option<f64> {
        let report = b.runtime.resources.as_ref()?;
        match self {
            Sort::Disk => number(&report["storage"]["totalBytes"]),
            Sort::Cpu if b.is_running() => number(&report["cpu"]["vcpus"]),
            Sort::Memory if b.is_running() => number(&report["memory"]["currentBytes"]),
            _ => None,
        }
    }

    /// The reading as the Pool resources table shows it. A box that isn't running uses no CPU
    /// or memory, so those read "Idle"; its disk still counts.
    pub fn shown(self, b: &Sandbox) -> String {
        match self {
            Sort::Disk => bytes(self.reading(b)),
            _ if !b.is_running() => "Idle".into(),
            Sort::Cpu => cpu(self.reading(b)),
            Sort::Memory => bytes(self.reading(b)),
        }
    }
}

/// What the box listing says a box uses, as the pill bar and the panel's Details both write it.
/// CPU and memory are a running box's; disk counts while it is stopped too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxStats {
    pub cpu: Option<String>,
    pub memory: Option<String>,
    pub disk: Option<String>,
}

pub fn box_stats(b: &Sandbox) -> BoxStats {
    let shown = |sort: Sort, write: fn(Option<f64>) -> String| sort.reading(b).map(|n| write(Some(n)));
    BoxStats { cpu: shown(Sort::Cpu, cpu), memory: shown(Sort::Memory, bytes), disk: shown(Sort::Disk, bytes) }
}

impl BoxStats {
    /// The pill: *1.20 cores · 3.4 GiB · 12.0 GiB disk*; empty when the listing reported nothing.
    pub fn pill(&self) -> String {
        let disk = self.disk.as_ref().map(|d| format!("{d} disk"));
        [self.cpu.clone(), self.memory.clone(), disk].into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ")
    }
}

pub fn epoch() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

pub fn report_age(timestamp: &str) -> Option<String> {
    let seconds = (epoch() - parse_server_date(timestamp)?).max(0.0) as u64;
    let (count, unit) = if seconds >= 86_400 {
        (seconds / 86_400, "day")
    } else if seconds >= 3600 {
        (seconds / 3600, "hour")
    } else if seconds >= 60 {
        (seconds / 60, "minute")
    } else {
        (seconds, "second")
    };
    Some(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }))
}

pub fn number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

pub fn bytes(n: Option<f64>) -> String {
    let Some(mut n) = n else { return "—".into() };
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] {
        if n < 1024.0 || unit == "PiB" {
            return if unit == "B" { format!("{n:.0} {unit}") } else { format!("{n:.1} {unit}") };
        }
        n /= 1024.0;
    }
    unreachable!()
}

pub fn cpu(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), |n| format!("{n:.2} cores"))
}

impl Pool {
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.id } else { &self.name }
    }

    pub fn cpu_capacity(&self) -> Option<f64> {
        self.cpu_vcpus
            .filter(|n| *n > 0.0)
            .or_else(|| number(&self.resources["total"]["capacityVcpus"]).filter(|n| *n > 0.0))
            .or_else(|| number(&self.resources["cpu"]["capacityVcpus"]).filter(|n| *n > 0.0))
    }

    pub fn memory_capacity(&self) -> Option<f64> {
        self.memory_bytes
            .filter(|n| *n > 0.0)
            .or_else(|| number(&self.resources["total"]["capacityBytes"]).filter(|n| *n > 0.0))
            .or_else(|| number(&self.resources["memory"]["capacityBytes"]).filter(|n| *n > 0.0))
    }

    pub fn disk_capacity(&self) -> Option<f64> {
        number(&self.resources["storage"]["filesystem"]["totalBytes"]).filter(|n| *n > 0.0)
    }

    pub fn disk_free(&self) -> Option<f64> {
        let total = self.disk_capacity()?;
        number(&self.resources["storage"]["filesystem"]["freeBytes"]).filter(|n| *n <= total)
    }

    pub fn total(&self, sort: Sort, boxes: &[&Sandbox]) -> Option<f64> {
        let (total, service) = match sort {
            Sort::Cpu => (&self.resources["total"]["cpuVcpus"], &self.resources["cpu"]["vcpus"]),
            Sort::Memory => (&self.resources["total"]["memoryBytes"], &self.resources["memory"]["currentBytes"]),
            Sort::Disk => return self.disk_free(),
        };
        number(total).or_else(|| {
            let mut sum = number(service)?;
            for b in boxes.iter().filter(|b| b.is_running()) {
                sum += sort.reading(b)?;
            }
            sum.is_finite().then_some(sum)
        })
    }

    pub fn health(&self, now: f64, read_failed: bool, invalidated: Option<f64>) -> (Health, Vec<String>) {
        let result = |level, message: &str| (level, vec![message.to_string()]);
        if self.schedulable == Some(false) {
            return result(Health::Blocked, "This pool is not accepting new boxes.");
        }
        let Some(at) = self.resources["reportedAt"].as_str().and_then(parse_server_date) else {
            return result(Health::Unknown, "This pool has not reported resource usage.");
        };
        if read_failed || !(-30.0..=90.0).contains(&(now - at)) || invalidated.is_some_and(|i| at < i) {
            return result(Health::Stale, "Resource measurements are out of date.");
        }
        if self.disk_free() == Some(0.0) {
            return result(Health::Blocked, "The reported data disk has no available space.");
        }
        let mut warnings = Vec::new();
        if let Some((free, total)) = self.disk_free().zip(self.disk_capacity())
            && free < (2.0 * GIB).max(total * 0.1)
        {
            warnings.push(format!("Data disk space is low. {} available.", bytes(Some(free))));
        }
        if let Some((free, total)) = number(&self.resources["memory"]["availableBytes"]).zip(self.memory_capacity())
            && free < (0.5 * GIB).max(total * 0.05)
        {
            warnings.push(format!("Available memory is low. {} available.", bytes(Some(free))));
        }
        if let Some((used, total)) = number(&self.resources["total"]["cpuVcpus"]).zip(self.cpu_capacity())
            && used >= total * 0.9
        {
            warnings.push("CPU usage is high.".into());
        }
        if !warnings.is_empty() {
            (Health::Warning, warnings)
        } else if let Some(free) = self.disk_free() {
            (Health::Healthy, vec![format!("Reported data disk has {} available.", bytes(Some(free)))])
        } else {
            result(Health::Unknown, "Data disk availability was not reported.")
        }
    }
}

pub struct ProxyDraft {
    pub mode: String,
    pub http: rune::TextEdit,
    pub https: rune::TextEdit,
    pub http_auth: rune::TextEdit,
    pub https_auth: rune::TextEdit,
    pub clear_http: bool,
    pub clear_https: bool,
    pub bypass: rune::TextEdit,
    pub ca: rune::TextEdit,
}

impl ProxyDraft {
    pub fn new(proxy: &Value) -> Self {
        let field = |name: &str| rune::TextEdit::new(proxy[name].as_str().unwrap_or_default());
        Self {
            mode: proxy["mode"].as_str().unwrap_or(if proxy.is_null() { "defaults" } else { "direct" }).into(),
            http: field("http"),
            https: field("https"),
            http_auth: Default::default(),
            https_auth: Default::default(),
            clear_http: false,
            clear_https: false,
            bypass: field("noProxy"),
            ca: field("caPem"),
        }
    }

    pub fn payload(&self) -> Result<Value, &'static str> {
        match self.mode.as_str() {
            "defaults" => Ok(Value::Null),
            "direct" | "inherit" => Ok(json!({"mode": self.mode, "caPem":self.ca.text})),
            "explicit" => Ok(json!({
                "mode": self.mode, "caPem": self.ca.text, "noProxy": self.bypass.text,
                "http": proxy_url(&self.http, &self.http_auth, self.clear_http)?,
                "https": proxy_url(&self.https, &self.https_auth, self.clear_https)?,
                "clearHttpCredentials": self.clear_http, "clearHttpsCredentials": self.clear_https
            })),
            _ => Err("Choose an outbound mode."),
        }
    }
}

fn proxy_url(addr: &rune::TextEdit, auth: &rune::TextEdit, clear: bool) -> Result<String, &'static str> {
    let addr = addr.text.trim();
    let auth = &auth.text;
    if addr.is_empty() {
        return if auth.is_empty() {
            Ok(String::new())
        } else {
            Err("Enter a proxy URL before adding authentication.")
        };
    }
    let invalid = "Enter an HTTP or HTTPS proxy URL and put authentication in its separate field.";
    let mut url = url::Url::parse(addr).map_err(|_| invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid);
    }
    if !auth.is_empty() {
        let (user, pass) = auth
            .split_once(':')
            .filter(|(user, _)| !clear && !user.is_empty())
            .ok_or("Enter username:password and turn off clearing credentials.")?;
        url.set_username(user).map_err(|_| invalid)?;
        url.set_password(Some(pass)).map_err(|_| invalid)?;
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fresh_data_disk_reports_can_block_a_schedulable_pool() {
        let mut pool: Pool = serde_json::from_value(json!({
            "id":"p","schedulable":true,"resources":{"reportedAt":"1970-01-01T00:00:30Z",
            "storage":{"filesystem":{"totalBytes":107374182400_u64,"freeBytes":0}}}
        }))
        .unwrap();
        assert_eq!(pool.health(120.0, false, None).0, Health::Blocked);
        assert_eq!(pool.health(121.0, false, None).0, Health::Stale);
        assert_eq!(pool.health(35.0, false, Some(31.0)).0, Health::Stale);
        pool.resources["storage"]["filesystem"]["freeBytes"] = Value::Null;
        assert_eq!(pool.health(30.0, false, None).0, Health::Unknown);
        pool.schedulable = Some(false);
        assert_eq!(pool.health(121.0, true, None).0, Health::Blocked);
    }

    #[test]
    fn credentials_use_their_separate_field() {
        let address = rune::TextEdit::new("http://proxy.example:3128");
        let auth = rune::TextEdit::new("user:one:two");
        assert!(proxy_url(&address, &auth, false).unwrap().contains("user:one%3Atwo@"));
        assert!(proxy_url(&address, &auth, true).is_err());
        let inline = rune::TextEdit::new("http://user@proxy.example");
        assert!(proxy_url(&inline, &Default::default(), false).is_err());
    }
}
