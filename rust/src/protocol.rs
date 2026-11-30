//! realme / OPPO earbuds control protocol (HeyMelody family). No platform code here.
//!
//! Frame: `AA <len: LEB128> <hdr: u16 LE> <cmd: u16 LE> <seq: u8> <plen: u16 LE> <payload>`.
//! `len` counts everything after itself. A response code is the request code | 0x8000,
//! and its payload usually starts with a status byte (0 = ok).

#![allow(dead_code)] // the full command table is kept as a protocol reference

pub const PREAMBLE: u8 = 0xAA;
pub const RESPONSE_BIT: u16 = 0x8000;
pub const VENDOR_UUID: u128 = 0x0000079a_d102_11e1_9b23_00025b00a5a5;
pub const SPP_UUID: u128 = 0x00001101_0000_1000_8000_00805f9b34fb;

pub mod cmd {
    pub const PRODUCT_ID_REQ: u16 = 0x0103;
    pub const FIRMWARE_REQ: u16 = 0x0105;
    pub const BATTERY_REQ: u16 = 0x0106;
    pub const TOUCH_REQ: u16 = 0x0108;
    pub const STATUS_REQ: u16 = 0x0109;
    pub const ANC_REQ: u16 = 0x010C;
    pub const MISC_REQ: u16 = 0x010D;
    pub const EQ_REQ: u16 = 0x010F;
    pub const VOLUME_BOOST_REQ: u16 = 0x0110;
    pub const MULTIPOINT_REQ: u16 = 0x0112;
    pub const CUSTOM_EQ_REQ: u16 = 0x0122;
    pub const DYNAMIC_EQ_REQ: u16 = 0x012C;
    pub const NOTIFY: u16 = 0x0204;
    pub const SUBSCRIBE: u16 = 0x0205;
    pub const FIND_BUDS: u16 = 0x0400;
    pub const TOUCH_SET: u16 = 0x0401;
    pub const MISC_SET: u16 = 0x0403;
    pub const ANC_SET: u16 = 0x0404;
    pub const EQ_SET: u16 = 0x0406;
    pub const VOLUME_BOOST_SET: u16 = 0x0407;
    pub const MULTIPOINT_OP: u16 = 0x040B;
    pub const CUSTOM_EQ_SET: u16 = 0x0418;
    pub const DYNAMIC_EQ_SET: u16 = 0x041B;
    /// Sent by the buds (empty) when their gesture assignments changed.
    pub const GESTURES_CHANGED: u16 = 0x0501;
}

pub mod anc {
    pub const OFF: u8 = 0x01;
    pub const TRANSPARENCY: u8 = 0x02;
    pub const ON: u8 = 0x08;
    pub const PARAM_MODE: u8 = 0x01;
    pub const PARAM_CYCLE: u8 = 0x02;
}

pub mod misc {
    pub const GAME_MODE: u8 = 0x06;
    pub const MULTIPOINT: u8 = 0x11;
    pub const WIND_NOISE: u8 = 0x1A;
    pub const DYNAMIC_AUDIO: u8 = 0x1D;
}

pub mod notify {
    pub const BATTERY: u8 = 0x01;
    pub const STATUS: u8 = 0x02;
    pub const ANC: u8 = 0x03;
    pub const SOUND: u8 = 0x04;
    pub const GAME_MODE: u8 = 0x05;
    pub const MULTIPOINT: u8 = 0x06;
    pub const DUAL_STATE: u8 = 0x0D;
    pub const CODEC: u8 = 0x10;
    /// Live gesture events: <side> <button> <gesture> <action> [scene]
    pub const GESTURE: u8 = 0xF1;
    pub const BUTTON: u8 = 0xF2;
}

/// Multipoint device actions for `MULTIPOINT_OP`.
pub mod device_op {
    pub const DISCONNECT: u8 = 0x00;
    pub const CONNECT: u8 = 0x01;
    pub const FORGET: u8 = 0x02;
}

/// Custom EQ operations for `CUSTOM_EQ_SET`.
pub mod eq_op {
    pub const ADD: u8 = 0x01;
    pub const MODIFY: u8 = 0x02;
    pub const DELETE: u8 = 0x03;
}

pub const EQ_CUSTOM: u8 = 0x04;

pub const SIDE_LEFT: u8 = 0x01;
pub const SIDE_RIGHT: u8 = 0x02;
/// Gestures: (code, label).
pub const GESTURES: [(u16, &str); 3] = [(0x0201, "Double tap"), (0x0301, "Triple tap"), (0x0401, "Press and hold")];
/// Actions offered for gestures: (code, label).
pub const ACTIONS: [(u8, &str); 9] = [
    (0x00, "None"),
    (0x01, "Play / pause"),
    (0x05, "Previous track"),
    (0x06, "Next track"),
    (0x0B, "Volume up"),
    (0x0C, "Volume down"),
    (0x08, "Switch noise control"),
    (0x04, "Voice assistant"),
    (0x0A, "Switch device"),
];
/// Band centre frequencies (Hz) the custom equalizer writes.
pub const CUSTOM_EQ_FREQS: [u16; 6] = [62, 250, 1000, 4000, 8000, 16000];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub header: u16,
    pub code: u16,
    pub seq: u8,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn is_response(&self) -> bool {
        self.code & RESPONSE_BIT != 0
    }
    pub fn ok(&self) -> bool {
        self.payload.first() == Some(&0)
    }
}

pub fn encode(code: u16, payload: &[u8], seq: u8) -> Vec<u8> {
    let body_len = 7 + payload.len();
    let mut out = Vec::with_capacity(body_len + 3);
    out.push(PREAMBLE);
    let mut n = body_len;
    loop {
        let b = (n & 0x7F) as u8;
        n >>= 7;
        out.push(if n != 0 { b | 0x80 } else { b });
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&code.to_le_bytes());
    out.push(seq);
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Turns a byte stream into frames; tolerates split and joined reads and skips garbage.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            match self.buf.iter().position(|&b| b == PREAMBLE) {
                None => {
                    self.buf.clear();
                    return frames;
                }
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
            }
            let (mut len, mut shift, mut i) = (0usize, 0, 1);
            loop {
                let Some(&b) = self.buf.get(i) else { return frames };
                len |= ((b & 0x7F) as usize) << shift;
                shift += 7;
                i += 1;
                if b & 0x80 == 0 {
                    break;
                }
            }
            if self.buf.len() < i + len {
                return frames;
            }
            let body: Vec<u8> = self.buf.drain(..i + len).skip(i).collect();
            if body.len() < 7 {
                continue;
            }
            let plen = u16::from_le_bytes([body[5], body[6]]) as usize;
            frames.push(Frame {
                header: u16::from_le_bytes([body[0], body[1]]),
                code: u16::from_le_bytes([body[2], body[3]]),
                seq: body[4],
                payload: body[7..(7 + plen).min(body.len())].to_vec(),
            });
        }
    }
}

// ------------------------------------------------------------------ requests

pub type Req = (u16, Vec<u8>);

pub fn subscribe(types: &[u8]) -> Req {
    let mut p = vec![0x09];
    p.extend_from_slice(types);
    (cmd::SUBSCRIBE, p)
}
pub fn touch_req() -> Req {
    (cmd::TOUCH_REQ, vec![0x02, 0x03, 0x01])
}
pub fn touch_set(side: u8, gesture: u16, action: u8) -> Req {
    let g = gesture.to_le_bytes();
    (cmd::TOUCH_SET, vec![0x01, side, g[0], g[1], action])
}
pub fn anc_req(param: u8) -> Req {
    (cmd::ANC_REQ, vec![param, 0x01])
}
pub fn anc_set(mode: u8) -> Req {
    (cmd::ANC_SET, vec![anc::PARAM_MODE, 0x01, mode])
}
pub fn anc_cycle_set(mask: u8) -> Req {
    (cmd::ANC_SET, vec![anc::PARAM_CYCLE, 0x01, mask])
}
pub fn misc_req(types: &[u8]) -> Req {
    let mut p = vec![types.len() as u8];
    p.extend_from_slice(types);
    (cmd::MISC_REQ, p)
}
pub fn misc_set(kind: u8, on: bool) -> Req {
    (cmd::MISC_SET, vec![kind, on as u8])
}
pub fn eq_set(preset: u8) -> Req {
    (cmd::EQ_SET, vec![preset])
}
pub fn volume_boost_set(on: bool) -> Req {
    (cmd::VOLUME_BOOST_SET, vec![on as u8])
}
pub fn dynamic_eq_set(band: u8, value: i8, lo: i8, hi: i8) -> Req {
    (cmd::DYNAMIC_EQ_SET, vec![lo as u8, hi as u8, value.clamp(lo, hi) as u8, band])
}
/// Save gains into a custom EQ slot; the buds also make it the active preset.
pub fn custom_eq_set(eq: &CustomEq, gains: &[i8]) -> Req {
    custom_eq_write(eq_op::MODIFY, eq.slot, &eq.name, eq.lo, eq.hi, gains)
}

/// Create a custom EQ. The buds pick the slot and reply `00 <slot>`.
pub fn custom_eq_add(name: &str, gains: &[i8]) -> Req {
    custom_eq_write(eq_op::ADD, 0, name, -6, 6, gains)
}

pub fn custom_eq_delete(eq: &CustomEq) -> Req {
    (cmd::CUSTOM_EQ_SET, vec![eq_op::DELETE, eq.lo as u8, eq.hi as u8, eq.slot, 0])
}

pub fn custom_eq_write(op: u8, slot: u8, name: &str, lo: i8, hi: i8, gains: &[i8]) -> Req {
    let name = &name.as_bytes()[..name.len().min(32)];
    let mut p = vec![op, lo as u8, hi as u8, slot, name.len() as u8];
    p.extend_from_slice(name);
    p.push(gains.len() as u8);
    for (freq, &gain) in CUSTOM_EQ_FREQS.iter().zip(gains) {
        p.extend_from_slice(&freq.to_le_bytes());
        p.push(gain.clamp(lo, hi) as u8);
    }
    (cmd::CUSTOM_EQ_SET, p)
}

/// Make the buds play a loud tone (true) or stop it (false).
pub fn find_buds(on: bool) -> Req {
    (cmd::FIND_BUDS, vec![on as u8])
}

/// Connect, disconnect or forget one of the devices the buds remember.
pub fn multipoint_op(mac: u64, op: u8) -> Req {
    let mut p = vec![0x01];
    p.extend_from_slice(&mac.to_be_bytes()[2..]);
    p.push(op);
    (cmd::MULTIPOINT_OP, p)
}

// ------------------------------------------------------------------ parsers

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub level: u8,
    pub charging: bool,
}

/// `<status|topic> <count> (<idx> <level|0x80 charging>)*`; index 1=L 2=R 3=case.
pub fn parse_battery(p: &[u8]) -> [Option<Battery>; 3] {
    let mut out = [None; 3];
    for pair in p.get(2..).unwrap_or(&[]).chunks_exact(2) {
        let (idx, raw) = (pair[0], pair[1]);
        if !(1..=3).contains(&idx) || raw == 0xFF {
            continue;
        }
        let level = raw & 0x7F;
        // 0 means "not reporting" (case closed, or a bud mid-way into the case); a connected bud
        // is never really at 0%.
        if level == 0 {
            continue;
        }
        out[idx as usize - 1] = Some(Battery { level, charging: raw & 0x80 != 0 });
    }
    out
}

/// Case state per bud: 0 in the case, 1 out of the case (the T310 has no in-ear sensor), 3 seen rarely.
pub fn parse_status(p: &[u8]) -> [Option<u8>; 2] {
    let mut out = [None; 2];
    for pair in p.get(2..).unwrap_or(&[]).chunks_exact(2) {
        if (1..=2).contains(&pair[0]) {
            out[pair[0] as usize - 1] = Some(pair[1]);
        }
    }
    out
}

/// ((side, gesture), action) entries.
pub fn parse_touch(p: &[u8]) -> Vec<((u8, u16), u8)> {
    p.get(2..)
        .unwrap_or(&[])
        .chunks_exact(4)
        .map(|e| ((e[0], u16::from_le_bytes([e[1], e[2]])), e[3]))
        .collect()
}

/// `<status|topic> <param> [0x01] <value>` -> (param, value)
pub fn parse_anc(p: &[u8]) -> Option<(u8, u8)> {
    let rest = p.get(1..)?;
    matches!(rest.len(), 2 | 3).then(|| (rest[0], *rest.last().unwrap()))
}

pub fn parse_misc(p: &[u8]) -> Vec<(u8, bool)> {
    let n = *p.get(1).unwrap_or(&0) as usize;
    p.get(2..).unwrap_or(&[]).chunks_exact(2).take(n).map(|e| (e[0], e[1] == 1)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynSlider {
    pub value: i8,
    pub lo: i8,
    pub hi: i8,
}

/// `<status> <count> (<min> <max> <value> <band>)*`; bands 1..=3 (low, mid, high).
pub fn parse_dynamic_eq(p: &[u8]) -> [Option<DynSlider>; 3] {
    let mut out = [None; 3];
    for e in p.get(2..).unwrap_or(&[]).chunks_exact(4) {
        if (1..=3).contains(&e[3]) {
            out[e[3] as usize - 1] = Some(DynSlider { value: e[2] as i8, lo: e[0] as i8, hi: e[1] as i8 });
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEq {
    pub slot: u8,
    pub name: String,
    pub active: bool,
    pub lo: i8,
    pub hi: i8,
    pub gains: Vec<i8>,
}

/// `<status> <count> (<active> <min> <max> <slot> <nlen> <name> <nbands> (<freq:u16> <gain:i8>)*)*`
pub fn parse_custom_eqs(p: &[u8]) -> Vec<CustomEq> {
    let mut out = Vec::new();
    let count = *p.get(1).unwrap_or(&0);
    let mut i = 2;
    for _ in 0..count {
        let Some(h) = p.get(i..i + 5) else { break };
        let nlen = h[4] as usize;
        let Some(name) = p.get(i + 5..i + 5 + nlen) else { break };
        i += 5 + nlen;
        let Some(&nb) = p.get(i) else { break };
        i += 1;
        let Some(bands) = p.get(i..i + 3 * nb as usize) else { break };
        i += 3 * nb as usize;
        out.push(CustomEq {
            active: h[0] == 1,
            lo: h[1] as i8,
            hi: h[2] as i8,
            slot: h[3],
            name: String::from_utf8_lossy(name).into_owned(),
            gains: bands.chunks_exact(3).map(|b| b[2] as i8).collect(),
        });
    }
    out
}

/// Buds this app has been tested with, by the product ID they report (`0103`).
pub const TESTED_MODELS: [(u32, &str); 1] = [(0x063C12, "realme Buds T310")];

pub fn tested_model(product_id: u32) -> Option<&'static str> {
    TESTED_MODELS.iter().find(|(id, _)| *id == product_id).map(|(_, name)| *name)
}

/// True when a tested model has this Bluetooth name (before connecting we only know the name).
pub fn tested_name(name: &str) -> bool {
    TESTED_MODELS.iter().any(|(_, n)| n.eq_ignore_ascii_case(name.trim()))
}

/// Bluetooth names of the buds that speak this protocol (realme, OPPO and OnePlus share it).
pub fn looks_like_buds(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    ["realme buds", "realme air", "oppo enco", "oneplus buds", "oneplus nord buds"].iter().any(|p| n.starts_with(p))
}

/// `<status> <id: 3 bytes LE>`, e.g. `00 12 3c 06` = `063C12`.
pub fn parse_product_id(p: &[u8]) -> Option<u32> {
    let b = p.get(1..4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], 0]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub mac: u64,
    pub name: String,
    pub connected: bool,
    /// The device that asked (this PC or phone).
    pub this_device: bool,
}

/// `<status> <count> (<mac:6 BE> <reserved> <state: 2=connected> <self> <nlen> <name>)*`
pub fn parse_multipoint(p: &[u8]) -> Vec<PairedDevice> {
    let mut out = Vec::new();
    let count = *p.get(1).unwrap_or(&0);
    let mut i = 2;
    for _ in 0..count {
        let Some(h) = p.get(i..i + 10) else { break };
        let nlen = h[9] as usize;
        let Some(name) = p.get(i + 10..i + 10 + nlen) else { break };
        let mac = h[..6].iter().fold(0u64, |acc, &b| acc << 8 | b as u64);
        out.push(PairedDevice {
            mac,
            name: String::from_utf8_lossy(name).into_owned(),
            connected: h[7] == 2,
            this_device: h[8] == 1,
        });
        i += 10 + nlen;
    }
    out
}

/// A live gesture event (push topic F1): which bud, which gesture, and what it triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GestureEvent {
    pub side: u8,
    pub gesture: u16,
    pub action: u8,
}

/// Topic payload after the topic byte: `<side> <button> <gesture type> <action> [scene]`.
pub fn parse_gesture_event(p: &[u8]) -> Option<GestureEvent> {
    let e = p.get(..4)?;
    Some(GestureEvent { side: e[0], gesture: u16::from_le_bytes([e[1], e[2]]), action: e[3] })
}

/// Text like `1,2,1.1.0.45,2,2,1.1.0.45`: (part, kind, version) triples, kind 2 = firmware.
pub fn parse_firmware(p: &[u8]) -> String {
    let text = String::from_utf8_lossy(p.get(2..).unwrap_or(&[])).trim_end_matches('\0').trim().to_string();
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() % 3 != 0 {
        return text;
    }
    let mut versions: Vec<&str> = Vec::new();
    for t in parts.chunks(3) {
        if t[1] == "2" && !versions.contains(&t[2]) {
            versions.push(t[2]);
        }
    }
    if versions.is_empty() { text } else { versions.join(" / ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    fn one(s: &str) -> Frame {
        let f = FrameDecoder::default().feed(&hex(s));
        assert_eq!(f.len(), 1);
        f.into_iter().next().unwrap()
    }

    #[test]
    fn models() {
        assert_eq!(parse_product_id(&hex("00 12 3c 06")), Some(0x063C12));
        assert_eq!(parse_product_id(&hex("00 12")), None);
        assert_eq!(tested_model(0x063C12), Some("realme Buds T310"));
        assert_eq!(tested_model(0x000001), None);
        assert!(tested_name("realme Buds T310") && !tested_name("realme Buds Air 6"));
        assert!(looks_like_buds("realme Buds Air 6") && looks_like_buds("OPPO Enco Air3") && !looks_like_buds("Keyboard"));
    }

    #[test]
    fn encodes_like_the_buds_expect() {
        assert_eq!(encode(cmd::BATTERY_REQ, &[], 0), hex("aa 07 00 00 06 01 00 00 00"));
        let (c, p) = anc_set(anc::TRANSPARENCY);
        assert_eq!(encode(c, &p, 3), hex("aa 0a 00 00 04 04 03 03 00 01 01 02"));
        let long = encode(0x0129, &[0; 200], 1);
        assert_eq!(&long[1..3], &[(207 & 0x7F) | 0x80, 207 >> 7]);
        assert_eq!(FrameDecoder::default().feed(&long)[0].payload.len(), 200);
    }

    #[test]
    fn decoder_handles_split_joined_and_garbage() {
        let a = hex("aa 0f 00 00 06 81 00 08 00 00 03 01 5a 02 50 03 00");
        let b = hex("00 13 aa 07 08 00 01 05 19 00 00");
        let mut d = FrameDecoder::default();
        assert!(d.feed(&a[..5]).is_empty());
        let mut rest = a[5..].to_vec();
        rest.extend(b);
        let out = d.feed(&rest);
        assert_eq!(out.iter().map(|f| f.code).collect::<Vec<_>>(), vec![0x8106, 0x0501]);
        assert_eq!(out[1].header, 8);
    }

    #[test]
    fn parses_captured_responses() {
        let b = parse_battery(&one("aa 0f 00 00 06 81 00 08 00 00 03 01 5a 02 50 03 00").payload);
        assert_eq!(b, [Some(Battery { level: 90, charging: false }), Some(Battery { level: 80, charging: false }), None]);
        assert_eq!(parse_battery(&[0, 1, 1, 0x80 | 55])[0], Some(Battery { level: 55, charging: true }));
        // a bud briefly reporting 0 % while going into the case
        assert_eq!(parse_battery(&hex("01 03 01 00 02 64 03 50"))[0], None);

        let fw = one("aa 22 00 00 05 81 01 1b 00 00 02 31 2c 32 2c 31 2e 31 2e 30 2e 34 35 2c 32 2c 32 2c 31 2e 31 2e 30 2e 34 35");
        assert_eq!(parse_firmware(&fw.payload), "1.1.0.45");

        assert_eq!(parse_status(&hex("00 02 01 01 02 03")), [Some(1), Some(3)]);

        let t = parse_touch(&hex("00 06 01 01 02 01 01 01 03 06 01 01 04 08 02 01 02 01 02 01 03 06 02 01 04 08"));
        assert_eq!(t.len(), 6);
        assert_eq!(t[0], ((SIDE_LEFT, 0x0201), 0x01));
        assert_eq!(t[5], ((SIDE_RIGHT, 0x0401), 0x08));
        assert_eq!(touch_set(SIDE_RIGHT, 0x0401, 0x0B).1, hex("01 02 01 04 0b"));

        assert_eq!(parse_anc(&hex("00 01 01 02")), Some((anc::PARAM_MODE, anc::TRANSPARENCY)));
        assert_eq!(parse_anc(&hex("03 02 01 0b")), Some((anc::PARAM_CYCLE, 0x0B)));
        assert_eq!(parse_misc(&hex("00 02 1d 01 11 00")), vec![(misc::DYNAMIC_AUDIO, true), (misc::MULTIPOINT, false)]);
    }

    #[test]
    fn devices_and_events() {
        let devs = parse_multipoint(&hex(
            "00 02 02 00 00 00 00 01 06 02 01 03 50 43 31 02 00 00 00 00 02 0e 00 00 0b 54 65 73 74 20 50 68 6f 6e 65 31",
        ));
        assert_eq!(devs.len(), 2);
        assert_eq!((devs[0].mac, devs[0].name.as_str(), devs[0].connected, devs[0].this_device),
                   (0x020000000001, "PC1", true, true));
        assert_eq!((devs[1].name.as_str(), devs[1].connected, devs[1].this_device), ("Test Phone1", false, false));
        assert_eq!(multipoint_op(0x020000000002, device_op::CONNECT).1, hex("01 02 00 00 00 00 02 01"));
        assert_eq!(find_buds(true), (0x0400, vec![1]));
        assert_eq!(parse_gesture_event(&hex("01 01 02 01 00")), Some(GestureEvent { side: 1, gesture: 0x0201, action: 1 }));
        let eq = CustomEq { slot: 4, name: "Custom1".into(), active: false, lo: -6, hi: 6, gains: vec![0; 6] };
        assert_eq!(custom_eq_delete(&eq).1, hex("03 fa 06 04 00"));
        assert_eq!(&custom_eq_add("Mine", &[0; 6]).1[..9], &hex("01 fa 06 00 04 4d 69 6e 65")[..]);
    }

    #[test]
    fn sound_settings_round_trip() {
        let d = parse_dynamic_eq(&hex("00 03 fb 05 04 01 fb 05 00 02 fb 05 fe 03"));
        assert_eq!(d[0], Some(DynSlider { value: 4, lo: -5, hi: 5 }));
        assert_eq!(d[2].unwrap().value, -2);
        assert_eq!(dynamic_eq_set(2, 3, -5, 5).1, hex("fb 05 03 02"));
        assert_eq!(dynamic_eq_set(3, -9, -5, 5).1, hex("fb 05 fb 03"));

        let raw = hex("00 01 01 fa 06 04 07 43 75 73 74 6f 6d 31 06 32 00 00 fa 00 00 e8 03 06 a0 0f 00 40 1f 00 80 3e fb");
        let eqs = parse_custom_eqs(&raw);
        assert_eq!(eqs.len(), 1);
        let eq = &eqs[0];
        assert_eq!((eq.name.as_str(), eq.slot, eq.active, eq.lo, eq.hi), ("Custom1", 4, true, -6, 6));
        assert_eq!(eq.gains, vec![0, 0, 6, 0, 0, -5]);
        // byte-identical to what realme Link sent for the same edit
        let (c, p) = custom_eq_set(eq, &[0, 0, 6, 0, 0, 0]);
        assert_eq!(c, 0x0418);
        assert_eq!(p, hex("02 fa 06 04 07 43 75 73 74 6f 6d 31 06 3e 00 00 fa 00 00 e8 03 06 a0 0f 00 40 1f 00 80 3e 00"));
    }
}
