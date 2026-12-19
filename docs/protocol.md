# FootSwitch configuration protocol

Notes on how PCsensor / iKKEGOL "FootSwitch" pedals are configured over USB, worked out from the
vendor's FootSwitch 7.4.4 software. PEDAL//CTRL uses this to read what each pedal sends and, when
needed, to program it. [`tools/footswitch.py`](../tools/footswitch.py) is a dependency-free
command-line tool built on the same notes.

## Device

| | |
|---|---|
| USB ID | `1A86:E026` (QinHeng / WCH chip), product string `FootSwitch` |
| Firmware seen | `FS2020U1IR_V4.7` |
| Keyboard | Interface 0, a standard HID keyboard (Windows' own driver) |
| Configuration | Interface 1, vendor HID, 8-byte input and output reports |

Each report is sent with report ID `0` (9 bytes on the wire). A few models (`1A86:E0B0`,
`3553:C003`, `3553:C010`) use report ID `1` instead.

## Commands

Bytes after the report ID:

| Command | Bytes | Reply |
|---|---|---|
| Firmware string | `01 83 08` | Up to 4 reports of 8 ASCII bytes |
| Read pedal *n* | `01 82 08 n` | One 8-byte slot (see below) |
| Begin programming | `01 80 80 01` | None; wait ~500 ms |
| Write pedal *n* | `01 81 08 n`, then the 8-byte slot | None; ~25 ms between reports |

Programming writes every pedal in one go: send *begin*, then a header and a slot for each pedal.
The configuration is stored in the pedal's flash and survives unplugging.

## Slot layout

| Byte | Meaning |
|---|---|
| 0 | Length, `08` for a single key |
| 1 | Type. Bit 7 set = *tap* (one press per step), clear = *hold* (key follows the pedal) |
| 2 | Modifier bitmask: LCtrl `01`, LShift `02`, LAlt `04`, LWin `08`, RCtrl `10`, RShift `20`, RAlt `40`, RWin `80` |
| 3… | HID usage IDs (USB HID Usage Tables, page `0x07`) |

Types (low 7 bits of byte 1): `01` key, `02` mouse, `04` text string, `06` key combination,
`0A` macro, `0B` MIDI.

Examples: `08 01 00 68` = F13 while held, `08 81 00 6A` = F15 tapped, `08 01 01 06` = Ctrl+C held.
F13 to F24 are usages `68` to `73`.

## How PEDAL//CTRL uses it

The app needs each pedal to send a key no keyboard has, so it can catch that key everywhere without
swallowing a real one. If every pedal already sends its own F13–F24 key in hold mode, nothing is
written. Otherwise the pedals are programmed to F22, F23 and F24 (hold).
