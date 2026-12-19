// Windows virtual-key codes, grouped for the key picker.
export const KEY_GROUPS = [
  ["Letters", [...Array(26)].map((_, i) => [0x41 + i, String.fromCharCode(65 + i)])],
  ["Digits", [...Array(10)].map((_, i) => [0x30 + i, String(i)])],
  ["F1–F12", [...Array(12)].map((_, i) => [0x70 + i, `F${i + 1}`])],
  ["F13–F24", [...Array(12)].map((_, i) => [0x7c + i, `F${i + 13}`])],
  ["Editing", [[0x0d, "Enter"], [0x1b, "Esc"], [0x20, "Space"], [0x09, "Tab"], [0x08, "Backspace"],
    [0x2e, "Delete"], [0x2d, "Insert"], [0x24, "Home"], [0x23, "End"], [0x21, "Page Up"], [0x22, "Page Down"],
    [0x25, "Left"], [0x26, "Up"], [0x27, "Right"], [0x28, "Down"], [0x2c, "Print Screen"], [0x13, "Pause"],
    [0x14, "Caps Lock"], [0x91, "Scroll Lock"], [0x5d, "Menu"]]],
  ["Media", [[0xb3, "Play/Pause"], [0xb0, "Next track"], [0xb1, "Prev track"], [0xb2, "Stop"],
    [0xad, "Mute"], [0xae, "Volume down"], [0xaf, "Volume up"], [0xa6, "Browser back"], [0xa7, "Browser forward"]]],
  ["Numpad", [...[...Array(10)].map((_, i) => [0x60 + i, `Num ${i}`]), [0x6a, "Num *"], [0x6b, "Num +"],
    [0x6d, "Num -"], [0x6e, "Num ."], [0x6f, "Num /"], [0x90, "Num Lock"]]],
  ["Symbols", [[0xba, ";"], [0xbb, "="], [0xbc, ","], [0xbd, "-"], [0xbe, "."], [0xbf, "/"], [0xc0, "`"],
    [0xdb, "["], [0xdc, "\\"], [0xdd, "]"], [0xde, "'"], [0xe2, "<>"]]],
  ["Modifiers", [[0xa2, "Left Ctrl"], [0xa3, "Right Ctrl"], [0xa0, "Left Shift"], [0xa1, "Right Shift"],
    [0xa4, "Left Alt"], [0xa5, "Right Alt"], [0x5b, "Left Win"], [0x5c, "Right Win"]]],
];

const KEY_NAMES = Object.fromEntries(KEY_GROUPS.flatMap(([, keys]) => keys));
export const keyName = (vk) => KEY_NAMES[vk] ?? `VK 0x${vk.toString(16).toUpperCase().padStart(2, "0")}`;
export const MODS = [[1, "Ctrl"], [2, "Shift"], [4, "Alt"], [8, "Win"]];
