//! The DNS servers CHYSTO offers. Only these: an address never comes from
//! the interface or from a file.

use serde::{Deserialize, Serialize};

use crate::model::Family;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsChoice {
    /// What the network hands out (DHCP), as Windows has it by default.
    Automatic,
    Cloudflare,
    Quad9,
    /// Blocks ads and trackers by name.
    Adguard,
}

pub const CHOICES: [DnsChoice; 4] = [DnsChoice::Automatic, DnsChoice::Cloudflare, DnsChoice::Quad9, DnsChoice::Adguard];

impl DnsChoice {
    /// The servers for one address family, in order. `None` for Automatic.
    pub fn servers(self, family: Family) -> Option<Vec<String>> {
        let list: &[&str] = match (self, family) {
            (DnsChoice::Automatic, _) => return None,
            (DnsChoice::Cloudflare, Family::V4) => &["1.1.1.1", "1.0.0.1"],
            (DnsChoice::Cloudflare, Family::V6) => &["2606:4700:4700::1111", "2606:4700:4700::1001"],
            (DnsChoice::Quad9, Family::V4) => &["9.9.9.9", "149.112.112.112"],
            (DnsChoice::Quad9, Family::V6) => &["2620:fe::fe", "2620:fe::9"],
            (DnsChoice::Adguard, Family::V4) => &["94.140.14.14", "94.140.15.15"],
            (DnsChoice::Adguard, Family::V6) => &["2a10:50c0::ad1:ff", "2a10:50c0::ad2:ff"],
        };
        Some(list.iter().map(|server| server.to_string()).collect())
    }

    /// Where the provider answers DNS over HTTPS. `None` for Automatic.
    pub fn template(self) -> Option<&'static str> {
        match self {
            DnsChoice::Automatic => None,
            DnsChoice::Cloudflare => Some("https://cloudflare-dns.com/dns-query"),
            DnsChoice::Quad9 => Some("https://dns.quad9.net/dns-query"),
            DnsChoice::Adguard => Some("https://dns.adguard-dns.com/dns-query"),
        }
    }

    /// Every server address of the choice, both families.
    pub fn addresses(self) -> Vec<String> {
        [Family::V4, Family::V6].into_iter().flat_map(|family| self.servers(family).unwrap_or_default()).collect()
    }

    /// Which choice these servers are, if any: `servers` holds what each
    /// family of one adapter has now.
    pub fn recognise(servers: &[(Family, Option<Vec<String>>)]) -> Option<DnsChoice> {
        CHOICES.into_iter().find(|choice| servers.iter().all(|(family, now)| *now == choice.servers(*family)))
    }
}