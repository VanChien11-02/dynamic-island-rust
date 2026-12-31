use std::{
    collections::HashMap,
    sync::{mpsc, Arc, Mutex},
};
use windows::{
    core::HSTRING,
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{
            DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
        },
    },
    Foundation::{Collections::IIterable, EventRegistrationToken, TypedEventHandler},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 9;

#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    pub connected: bool,
    pub name: String,
}

#[derive(Default)]
struct Tracker {
    ready: bool,
    devices: HashMap<String, String>,
}
impl Tracker {
    fn added(&mut self, id: String, name: String) -> Option<Event> {
        let known = self.devices.insert(id, name.clone()).is_some();
        (self.ready && !known).then_some(Event {
            connected: true,
            name,
        })
    }

    fn removed(&mut self, id: &str) -> Option<Event> {
        let name = self.devices.remove(id)?;
        self.ready.then_some(Event {
            connected: false,
            name,
        })
    }
}

pub struct Watch {
    watcher: DeviceWatcher,
    tokens: [EventRegistrationToken; 4],
    rx: mpsc::Receiver<Event>,
    ready: Arc<Mutex<Tracker>>,
}
impl Watch {
    pub fn start(hwnd: HWND) -> windows::core::Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let result = Self::create(hwnd);
        if result.is_err() {
            unsafe {
                RoUninitialize();
            }
        }
        result
    }
    fn create(hwnd: HWND) -> windows::core::Result<Self> {
        // Query actual connected endpoints, not paired/advertising devices.
        let classic = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let le = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let query = HSTRING::from(format!("({classic}) OR ({le})"));
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &query,
            None::<&IIterable<HSTRING>>,
            DeviceInformationKind::AssociationEndpoint,
        )?;
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(Tracker::default()));
        let hwnd = hwnd as usize;
        let added_state = state.clone();
        let added_tx = tx.clone();
        let added = watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(
            move |_, info| {
                if let Some(info) = info.as_ref() {
                    if let (Ok(id), Ok(name)) = (info.Id(), info.Name()) {
                        if let Ok(mut state) = added_state.lock() {
                            if let Some(event) =
                                state.added(id.to_string_lossy(), name.to_string_lossy())
                            {
                                if added_tx.send(event).is_ok() {
                                    unsafe {
                                        PostMessageW(hwnd as HWND, UPDATE, 0, 0);
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            },
        ))?;
        let removed_state = state.clone();
        let removed = watcher.Removed(&TypedEventHandler::<
            DeviceWatcher,
            DeviceInformationUpdate,
        >::new(move |_, info| {
            if let Some(info) = info.as_ref() {
                if let Ok(id) = info.Id() {
                    if let Ok(mut state) = removed_state.lock() {
                        if let Some(event) = state.removed(&id.to_string_lossy()) {
                            if tx.send(event).is_ok() {
                                unsafe {
                                    PostMessageW(hwnd as HWND, UPDATE, 0, 0);
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        }))?;
        let updated = watcher
            .Updated(
                &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(|_, _| Ok(())),
            )?;
        let completed_state = state.clone();
        let completed = watcher.EnumerationCompleted(&TypedEventHandler::<
            DeviceWatcher,
            windows::core::IInspectable,
        >::new(move |_, _| {
            if let Ok(mut state) = completed_state.lock() {
                state.ready = true;
            }
            Ok(())
        }))?;
        watcher.Start()?;
        Ok(Self {
            watcher,
            tokens: [added, removed, updated, completed],
            rx,
            ready: state,
        })
    }

    pub fn latest(&self) -> Option<Event> {
        self.rx.try_iter().last()
    }

    pub fn ready(&self) -> bool {
        self.ready.lock().is_ok_and(|s| s.ready)
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveAdded(self.tokens[0]);
        let _ = self.watcher.RemoveRemoved(self.tokens[1]);
        let _ = self.watcher.RemoveUpdated(self.tokens[2]);
        let _ = self.watcher.RemoveEnumerationCompleted(self.tokens[3]);
        let _ = self.watcher.Stop();
        // The WinRT apartment is balanced by App's main-thread lifetime.
        unsafe {
            RoUninitialize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suppress_initial_devices_and_duplicate_events() {
        let mut t = Tracker::default();
        assert_eq!(t.added("a".into(), "Headphones".into()), None);
        t.ready = true;
        assert_eq!(t.added("a".into(), "Headphones".into()), None);
        assert_eq!(t.removed("unknown"), None);
        assert_eq!(
            t.removed("a"),
            Some(Event {
                connected: false,
                name: "Headphones".into()
            })
        );
        assert_eq!(t.removed("a"), None);
        assert_eq!(
            t.added("a".into(), "Headphones".into()),
            Some(Event {
                connected: true,
                name: "Headphones".into()
            })
        );
    }
}
