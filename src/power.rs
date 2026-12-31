use std::mem::zeroed;
use windows_sys::Win32::{
    Foundation::HWND,
    System::{
        Power::{
            GetSystemPowerStatus, RegisterPowerSettingNotification,
            UnregisterPowerSettingNotification, HPOWERNOTIFY, SYSTEM_POWER_STATUS,
        },
        SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING},
    },
    UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub plugged: Option<bool>,
    pub charging: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    Plugged,
    Unplugged,
    Low,
    Volume,
    UsbIn,
    UsbOut,
    BluetoothIn,
    BluetoothOut,
    AudioChanged,
    Todo,
}
impl Battery {
    pub fn read() -> Self {
        let mut s: SYSTEM_POWER_STATUS = unsafe { zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return Self::default();
        }
        Self {
            percent: if s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0 {
                Some(s.BatteryLifePercent)
            } else {
                None
            },
            plugged: match s.ACLineStatus {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
            charging: s.BatteryFlag != 255 && s.BatteryFlag & 8 != 0,
        }
    }
    pub fn alert_from(self, old: Self) -> Option<Alert> {
        if let (Some(before), Some(after)) = (old.plugged, self.plugged) {
            if before != after {
                return Some(if after {
                    Alert::Plugged
                } else {
                    Alert::Unplugged
                });
            }
        }
        if self.plugged == Some(false)
            && old.percent.is_some_and(|x| x > 20)
            && self.percent.is_some_and(|x| x <= 20)
        {
            return Some(Alert::Low);
        }
        None
    }
}
pub struct Watch(Vec<HPOWERNOTIFY>);
impl Watch {
    pub fn start(hwnd: HWND) -> Self {
        let mut h = Vec::new();
        for guid in [&GUID_ACDC_POWER_SOURCE, &GUID_BATTERY_PERCENTAGE_REMAINING] {
            let n = unsafe {
                RegisterPowerSettingNotification(hwnd, guid, DEVICE_NOTIFY_WINDOW_HANDLE)
            };
            if n != 0 {
                h.push(n);
            }
        }
        Self(h)
    }
    pub fn count(&self) -> usize {
        self.0.len()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        for &h in &self.0 {
            unsafe {
                UnregisterPowerSettingNotification(h);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_alert_only_on_transitions() {
        let a = Battery {
            percent: Some(50),
            plugged: Some(false),
            charging: false,
        };
        let b = Battery {
            plugged: Some(true),
            charging: true,
            ..a
        };
        assert_eq!(b.alert_from(a), Some(Alert::Plugged));
        assert_eq!(b.alert_from(b), None);
        assert_eq!(
            Battery {
                percent: Some(20),
                ..a
            }
            .alert_from(a),
            Some(Alert::Low)
        );
        assert_eq!(a.alert_from(b), Some(Alert::Unplugged));
    }
}
