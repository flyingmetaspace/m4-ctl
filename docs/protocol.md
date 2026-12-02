# MOMENTUM 4 GAIA3 protocol (Rust implementation)

This crate set talks to a Sennheiser MOMENTUM 4 over Classic Bluetooth SPP
(RFCOMM) using GAIA v3. It targets the **MOMENTUM 4** only.

## Source of truth

The official app's device model is vendored from the analysed Smart Control
assets and is authoritative for command ids and payload layouts:

- [`app/src/main/assets/app/m4.json`](../app/src/main/assets/app/m4.json) — all
  properties, GAIA ids, notifications and error ids.
- [`app/src/main/assets/app/features/`](../app/src/main/assets/app/features/) —
  `user-eq-2.json`, `audio-mode-1.json`, `sound-personalization-1.json`.

`crates/m4-protocol/src/catalog.rs` mirrors `m4.json`. When a doc and `m4.json`
disagree, `m4.json` wins.

## Framing

SPP frame: `FF 03 00 LL`, then vendor (`u16` BE), command word (`u16` BE) and
`LL` payload bytes. No checksum. The 16-bit command word packs the feature id
(bits 15..9), the packet type (bits 8..7: 0 command, 1 notification,
2 response, 3 error) and the command number (bits 6..0).

Replies are matched by vendor + command: a response is the command word with
bit `0100` set, an error with `0180`. Late replies to a request that already
timed out are dropped before the next request is sent, so they can never
acknowledge a later command.

## Commands we drive

| Setting | Write | Read |
| --- | --- | --- |
| ANC enabled | `1A04` | `1A05` |
| ANC mode table `[id,state]` | `1A00` | `1A01` |
| ANC level 0..100 | `1A02` | `1A03` |
| Transparent hearing | `1804` | `1805` |
| Auto-pause on transparency | `1800` | `1801` |
| Equalizer config | — | `1000` |
| EQ all gains / one band / frequency | `1001` | `1003` / `1002` / `100B` |
| Bass boost | `1008` | `1009` |
| Sound mode | `0803` | `0804` |
| On-head detection | `0400` | `0401` |
| Smart pause | `080C` | `080D` |
| Auto-answer | `080A` | `080B` |
| Comfort call | `0814` | `0815` |
| Touch lock (inverted) | `1606` | `1607` |
| Prompts | `0801` | `0802` |
| Prompt language | — | `0807` |
| Auto power-off timer | `0600` | `0601` |
| Multipoint | `1402` | `1400`,`1401`,`1404`,`1407`,`1409` |
| Rename (localName) | `2801` | `2802` |
| Battery / charging | — | `0603` / `0602` |
| Firmware / model | — | `1201` / `1206` |
| Codec / wear / serial | — | `0800` / `0402` / `001D:0003` |
| BT compatibility | `0405` | `0406` |

Blocked forever by policy: firmware update, factory reset, pairing
delete/disconnect, and the MOMENTUM-5-only spatial controls.

## Safety rules enforced by the code

- Every write is read back and compared; a mismatch is an error, never a silent
  success (`crates/m4-core/src/service.rs`).
- Related settings the device changes as a side effect are restored.
- The touch lock is inverted: `true` in the UI means gestures work.
- Unknown model or firmware is read-only (`FeatureGate`).
- A payload that does not match the documented layout is a decode error so the
  caller re-reads instead of trusting a fabricated value.

## Transports

- Windows: WinRT `Devices::Bluetooth::Rfcomm` + `StreamSocket` with a bounded,
  watchdogged reader (`crates/m4-transport/src/windows_impl.rs`).
- macOS (not built yet): the `Transport` trait is the seam for an IOBluetooth
  implementation.
