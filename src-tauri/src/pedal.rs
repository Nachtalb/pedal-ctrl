//! PCsensor FootSwitch config protocol (9-byte HID reports on interface 1).

use hidapi::{HidApi, HidDevice};
use std::{thread::sleep, time::Duration};

const IDS: &[(u16, u16)] = &[(0x1A86, 0xE026)];
const TIMEOUT_MS: i32 = 300;

/// Used when a pedal sends something the app can't safely intercept: F22, F23, F24.
const DEFAULT_USAGES: [u8; 3] = [0x71, 0x72, 0x73];

pub struct Pedal(HidDevice);

#[derive(serde::Serialize)]
pub struct Status {
    firmware: String,
    slots: Vec<String>,
    /// Virtual-key code each pedal sends; the hook intercepts these.
    #[serde(skip)]
    pub vks: [u32; 3],
}

impl Pedal {
    pub fn open() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let info = api
            .device_list()
            .find(|d| IDS.contains(&(d.vendor_id(), d.product_id())) && d.interface_number() == 1)
            .ok_or("Pedal not found")?;
        info.open_device(&api).map(Self).map_err(|e| e.to_string())
    }

    fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut buf = [0u8; 9];
        buf[1..=data.len()].copy_from_slice(data);
        self.0.write(&buf).map(drop).map_err(|e| e.to_string())
    }

    /// One 8-byte input report, or None on timeout.
    fn read(&self, timeout: i32) -> Option<[u8; 8]> {
        let mut buf = [0u8; 9];
        let n = self.0.read_timeout(&mut buf, timeout).ok()?;
        let data = match n {
            9 => &buf[1..9],
            8 => &buf[..8],
            _ => return None,
        };
        data.try_into().ok()
    }

    fn drain(&self) {
        while self.read(30).is_some() {}
    }

    pub fn firmware(&self) -> Result<String, String> {
        self.drain();
        self.write(&[0x01, 0x83, 0x08])?;
        let mut out = Vec::new();
        for _ in 0..4 {
            match self.read(TIMEOUT_MS) {
                Some(r) => out.extend_from_slice(&r),
                None => break,
            }
        }
        Ok(String::from_utf8_lossy(&out)
            .trim_end_matches('\0')
            .to_string())
    }

    pub fn read_slot(&self, n: u8) -> Result<[u8; 8], String> {
        self.drain();
        self.write(&[0x01, 0x82, 0x08, n])?;
        self.read(TIMEOUT_MS)
            .ok_or_else(|| format!("No reply for pedal {n}"))
    }

    pub fn program(&self, slots: &[[u8; 8]]) -> Result<(), String> {
        self.write(&[0x01, 0x80, 0x80, 0x01])?;
        sleep(Duration::from_millis(500));
        for (i, slot) in slots.iter().enumerate() {
            self.write(&[0x01, 0x81, 0x08, i as u8 + 1])?;
            sleep(Duration::from_millis(25));
            self.write(slot)?;
            sleep(Duration::from_millis(25));
        }
        Ok(())
    }

    /// Reads the pedals. Keeps what is set if every pedal sends its own F13–F24 key in hold
    /// mode (keys no keyboard has, so intercepting them is safe); otherwise programs F22–F24.
    pub fn status(&self) -> Result<Status, String> {
        let mut slots = (1..=3)
            .map(|n| self.read_slot(n))
            .collect::<Result<Vec<_>, _>>()?;
        let usages: Vec<u8> = slots.iter().map(|s| s[3]).collect();
        let usable = slots
            .iter()
            .all(|s| s[1] == 0x01 && s[2] == 0 && (0x68..=0x73).contains(&s[3]))
            && usages[0] != usages[1]
            && usages[1] != usages[2]
            && usages[0] != usages[2];
        if !usable {
            slots = DEFAULT_USAGES
                .map(|u| [0x08, 0x01, 0, u, 0, 0, 0, 0])
                .to_vec();
            self.program(&slots)?;
        }
        Ok(Status {
            firmware: self.firmware()?,
            vks: [0, 1, 2].map(|i| slots[i][3] as u32 - 0x68 + 0x7C), // HID F13 = 0x68, VK_F13 = 0x7C
            slots: slots.iter().map(describe).collect(),
        })
    }
}

fn describe(s: &[u8; 8]) -> String {
    let key = match s[3] {
        0x04..=0x1D => ((b'A' + s[3] - 0x04) as char).to_string(),
        0x3A..=0x45 => format!("F{}", s[3] - 0x39),
        0x68..=0x73 => format!("F{}", s[3] - 0x5B),
        k => format!("0x{k:02X}"),
    };
    let mode = if s[1] & 0x80 != 0 { "tap" } else { "hold" };
    match s[1] & 0x7F {
        0x01 if s[2] == 0 => format!("{key} ({mode})"),
        _ => s
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" "),
    }
}
