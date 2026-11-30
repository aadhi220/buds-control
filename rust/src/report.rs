//! A device report for adding support for new buds: the buds' answers to read-only queries, as
//! hex. Making it changes nothing on the buds. Bluetooth addresses and the names of other devices
//! are left out, so the report can be posted in a public GitHub issue.

use crate::protocol::{self as p, cmd, Req};

pub struct Info<'a> {
    pub app: &'a str,
    pub platform: &'a str,
    pub name: &'a str,
    pub firmware: &'a str,
    pub product_id: Option<u32>,
}

/// The read-only queries the report sends, in order.
pub fn requests() -> Vec<Req> {
    let mut r: Vec<Req> = Vec::new();
    for code in 0x0100u16..=0x0130 {
        match code {
            cmd::TOUCH_REQ => r.push(p::touch_req()),
            cmd::ANC_REQ => r.extend([p::anc_req(p::anc::PARAM_MODE), p::anc_req(p::anc::PARAM_CYCLE)]),
            cmd::MISC_REQ => {
                let ids: Vec<u8> = (0x01..=0x30).collect();
                r.extend(ids.chunks(16).map(p::misc_req));
            }
            0x0129 => {} // live diagnostics: different on every read
            0x012A => r.push((code, vec![0x01])),
            _ => r.push((code, vec![])),
        }
    }
    r.push((0x0200, vec![]));
    r
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

/// Hex with every known Bluetooth address (either byte order) replaced by `<address>`.
fn redacted_hex(b: &[u8], macs: &[[u8; 6]]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hit = b.get(i..i + 6).is_some_and(|w| {
            macs.iter().any(|m| w == m || w.iter().eq(m.iter().rev()))
        });
        if hit {
            parts.push("<address>".to_string());
            i += 6;
        } else {
            parts.push(format!("{:02x}", b[i]));
            i += 1;
        }
    }
    parts.join(" ")
}

fn mac_bytes(mac: u64) -> [u8; 6] {
    let b = mac.to_be_bytes();
    [b[2], b[3], b[4], b[5], b[6], b[7]]
}

/// The Bluetooth name only if it is a model name; a renamed device may carry a person's name.
fn model_name(name: &str) -> &str {
    if p::looks_like_buds(name) { name } else { "(renamed)" }
}

pub fn format(info: &Info, results: &[(Req, Option<Vec<u8>>)], buds_mac: u64) -> String {
    let mut macs = vec![mac_bytes(buds_mac)];
    for ((code, _), reply) in results {
        if *code == cmd::MULTIPOINT_REQ {
            if let Some(r) = reply {
                macs.extend(p::parse_multipoint(r).iter().map(|d| mac_bytes(d.mac)));
            }
        }
    }
    let product = match info.product_id {
        Some(id) => match p::tested_model(id) {
            Some(_) => format!("{id:06X} (tested)"),
            None => format!("{id:06X} (not tested yet)"),
        },
        None => "unknown".into(),
    };
    let mut out = String::new();
    out += "### Buds Control device report\n\n";
    out += &format!("- App: Buds Control {} ({})\n", info.app, info.platform);
    out += &format!("- Bluetooth name: {}\n", model_name(info.name));
    out += &format!("- Product ID: {product}\n");
    out += &format!("- Firmware: {}\n\n", if info.firmware.is_empty() { "unknown" } else { info.firmware });
    out += "Replies to read-only queries (hex; the first byte is the status, 00 = OK):\n\n```\n";
    let mut silent = Vec::new();
    for ((code, payload), reply) in results {
        let ask = if payload.is_empty() { format!("{code:04X}") } else { format!("{code:04X} {}", hex(payload)) };
        match reply {
            None => silent.push(ask),
            Some(r) if *code == cmd::MULTIPOINT_REQ => {
                let n = p::parse_multipoint(r).len();
                out += &format!("{ask} -> (list of {n} remembered devices, left out)\n");
            }
            Some(r) => out += &format!("{ask} -> {}\n", redacted_hex(r, &macs)),
        }
    }
    out += "```\n";
    if !silent.is_empty() {
        out += &format!("\nNo reply: {}\n", silent.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn requests_are_reads_only() {
        let r = requests();
        assert!(r.iter().all(|(code, _)| code >> 8 == 0x01 || *code == 0x0200));
        assert!(!r.iter().any(|(code, _)| *code == 0x0129));
        assert_eq!(r.iter().filter(|(c, _)| *c == cmd::MISC_REQ).count(), 3);
    }

    #[test]
    fn report_hides_addresses_and_names() {
        let buds = 0x020000000009u64;
        let multipoint = h("00 01 02 00 00 00 00 01 06 02 01 03 50 43 31");
        let results = vec![
            ((cmd::PRODUCT_ID_REQ, vec![]), Some(h("00 12 3c 06"))),
            ((cmd::MULTIPOINT_REQ, vec![]), Some(multipoint)),
            // an unknown reply that happens to contain the buds' address (reversed) and a phone's
            ((0x0107, vec![]), Some(h("00 09 00 00 00 00 02 aa 02 00 00 00 00 01"))),
            ((0x0113, vec![]), None),
        ];
        let info = Info { app: "1.5.0", platform: "Windows", name: "My buds", firmware: "1.0", product_id: Some(0x063C12) };
        let text = format(&info, &results, buds);
        assert!(text.contains("Product ID: 063C12 (tested)"));
        assert!(text.contains("Bluetooth name: (renamed)"));
        assert!(text.contains("0112 -> (list of 1 remembered devices, left out)"));
        assert!(text.contains("0107 -> 00 <address> aa <address>"), "{text}");
        assert!(text.contains("No reply: 0113"));
        assert!(!text.contains("PC1"));
    }
}
