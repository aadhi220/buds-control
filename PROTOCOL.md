# realme Buds control protocol

Verified against a realme Buds T310, firmware 1.1.0.45.

## Transport

Bluetooth Classic RFCOMM to service UUID `0000079a-d102-11e1-9b23-00025b00a5a5`. Some models (T200, Air 6 Pro) use the standard SPP UUID `00001101-0000-1000-8000-00805f9b34fb` instead. The buds must already be connected for audio. The control link runs alongside it, and each host in a multipoint pair gets its own link.

## Frame

```
AA  <len: unsigned LEB128>  <hdr: u16 LE>  <cmd: u16 LE>  <seq: u8>  <plen: u16 LE>  <payload[plen]>
```

- `len` = 7 + plen (bytes after the length field).
- Host sends `hdr = 0`. The buds reply with `hdr = 0` to requests and `hdr = 8` on some pushes.
- A response code is the request code | 0x8000. The first payload byte of a response is a status: `00` = OK, `01` = rejected or bad parameters.
- Send one request at a time and wait for its response (2 s timeout, retry). Pushes can arrive between them.
- The buds send `0x0501` (empty, hdr 8) unprompted after some requests. Ignore it.

## Commands

| Code | Name | Request payload | Response payload (after status `00`) |
|---|---|---|---|
| 0100 | Handshake | – | 8 bytes, likely a capability bitmap (`bf 1f 5a 20 45 04 40 00` on the T310) |
| 0103 | Product ID | – | 3 bytes LE: `12 3c 06` = product `063C12` (T310) |
| 0105 | Firmware | – | `NN` + ASCII `part,kind,version,...` (kind 2 = firmware) |
| 0106 | Battery | – | `count (idx level)*` with idx 1=L 2=R 3=case, level bit7 = charging; `FF` or `00` = not reporting (a bud can briefly report `00` while going into the case) |
| 0108 | Touch config | `02 03 01` | `count (side gesture:u16LE action)*` |
| 0109 | Wear status | – | `count (side state)*` with state 0 = in case, 1 = out of case. The T310 has no in-ear sensor and reports 1 whether the bud is in an ear or in a hand. Changes are pushed instantly on topic `02`. |
| 010C | ANC read | `param 01` | `param 01 value` |
| 010D | Misc read | `count type*` | `count (type value)*` |
| 010F | EQ preset read | – | `preset` |
| 0110 | Volume enhancer read | – | `00`/`01` |
| 0112 | Multipoint devices | – | `count (mac:6 reserved state self nlen name)*`; state `02` = connected, self `01` = the asking device |
| 0114 | Fit test result | – | `01` good, `02` left poor, `03` right poor, `04` both poor (not exposed) |
| 0122 | Custom EQs read | – | `count (active min max slot nlen name nbands (freq:u16LE gain:i8)*)*` |
| 012C | Dynamic audio sliders | – | `count (min max value band)*`, all signed bytes |
| 0406 | EQ preset set | `preset` | ack |
| 0407 | Volume enhancer set | `00`/`01` | ack |
| 0418 | Custom EQ add / modify / delete | `op min max slot nlen name [nbands (freq:u16LE gain:i8)*]`; op `01` add (slot `00`, buds assign one), `02` modify (also activates), `03` delete (no name or bands) | `00 slot` |
| 040B | Multipoint device action | `01 mac:6 op`; op `00` disconnect, `01` connect, `02` forget | ack |
| 041B | Dynamic audio slider set | `min max value band` (e.g. `fb 05 04 01` = Low +4) | ack |
| 0205 | Subscribe | `09 type*` | ack |
| 0401 | Touch set | `01 side gesture:u16LE action` | ack |
| 0403 | Misc set | `type value` | ack |
| 0404 | ANC set | `param 01 value` | ack |
| 0400 | Find buds | `01` start / `00` stop | ack (plays a loud tone) |
| 0200 | Supported push topics | – | `count topic*` (`01 02 03 04 05 06 0d f1 f4` on the T310) |

### Values

- **ANC param**: `01` = mode, `02` = press-and-hold cycle (bitmask of modes, at least 2).
- **ANC mode**: `01` off, `02` transparency, `08` noise cancelling.
- **Side**: `01` left, `02` right, `04` both.
- **Gesture**: `0201` double tap, `0301` triple tap, `0401` press and hold.
- **Action**: `00` none, `01` play/pause, `04` voice assistant, `05` previous, `06` next, `08` switch noise control, `0A` switch device (dual connection), `0B` volume up, `0C` volume down, `11` game mode.
- **Misc type**: `04` in-ear detection, `06` game mode, `08` auto-answer, `09` volume enhancer (some models), `11` multipoint (dual-device), `18` high-res codec, `1A` wind-noise reduction, `1B` spatial audio, `1D` dynamic audio, `26` find phone. Value `00`/`01`. Unknown ids read back as `00`, so a read alone does not prove support. To test support, **write the current value back**: supported ids ack `00`, unsupported ones ack `01`, and nothing changes. On the T310 this finds exactly nine: `06` game, `09` (unknown on this model; off), `0D` (unknown; off), `11` dual-device (on), `1A` wind-noise (on), `1B` spatial (off), `1D` dynamic audio (on), `1E` (unknown; **on**), `26` find phone (off). In-ear detection (`04`) and auto-answer (`08`) are not supported.
- **EQ preset**: `00` Original, `01` Deep Bass, `02` Serenade, `03` Clear Bass, `04` Custom.
- **Dynamic audio band**: `01` low, `02` mid, `03` high; range -5..+5.
- **Custom EQ**: range -6..+6 dB. realme Link writes bands at 62, 250, 1000, 4000, 8000, 16000 Hz (the read reports the first one as 50). The first byte of a read entry is 1 if that custom EQ is active. A write uses `02` there, and `01` creates a new slot.

## Pushes (`0204`)

After subscribing (`0205` with `09 01 02 03 05 06`), the buds push `0204` frames. The first payload byte is the topic:

- `01` battery: the rest has the same layout as the 0106 response
- `02` wear status
- `03` ANC: `03 param 01 value`
- `05` game mode
- `04` sound settings or fit-test result (payload not decoded; the apps re-read sound state)
- `06` multipoint list changed
- `0D` dual-connection state changed
- `0E` ear scan, `0F` spatial audio, `10` codec / high-res state (other models)
- `F1` **live gesture event**: `F1 side button gesture-type action [scene]`, e.g. `F1 01 01 02 01` = left, double tap, play/pause
- `F2` button event

The subscription ack echoes each requested topic with `00` (accepted) or `01` (rejected). realme Link subscribes with `09 01 02 03 04 05 06 f4 0d f1`.

The buds also send an empty `0501` (hdr 8) after connecting, and when their gesture assignments change.

## Not yet mapped

### `0129`: live diagnostics

`0129 <n>` returns `00 <n>` followed by a buffer of small typed records. The reply is about 1.4 × n bytes; `n` = `0x53` (83) is the size realme Link appears to use. Without a size it answers only intermittently. The contents change on every read. One record is clear:

- `08 01 <L> 02 <R>`: signed dBm per bud (left `01`, right `02`), typically −45 to −65. It's present only while the buds are in use, and jitters by a few dB between reads. Very likely **radio signal strength (RSSI)**; this hasn't been confirmed by changing the distance.

Other records seen: `05`, `06`, `09 0f`, `0a`. Meaning unknown.

### Still unknown

These queries answer on the T310, but their meaning is still unknown:

```
0101 (any payload) -> 00 0f 10
0102 -> 00 9a 07                (0x079a, same as the service UUID)
0104 -> 00 31 31 34             ("114")
0107 -> 00 01 01 03
010B -> 00 02                   (stayed 02 with the phone's Bluetooth off; not the connected-device count)
010E -> 00 12 3c 06             (same as the product id)
0120 -> 00 03                   (probably the number of custom EQ slots: new slots are numbered from 04)
012A (01) -> 00 01 01 00 00 00
0300 -> 00 xx 00 00 00 80 00 00 00 10 da a5 9b 36   (xx changes on every read with no pattern; the rest is constant)
```

Nothing above `012C` answers. Noise-cancelling levels aren't supported: ANC params beyond `02` are rejected. Spatial audio (`041E`) and the fit test (`0405` start, `0114` result) are deliberately not implemented here. The T310 does answer `0114` with `01` (good fit). The names of many commands above come from BudsLink, an open-source desktop app that supports other OPPO/realme models. To capture a feature, turn on "Bluetooth HCI snoop log" in Android developer options, restart Bluetooth, use the feature in realme Link, pull `adb bugreport`, and read `FS/data/misc/bluetooth/logs/btsnoop_hci.log`. Every frame starts with `AA`.
