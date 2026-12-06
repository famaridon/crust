//! Oven IP re-resolution from the kernel ARP table, keyed by the module's MAC.
//!
//! The oven's HF-LPB100 Wi-Fi module ignores its DHCP reservation and drifts
//! across the subnet at every reconnection (.11 -> .105 -> .110 ...). When
//! `OVEN_MAC` is configured, the gateway looks the module up in
//! `/proc/net/arp` instead of trusting a fixed IP.
//!
//! Two mechanisms, both deliberately HTTP-free (the oven's API is never
//! probed here — the request gap applies to the HTTP layer, owned by the
//! orchestrator):
//! - reading the ARP table: free, but only contains hosts the kernel has
//!   recently talked to;
//! - a TCP sweep on the oven port over the seed /24: the SYNs make the kernel
//!   emit ARP requests, which populates the table. Raw connect() only, no
//!   HTTP payload, rate-limited to avoid hammering the LAN.

use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// File read for the ARP table (injectable for tests).
const ARP_TABLE_PATH: &str = "/proc/net/arp";
/// Minimum delay between two TCP sweeps.
const SWEEP_COOLDOWN: Duration = Duration::from_secs(60);
/// connect() timeout for a sweep probe (SYN only: refusal or drop is equally
/// informative, no HTTP involved).
const SWEEP_CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// Parallel sweep chunks (thread per chunk).
const SWEEP_CHUNK_SIZE: usize = 16;

/// Parses a `/proc/net/arp` table into (IP, lowercase MAC) pairs.
/// Skips the header and incomplete entries (no resolved hardware address).
fn parse_arp_table(content: &str) -> Vec<(String, String)> {
    content
        .lines()
        .skip(1) // header: "IP address  HW type  Flags  HW address ..."
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            // ip, hw type, flags, hw address, mask, device.
            if cols.len() < 4 {
                return None;
            }
            let (ip, mac) = (cols[0], cols[3].to_ascii_lowercase().replace('-', ":"));
            // Incomplete entries have an all-zero MAC (ARP pending).
            if mac == "00:00:00:00:00:00" {
                return None;
            }
            Some((ip.to_string(), mac))
        })
        .collect()
}

/// IP of `mac` (case/separator-insensitive) in a parsed ARP table, if any.
fn lookup_by_mac(table: &[(String, String)], mac: &str) -> Option<String> {
    let mac = mac.to_ascii_lowercase().replace('-', ":");
    table
        .iter()
        .find(|(_, m)| *m == mac)
        .map(|(ip, _)| ip.clone())
}

/// All the hosts of the /24 the seed IP belongs to (pure, tested).
fn ipv4_neighbors(seed: Ipv4Addr) -> Vec<Ipv4Addr> {
    let o = seed.octets();
    (1..=254)
        .map(|last| Ipv4Addr::new(o[0], o[1], o[2], last))
        .collect()
}

/// Re-resolves the oven IP by MAC in the kernel ARP table.
pub struct ArpResolver {
    mac: String,
    /// Seed IP: provides the /24 to sweep (the oven stays on the same subnet).
    seed: String,
    port: u16,
    arp_table_path: PathBuf,
    /// Last sweep start (rate limit); None until the first sweep.
    last_sweep: Mutex<Option<Instant>>,
}

impl ArpResolver {
    /// `seed` is the configured OVEN_HOST (fallback + subnet to sweep),
    /// `mac` the module's MAC address (e.g. "F0:FE:6B:43:57:60").
    pub fn new(seed: impl Into<String>, mac: &str, port: u16) -> Self {
        ArpResolver {
            mac: mac.to_ascii_lowercase().replace('-', ":"),
            seed: seed.into(),
            port,
            arp_table_path: PathBuf::from(ARP_TABLE_PATH),
            last_sweep: Mutex::new(None),
        }
    }

    /// Current oven IP according to the ARP table, if the module is seen there.
    /// Never sweeps: cheap enough to call on every request path.
    pub fn lookup(&self) -> Option<String> {
        let content = std::fs::read_to_string(&self.arp_table_path).ok()?;
        lookup_by_mac(&parse_arp_table(&content), &self.mac)
    }

    /// Full relocation attempt: ARP table lookup, then (rate-limited) a TCP
    /// sweep to populate the table, then a second lookup. Returns the new IP
    /// if the module was found.
    pub fn refresh(&self) -> Option<String> {
        if let Some(ip) = self.lookup() {
            return Some(ip);
        }
        self.sweep();
        self.lookup()
    }

    /// Sends the kernel ARPing across the seed /24 by opening (then closing)
    /// raw TCP connections to the oven port. No HTTP payload is ever sent.
    /// Rate-limited to one sweep per cooldown, whatever the callers.
    fn sweep(&self) {
        let mut last = self.last_sweep.lock().expect("sweep lock poisoned");
        if last.map(|t| t.elapsed() < SWEEP_COOLDOWN).unwrap_or(false) {
            return;
        }
        *last = Some(Instant::now());
        drop(last);

        let Ok(seed) = self.seed.parse::<Ipv4Addr>() else {
            log::debug!("arp: seed {} is not an IPv4 address, no sweep", self.seed);
            return;
        };
        let neighbors = ipv4_neighbors(seed);
        let port = self.port;
        for chunk in neighbors.chunks(SWEEP_CHUNK_SIZE) {
            let handles: Vec<_> = chunk
                .iter()
                .map(|ip| {
                    let ip = *ip;
                    std::thread::spawn(move || {
                        let addr = std::net::SocketAddrV4::new(ip, port);
                        let _ = TcpStream::connect_timeout(&addr.into(), SWEEP_CONNECT_TIMEOUT);
                    })
                })
                .collect();
            for h in handles {
                let _ = h.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
IP address       HW type     Flags       HW address            Mask     Device
192.168.2.1      0x1         0x2         8c:3b:ad:b3:b6:26     *        wlp1s0
192.168.2.110    0x1         0x2         F0:FE:6B:43:57:60     *        wlp1s0
192.168.2.33     0x1         0x2         1C-69-7A-92-FA-01     *        wlp1s0
192.168.2.175    0x1         0x0         00:00:00:00:00:00     *        wlp1s0
";

    #[test]
    fn parse_skips_header_and_incomplete_entries() {
        let table = parse_arp_table(SAMPLE);
        assert_eq!(table.len(), 3);
        assert!(table.contains(&("192.168.2.110".to_string(), "f0:fe:6b:43:57:60".to_string())));
    }

    #[test]
    fn lookup_is_case_and_separator_insensitive() {
        let table = parse_arp_table(SAMPLE);
        assert_eq!(
            lookup_by_mac(&table, "F0:FE:6B:43:57:60").as_deref(),
            Some("192.168.2.110")
        );
        assert_eq!(
            lookup_by_mac(&table, "f0-fe-6b-43-57-60").as_deref(),
            Some("192.168.2.110")
        );
        assert_eq!(lookup_by_mac(&table, "aa:bb:cc:dd:ee:ff"), None);
    }

    #[test]
    fn neighbors_covers_the_seed_subnet() {
        let n = ipv4_neighbors(Ipv4Addr::new(192, 168, 2, 110));
        assert_eq!(n.len(), 254);
        assert_eq!(n[0], Ipv4Addr::new(192, 168, 2, 1));
        assert_eq!(n[109], Ipv4Addr::new(192, 168, 2, 110));
        assert_eq!(n[253], Ipv4Addr::new(192, 168, 2, 254));
    }
}
