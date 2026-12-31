use std::ptr::null;
use windows::{
    core::implement,
    Win32::{
        Media::Audio::{
            eMultimedia, eRender,
            Endpoints::{
                IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                IAudioEndpointVolumeCallback_Impl,
            },
            IMMDeviceEnumerator, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
    },
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
pub const UPDATE: u32 = WM_APP + 4;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub available: bool,
    pub percent: u8,
    pub mute: bool,
}
#[implement(IAudioEndpointVolumeCallback)]
struct Callback {
    hwnd: usize,
}
impl IAudioEndpointVolumeCallback_Impl for Callback_Impl {
    fn OnNotify(&self, p: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(data) = unsafe { p.as_ref() } {
            let percent = (data.fMasterVolume.clamp(0.0, 1.0) * 100.0).round() as usize;
            unsafe {
                PostMessageW(
                    self.hwnd as HWND,
                    UPDATE,
                    percent,
                    if data.bMuted.as_bool() { 1 } else { 0 },
                );
            }
        }
        Ok(())
    }
}
struct Apartment;
impl Apartment {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
pub struct Audio {
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    _apartment: Apartment,
}
impl Audio {
    pub fn open(hwnd: HWND) -> windows::core::Result<Self> {
        let apartment = Apartment::new()?;
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let callback: IAudioEndpointVolumeCallback = Callback {
                hwnd: hwnd as usize,
            }
            .into();
            endpoint.RegisterControlChangeNotify(&callback)?;
            Ok(Self {
                endpoint,
                callback,
                _apartment: apartment,
            })
        }
    }
    pub fn read(&self) -> State {
        unsafe {
            match self.endpoint.GetMasterVolumeLevelScalar() {
                Ok(v) => State {
                    available: true,
                    percent: (v.clamp(0.0, 1.0) * 100.0).round() as u8,
                    mute: self
                        .endpoint
                        .GetMute()
                        .map(|x| x.as_bool())
                        .unwrap_or(false),
                },
                Err(_) => State::default(),
            }
        }
    }
    pub fn set(&self, pct: u8) -> windows::core::Result<()> {
        unsafe {
            self.endpoint
                .SetMasterVolumeLevelScalar(pct.min(100) as f32 / 100.0, null())
        }
    }
    pub fn toggle_mute(&self) -> windows::core::Result<()> {
        unsafe {
            self.endpoint
                .SetMute(!self.endpoint.GetMute()?.as_bool(), null())
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            let _ = self.endpoint.UnregisterControlChangeNotify(&self.callback);
        }
    }
}
