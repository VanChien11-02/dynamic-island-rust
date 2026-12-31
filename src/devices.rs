use crate::power::Alert;
use std::mem::{size_of, zeroed};
use windows::{
    core::{implement, PCWSTR},
    Win32::{
        Media::Audio::{
            eMultimedia, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
            IMMNotificationClient_Impl, MMDeviceEnumerator, DEVICE_STATE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
        UI::Shell::PropertiesSystem::PROPERTYKEY,
    },
};
use windows_sys::Win32::{
    Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE,
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};
pub const AUDIO_CHANGED: u32 = WM_APP + 6;

#[implement(IMMNotificationClient)]
struct AudioCallback {
    hwnd: usize,
}
impl IMMNotificationClient_Impl for AudioCallback_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && role == eMultimedia {
            unsafe {
                PostMessageW(self.hwnd as HWND, AUDIO_CHANGED, 0, 0);
            }
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}
struct AudioWatch {
    enumerator: IMMDeviceEnumerator,
    callback: IMMNotificationClient,
}
impl AudioWatch {
    fn start(hwnd: HWND) -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let result = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let callback: IMMNotificationClient = AudioCallback {
                    hwnd: hwnd as usize,
                }
                .into();
                enumerator.RegisterEndpointNotificationCallback(&callback)?;
                Ok(Self {
                    enumerator,
                    callback,
                })
            })();
            if result.is_err() {
                CoUninitialize();
            }
            result
        }
    }
}
impl Drop for AudioWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.callback);
        }
    }
}
pub struct Watch {
    usb: HDEVNOTIFY,
    audio: Option<AudioWatch>,
}
impl Watch {
    pub fn start(hwnd: HWND) -> Self {
        let usb = unsafe {
            let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = zeroed();
            filter.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
            filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
            filter.dbcc_classguid = GUID_DEVINTERFACE_USB_DEVICE;
            RegisterDeviceNotificationW(
                hwnd,
                (&filter as *const DEV_BROADCAST_DEVICEINTERFACE_W).cast(),
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        Self {
            usb,
            audio: AudioWatch::start(hwnd).ok(),
        }
    }
    pub fn usb_ok(&self) -> bool {
        !self.usb.is_null()
    }
    pub fn audio_ok(&self) -> bool {
        self.audio.is_some()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if !self.usb.is_null() {
            unsafe {
                UnregisterDeviceNotification(self.usb);
            }
        }
        if let Some(audio) = self.audio.take() {
            drop(audio);
            unsafe {
                CoUninitialize();
            }
        }
    }
}
pub fn usb_alert(event: WPARAM, lp: LPARAM) -> Option<Alert> {
    let alert = match event as u32 {
        DBT_DEVICEARRIVAL => Alert::UsbIn,
        DBT_DEVICEREMOVECOMPLETE => Alert::UsbOut,
        _ => return None,
    };
    if lp == 0 {
        return None;
    }
    unsafe {
        let header = &*(lp as *const DEV_BROADCAST_HDR);
        if header.dbch_devicetype != DBT_DEVTYP_DEVICEINTERFACE
            || header.dbch_size < size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32
        {
            return None;
        }
        let dev = &*(lp as *const DEV_BROADCAST_DEVICEINTERFACE_W);
        let guid = dev.dbcc_classguid;
        let usb = GUID_DEVINTERFACE_USB_DEVICE;
        if guid.data1 == usb.data1
            && guid.data2 == usb.data2
            && guid.data3 == usb.data3
            && guid.data4 == usb.data4
        {
            Some(alert)
        } else {
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usb_arrival_removal_and_unrelated_event() {
        let mut d: DEV_BROADCAST_DEVICEINTERFACE_W = unsafe { zeroed() };
        d.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        d.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        d.dbcc_classguid = GUID_DEVINTERFACE_USB_DEVICE;
        let lp = (&d as *const DEV_BROADCAST_DEVICEINTERFACE_W) as LPARAM;
        assert_eq!(
            usb_alert(DBT_DEVICEARRIVAL as usize, lp),
            Some(Alert::UsbIn)
        );
        assert_eq!(
            usb_alert(DBT_DEVICEREMOVECOMPLETE as usize, lp),
            Some(Alert::UsbOut)
        );
        assert_eq!(usb_alert(DBT_DEVNODES_CHANGED as usize, lp), None);
        d.dbcc_classguid.data1 = 0;
        let lp = (&d as *const DEV_BROADCAST_DEVICEINTERFACE_W) as LPARAM;
        assert_eq!(usb_alert(DBT_DEVICEARRIVAL as usize, lp), None);
    }
}
