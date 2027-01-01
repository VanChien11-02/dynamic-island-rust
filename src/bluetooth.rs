use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
};
use windows::{
    core::{Interface, HSTRING},
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{
            DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
        },
    },
    Foundation::{
        Collections::{IIterable, IMapView},
        EventRegistrationToken, IPropertyValue, TypedEventHandler,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::*,
        Properties::{DEVPROPKEY, DEVPROP_TYPE_BYTE},
    },
    Foundation::HWND,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

pub const UPDATE: u32 = WM_APP + 9;
const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const BATTERY: &str = "System.Devices.BatteryLife";
// Windows Bluetooth driver property, observed on the HFP device node.
const DRIVER_BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const NAME: &str = "System.ItemNameDisplay";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub battery: Option<u8>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    pub connected: bool,
    pub name: String,
}
#[derive(Clone, Default)]
struct Endpoint {
    name: String,
    address: Option<String>,
    container: Option<String>,
    reported: Option<u8>,
    cached: Option<u8>,
}
impl Endpoint {
    fn group<'a>(&'a self, id: &'a str) -> &'a str {
        self.container
            .as_deref()
            .or(self.address.as_deref())
            .unwrap_or(id)
    }
    fn display_name(&self) -> String {
        if self.name.trim().is_empty() {
            "Bluetooth device".into()
        } else {
            self.name.clone()
        }
    }
}
type Properties = IMapView<HSTRING, windows::core::IInspectable>;
fn property(props: &Properties, key: &str) -> Option<IPropertyValue> {
    props.Lookup(&HSTRING::from(key)).ok()?.cast().ok()
}
fn valid_percent(value: u32) -> Option<u8> {
    (value <= 100).then_some(value as u8)
}
fn percent(props: &Properties, key: &str) -> Option<u8> {
    let p = property(props, key)?;
    p.GetUInt8()
        .ok()
        .map(u32::from)
        .or_else(|| p.GetUInt32().ok())
        .and_then(valid_percent)
}
fn normalize_address(s: &str) -> Option<String> {
    let a: String = s.chars().filter(|c| *c != ':' && *c != '-').collect();
    (a.len() == 12 && a.chars().all(|c| c.is_ascii_hexdigit())).then(|| a.to_ascii_uppercase())
}
fn endpoint(info: &DeviceInformation, id: &str) -> Endpoint {
    let name = info
        .Name()
        .ok()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let mut e = Endpoint {
        name,
        ..Default::default()
    };
    if let Ok(p) = info.Properties() {
        e.address = property(&p, ADDRESS)
            .and_then(|v| v.GetString().ok())
            .and_then(|v| normalize_address(&v.to_string_lossy()));
        e.container = property(&p, CONTAINER)
            .and_then(|v| v.GetGuid().ok())
            .filter(|g| *g != windows::core::GUID::zeroed())
            .map(|g| format!("{g:?}"));
        e.reported = percent(&p, DRIVER_BATTERY).or_else(|| percent(&p, BATTERY));
    }
    // The Bluetooth AEP id ends in the remote address on Windows.
    if e.address.is_none() {
        e.address = id.rsplit('-').next().and_then(normalize_address);
    }
    e
}

#[derive(Default)]
struct Tracker {
    ready: bool,
    devices: HashMap<String, Endpoint>,
}
impl Tracker {
    fn added(&mut self, id: String, ep: Endpoint) -> Option<Event> {
        let known = self
            .devices
            .iter()
            .any(|(k, v)| v.group(k) == ep.group(&id));
        let name = ep.display_name();
        self.devices.insert(id, ep);
        (self.ready && !known).then_some(Event {
            connected: true,
            name,
        })
    }
    fn removed(&mut self, id: &str) -> Option<Event> {
        let ep = self.devices.remove(id)?;
        let still_connected = self.devices.iter().any(|(k, v)| v.group(k) == ep.group(id));
        (self.ready && !still_connected).then(|| Event {
            connected: false,
            name: ep.display_name(),
        })
    }
    fn snapshot(&self) -> Vec<Device> {
        if !self.ready {
            return vec![];
        }
        let mut groups: HashMap<&str, Device> = HashMap::new();
        for (id, ep) in &self.devices {
            let name = ep.display_name();
            let battery = ep.reported.or(ep.cached);
            groups
                .entry(ep.group(id))
                .and_modify(|d| {
                    if name < d.name || d.name == "Bluetooth device" {
                        d.name = name.clone();
                    }
                    if d.battery.is_none() {
                        d.battery = battery;
                    }
                })
                .or_insert(Device { name, battery });
        }
        let mut devices: Vec<_> = groups.into_values().collect();
        devices.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.battery.cmp(&b.battery))
        });
        devices
    }
}

pub struct Watch {
    watcher: DeviceWatcher,
    tokens: [EventRegistrationToken; 5],
    rx: mpsc::Receiver<Event>,
    state: Arc<Mutex<Tracker>>,
    refreshing: Arc<AtomicBool>,
}
fn post(hwnd: usize) {
    unsafe {
        PostMessageW(hwnd as HWND, UPDATE, 0, 0);
    }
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
        let classic = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let le = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let query = HSTRING::from(format!("({classic}) OR ({le})"));
        let props = IIterable::<HSTRING>::try_from(
            [ADDRESS, CONTAINER, BATTERY, DRIVER_BATTERY, NAME]
                .map(HSTRING::from)
                .to_vec(),
        )?;
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &query,
            &props,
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
                    if let Ok(id) = info.Id() {
                        let id = id.to_string_lossy();
                        let ep = endpoint(info, &id);
                        if let Ok(mut s) = added_state.lock() {
                            let event = s.added(id, ep);
                            if let Some(e) = event {
                                let _ = added_tx.send(e);
                            }
                            if s.ready {
                                post(hwnd);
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
                    if let Ok(mut s) = removed_state.lock() {
                        if let Some(e) = s.removed(&id.to_string_lossy()) {
                            let _ = tx.send(e);
                        }
                        if s.ready {
                            post(hwnd);
                        }
                    }
                }
            }
            Ok(())
        }))?;
        let updated_state = state.clone();
        let updated = watcher.Updated(&TypedEventHandler::<
            DeviceWatcher,
            DeviceInformationUpdate,
        >::new(move |_, info| {
            if let Some(info) = info.as_ref() {
                if let (Ok(id), Ok(p)) = (info.Id(), info.Properties()) {
                    if let Ok(mut s) = updated_state.lock() {
                        let mut changed = false;
                        if let Some(e) = s.devices.get_mut(&id.to_string_lossy()) {
                            if p.HasKey(&HSTRING::from(BATTERY)).unwrap_or(false)
                                || p.HasKey(&HSTRING::from(DRIVER_BATTERY)).unwrap_or(false)
                            {
                                let next =
                                    percent(&p, DRIVER_BATTERY).or_else(|| percent(&p, BATTERY));
                                changed |= e.reported != next;
                                e.reported = next;
                            }
                            if let Some(name) = property(&p, NAME).and_then(|v| v.GetString().ok())
                            {
                                let name = name.to_string_lossy();
                                changed |= e.name != name;
                                e.name = name;
                            }
                        }
                        if s.ready && changed {
                            post(hwnd);
                        }
                    }
                }
            }
            Ok(())
        }))?;
        let completed_state = state.clone();
        let completed = watcher.EnumerationCompleted(&TypedEventHandler::<
            DeviceWatcher,
            windows::core::IInspectable,
        >::new(move |_, _| {
            if let Ok(mut s) = completed_state.lock() {
                s.ready = true;
                post(hwnd);
            }
            Ok(())
        }))?;
        let stopped_state = state.clone();
        let stopped = watcher.Stopped(&TypedEventHandler::<
            DeviceWatcher,
            windows::core::IInspectable,
        >::new(move |_, _| {
            if let Ok(mut s) = stopped_state.lock() {
                s.ready = false;
                s.devices.clear();
                post(hwnd);
            }
            Ok(())
        }))?;
        watcher.Start()?;
        Ok(Self {
            watcher,
            tokens: [added, removed, updated, completed, stopped],
            rx,
            state,
            refreshing: Arc::new(AtomicBool::new(false)),
        })
    }
    pub fn latest(&self) -> Option<Event> {
        self.rx.try_iter().last()
    }
    pub fn snapshot(&self) -> Vec<Device> {
        self.state.lock().map(|s| s.snapshot()).unwrap_or_default()
    }
    pub fn ready(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.ready)
    }
    // Read cached driver values only on opening/refreshing the Bluetooth panel.
    pub fn refresh_batteries(&self, hwnd: HWND) {
        if self.refreshing.swap(true, Ordering::AcqRel) {
            return;
        }
        let state = self.state.clone();
        let flag = self.refreshing.clone();
        let hwnd = hwnd as usize;
        std::thread::spawn(move || {
            let addresses = state
                .lock()
                .map(|s| {
                    s.devices
                        .values()
                        .filter_map(|e| e.address.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let readings = driver_batteries(&addresses);
            if let Ok(mut s) = state.lock() {
                for e in s.devices.values_mut() {
                    if let Some(addr) = e.address.as_ref() {
                        if addresses.contains(addr) {
                            e.cached = readings.get(addr).copied().flatten();
                        }
                    }
                }
            }
            flag.store(false, Ordering::Release);
            post(hwnd);
        });
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveAdded(self.tokens[0]);
        let _ = self.watcher.RemoveRemoved(self.tokens[1]);
        let _ = self.watcher.RemoveUpdated(self.tokens[2]);
        let _ = self.watcher.RemoveEnumerationCompleted(self.tokens[3]);
        let _ = self.watcher.RemoveStopped(self.tokens[4]);
        let _ = self.watcher.Stop();
        unsafe {
            RoUninitialize();
        }
    }
}

const DRIVER_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: windows_sys::core::GUID {
        data1: 0x104ea319,
        data2: 0x6ee2,
        data3: 0x4701,
        data4: [0xbd, 0x47, 0x8d, 0xdb, 0xf4, 0x25, 0xbb, 0xe5],
    },
    pid: 2,
};
const SYSTEM_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: windows_sys::core::GUID {
        data1: 0x49cd1f76,
        data2: 0x5626,
        data3: 0x4b17,
        data4: [0xa4, 0xe8, 0x18, 0xb4, 0xaa, 0x1a, 0x22, 0x13],
    },
    pid: 10,
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn device_ids(enumerator: &str) -> Vec<String> {
    let filter = wide(enumerator);
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut size = 0;
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut size, filter.as_ptr(), flags) } != 0
        || size == 0
        || size > 1_000_000
    {
        return vec![];
    }
    let mut buf = vec![0u16; size as usize];
    if unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), buf.as_mut_ptr(), size, flags) } != 0 {
        return vec![];
    }
    buf.split(|c| *c == 0)
        .filter(|v| !v.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}
fn device_battery(id: &str) -> Option<u8> {
    let id = wide(id);
    let mut node = 0;
    if unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } != 0 {
        return None;
    }
    for key in [&DRIVER_KEY, &SYSTEM_KEY] {
        let mut kind = 0;
        let mut n = 1u32;
        let mut v = 0u8;
        if unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, &mut v, &mut n, 0) } == 0
            && kind == DEVPROP_TYPE_BYTE
            && n == 1
        {
            if let Some(v) = valid_percent(v as u32) {
                return Some(v);
            }
        }
    }
    None
}
fn matches_address(id: &str, addr: &str) -> bool {
    // Match a complete hexadecimal segment in the instance ID, never a friendly name.
    id.rsplit('\\')
        .next()
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_hexdigit())
        .any(|part| part.eq_ignore_ascii_case(addr))
        || id.split('\\').any(|part| {
            part.strip_prefix("DEV_")
                .is_some_and(|v| v.eq_ignore_ascii_case(addr))
        })
}
fn driver_batteries(addresses: &[String]) -> HashMap<String, Option<u8>> {
    let mut values: HashMap<String, (u8, Option<u8>)> = HashMap::new();
    if addresses.is_empty() {
        return HashMap::new();
    }
    for id in ["BTHENUM", "BTHLE", "BTHLEDEVICE"]
        .into_iter()
        .flat_map(device_ids)
    {
        for addr in addresses.iter().filter(|a| matches_address(&id, a)) {
            let Some(b) = device_battery(&id) else {
                continue;
            };
            let rank = if id.to_ascii_uppercase().contains("0000111E-") {
                2
            } else {
                1
            };
            values
                .entry(addr.clone())
                .and_modify(|(r, v)| {
                    if rank > *r {
                        *r = rank;
                        *v = Some(b);
                    } else if rank == *r && *v != Some(b) {
                        *v = None;
                    }
                })
                .or_insert((rank, Some(b)));
        }
    }
    values.into_iter().map(|(a, (_, v))| (a, v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ep(name: &str, addr: &str) -> Endpoint {
        Endpoint {
            name: name.into(),
            address: Some(addr.into()),
            ..Default::default()
        }
    }
    #[test]
    fn suppress_initial_devices_and_duplicate_events() {
        let mut t = Tracker::default();
        assert_eq!(t.added("a".into(), ep("Headphones", "001122334455")), None);
        assert!(t.snapshot().is_empty());
        t.ready = true;
        assert_eq!(t.snapshot().len(), 1);
        assert_eq!(t.added("b".into(), ep("Headphones", "001122334455")), None);
        assert_eq!(t.snapshot().len(), 1);
        assert_eq!(t.removed("unknown"), None);
        assert_eq!(t.removed("a"), None);
        assert_eq!(
            t.removed("b"),
            Some(Event {
                connected: false,
                name: "Headphones".into()
            })
        );
        assert!(t.snapshot().is_empty());
        assert_eq!(
            t.added("a".into(), ep("Headphones", "001122334455")),
            Some(Event {
                connected: true,
                name: "Headphones".into()
            })
        );
    }
    #[test]
    fn battery_bounds_and_identity() {
        assert_eq!(valid_percent(0), Some(0));
        assert_eq!(valid_percent(100), Some(100));
        assert_eq!(valid_percent(101), None);
        assert_eq!(
            normalize_address("AA:BB:CC:DD:EE:FF"),
            Some("AABBCCDDEEFF".into())
        );
        assert!(matches_address(
            r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}\7&123&1&AABBCCDDEEFF_C00000000",
            "AABBCCDDEEFF"
        ));
        assert!(matches_address(
            r"BTHLE\DEV_AABBCCDDEEFF\8&456",
            "AABBCCDDEEFF"
        ));
        assert!(!matches_address(
            r"BTHENUM\OTHER\AAAABBCCDDEEFF_C00000000",
            "AABBCCDDEEFF"
        ));
        let mut t = Tracker {
            ready: true,
            ..Default::default()
        };
        let mut a = ep("Device A", "AABBCCDDEEFF");
        a.cached = Some(60);
        t.added("a".into(), a);
        t.added("b".into(), ep("Device B", "001122334455"));
        assert_eq!(
            t.snapshot(),
            vec![
                Device {
                    name: "Device A".into(),
                    battery: Some(60)
                },
                Device {
                    name: "Device B".into(),
                    battery: None
                }
            ]
        );
    }
}
