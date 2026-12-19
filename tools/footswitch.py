"""Minimal PCsensor FootSwitch (1A86:E026 and friends) config tool.

Pure stdlib (ctypes over Windows hid.dll / setupapi.dll); no drivers, no pip.
Protocol reverse engineered from FootSwitch 7.4.4 (DeviceADL.cs / NewForm.cs).

  python footswitch.py info            # firmware string + raw key slots
  python footswitch.py set 1 a 2 b 3 LCtrl+c   # program pedals (writes flash!)
  python footswitch.py set 3 tap:F15           # tap: = one tap per press instead of held
"""
import ctypes as C
import ctypes.wintypes as W
import sys
import time

VIDS = (0x1A86, 0x0C45, 0x413D, 0x248A, 0x3553)
PIDS = (0xE026, 0xE02C, 0xE02D, 0xE02B, 0x7403, 0x7404, 0x7405, 0xA006,
        0xE0B0, 0xA007, 0xB001, 0xC001, 0xC003, 0xC004, 0xC010)
SPECIAL = {(0x1A86, 0xE0B0), (0x3553, 0xC003), (0x3553, 0xC010)}  # use report ID 1

hid, setupapi, k32 = C.WinDLL("hid"), C.WinDLL("setupapi"), C.WinDLL("kernel32", use_last_error=True)
k32.CreateFileW.restype = W.HANDLE
k32.CreateEventW.restype = W.HANDLE
setupapi.SetupDiGetClassDevsW.restype = W.HANDLE


class GUID(C.Structure):
    _fields_ = [("d1", W.DWORD), ("d2", W.WORD), ("d3", W.WORD), ("d4", C.c_ubyte * 8)]


class IFDATA(C.Structure):
    _fields_ = [("cbSize", W.DWORD), ("guid", GUID), ("flags", W.DWORD), ("res", C.c_void_p)]


class ATTRS(C.Structure):
    _fields_ = [("Size", W.ULONG), ("VendorID", W.USHORT), ("ProductID", W.USHORT), ("Version", W.USHORT)]


class CAPS(C.Structure):
    _fields_ = [("Usage", W.USHORT), ("UsagePage", W.USHORT), ("InLen", W.USHORT),
                ("OutLen", W.USHORT), ("FeatLen", W.USHORT), ("rest", W.USHORT * 22)]


class OVERLAPPED(C.Structure):
    _fields_ = [("Internal", C.c_void_p), ("InternalHigh", C.c_void_p),
                ("Offset", W.DWORD), ("OffsetHigh", W.DWORD), ("hEvent", W.HANDLE)]


def hid_paths():
    g = GUID()
    hid.HidD_GetHidGuid(C.byref(g))
    info = setupapi.SetupDiGetClassDevsW(C.byref(g), None, None, 0x12)  # PRESENT|DEVICEINTERFACE
    i = 0
    while True:
        d = IFDATA(cbSize=C.sizeof(IFDATA))
        if not setupapi.SetupDiEnumDeviceInterfaces(W.HANDLE(info), None, C.byref(g), i, C.byref(d)):
            break
        need = W.DWORD()
        setupapi.SetupDiGetDeviceInterfaceDetailW(W.HANDLE(info), C.byref(d), None, 0, C.byref(need), None)
        buf = C.create_string_buffer(need.value)
        C.cast(buf, C.POINTER(W.DWORD))[0] = 8 if C.sizeof(C.c_void_p) == 8 else 6
        if setupapi.SetupDiGetDeviceInterfaceDetailW(W.HANDLE(info), C.byref(d), buf, need, None, None):
            yield C.wstring_at(C.addressof(buf) + 4)
        i += 1
    setupapi.SetupDiDestroyDeviceInfoList(W.HANDLE(info))


class Pedal:
    """The 9-byte in / 9-byte out vendor HID interface used for configuration."""

    def __init__(self):
        for path in hid_paths():
            h = k32.CreateFileW(path, 0xC0000000, 3, None, 3, 0x40000000, None)  # RW, share RW, overlapped
            if h in (None, W.HANDLE(-1).value):
                continue
            a = ATTRS(Size=C.sizeof(ATTRS))
            hid.HidD_GetAttributes(W.HANDLE(h), C.byref(a))
            pp, caps = C.c_void_p(), CAPS()
            ok = a.VendorID in VIDS and a.ProductID in PIDS and hid.HidD_GetPreparsedData(W.HANDLE(h), C.byref(pp))
            if ok:
                hid.HidP_GetCaps(pp, C.byref(caps))
                hid.HidD_FreePreparsedData(pp)
                if caps.InLen == 9 and caps.OutLen == 9:
                    self.h, self.path = W.HANDLE(h), path
                    self.rid = 1 if (a.VendorID, a.ProductID) in SPECIAL else 0
                    self.ev = W.HANDLE(k32.CreateEventW(None, True, False, None))
                    return
            k32.CloseHandle(W.HANDLE(h))
        raise SystemExit("No FootSwitch config interface found.")

    def _io(self, fn, buf, timeout_ms):
        ov = OVERLAPPED(hEvent=self.ev)
        k32.ResetEvent(self.ev)
        n = W.DWORD()
        if not fn(self.h, buf, len(buf), None, C.byref(ov)) and C.get_last_error() != 997:  # ERROR_IO_PENDING
            raise OSError(C.get_last_error())
        if k32.WaitForSingleObject(self.ev, timeout_ms) != 0:
            k32.CancelIo(self.h)
            k32.GetOverlappedResult(self.h, C.byref(ov), C.byref(n), True)
            return None
        k32.GetOverlappedResult(self.h, C.byref(ov), C.byref(n), False)
        return bytes(buf)

    def write(self, *data):
        buf = (C.c_ubyte * 9)(self.rid, *data)
        if self._io(k32.WriteFile, buf, 300) is None:
            raise TimeoutError("write timed out")

    def read(self, timeout_ms=300):
        r = self._io(k32.ReadFile, (C.c_ubyte * 9)(), timeout_ms)
        return r[1:] if r else None

    def drain(self):
        while self.read(30):
            pass

    def version(self):
        self.drain()
        self.write(0x01, 0x83, 0x08)
        out = b""
        for _ in range(4):
            r = self.read()
            if not r:
                break
            out += r
        return out.rstrip(b"\0").decode("ascii", "replace")

    def read_key(self, n):
        self.drain()
        self.write(0x01, 0x82, 0x08, n)
        return self.read()

    def program(self, slots):
        """slots: list of 8-byte payloads, one per pedal (1..N), all of them."""
        self.write(0x01, 0x80, 0x80, 0x01)  # begin programming
        time.sleep(0.5)
        for n, payload in enumerate(slots, 1):
            self.write(0x01, 0x81, 0x08, n)  # header: cmd, length, key number
            time.sleep(0.025)
            self.write(*payload)
            time.sleep(0.025)


# Modifier bitmask (byte 3) and a few HID usage IDs (byte 4); full list: USB HID Usage Tables, page 0x07.
MODS = {"lctrl": 1, "lshift": 2, "lalt": 4, "lwin": 8, "rctrl": 16, "rshift": 32, "ralt": 64, "rwin": 128}
KEYS = {**{chr(97 + i): 4 + i for i in range(26)}, **{str(i): 29 + i for i in range(1, 10)}, "0": 39,
        "enter": 40, "esc": 41, "backspace": 42, "tab": 43, "space": 44,
        **{f"f{i}": 57 + i for i in range(1, 13)}, **{f"f{i}": 91 + i for i in range(13, 25)},
        "right": 79, "left": 80, "down": 81, "up": 82, "pageup": 75, "pagedown": 78, "home": 74, "end": 77,
        "delete": 76, "insert": 73}


def key_payload(spec, hold=True):
    """'a', 'F13', 'LCtrl+LShift+s' -> 8-byte key slot. hold=False: one tap per press."""
    parts = [p.lower() for p in spec.split("+")]
    mods = sum(MODS[p] for p in parts if p in MODS)
    keys = [KEYS[p] for p in parts if p not in MODS]
    if len(keys) > 1:  # combination: type 0x06 / 0x86, keys from byte 4
        return [3 + len(parts), 0x06 if hold else 0x86, mods, *keys[:5]] + [0] * (5 - len(keys[:5]))
    return [0x08, 0x01 if hold else 0x81, mods, keys[0] if keys else 0, 0, 0, 0, 0]


if __name__ == "__main__":
    p = Pedal()
    if len(sys.argv) < 2 or sys.argv[1] == "info":
        print("interface:", p.path)
        print("firmware :", p.version())
        for n in (1, 2, 3):
            r = p.read_key(n)
            print(f"pedal {n}  :", r.hex(" ") if r else "no reply")
    elif sys.argv[1] == "set":
        args = sys.argv[2:]
        current = {n: list(p.read_key(n)) for n in (1, 2, 3)}
        for n, spec in zip(args[::2], args[1::2]):
            tap = spec.lower().startswith("tap:")
            current[int(n)] = key_payload(spec[4:] if tap else spec, hold=not tap)
        p.program([current[n] for n in (1, 2, 3)])
        print("written; re-read:", [p.read_key(n).hex(" ") for n in (1, 2, 3)])
