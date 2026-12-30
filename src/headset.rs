use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;

#[derive(Debug, Clone)]
pub struct BluetoothEvent {
    pub name: String,
    pub connected: bool,
}

pub fn spawn_bluetooth_watcher(queue: Arc<Mutex<Vec<BluetoothEvent>>>) {
    std::thread::spawn(move || {
        let mut known: HashMap<String, bool> = HashMap::new();
        let mut first = true;
        let selector = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        );
        let Ok(sel_str) = selector else { return };

        loop {
            let mut current: HashMap<String, String> = HashMap::new();
            if let Ok(devs) = DeviceInformation::FindAllAsyncAqsFilter(&sel_str)
                .and_then(|op| op.get())
            {
                let count = devs.Size().unwrap_or(0);
                for i in 0..count {
                    if let Ok(dev) = devs.GetAt(i) {
                        let id = dev.Id().map(|h| h.to_string_lossy()).unwrap_or_default();
                        let name = dev.Name().map(|h| h.to_string_lossy()).unwrap_or_default();
                        if !id.is_empty() && !name.is_empty() {
                            current.insert(id, name);
                        }
                    }
                }
            }

            if !first {
                for (id, name) in &current {
                    if !known.get(id).copied().unwrap_or(false) {
                        if let Ok(mut q) = queue.lock() {
                            q.push(BluetoothEvent {
                                name: name.clone(),
                                connected: true,
                            });
                        }
                    }
                }
                let disconnected: Vec<String> = known
                    .iter()
                    .filter(|(id, was)| **was && !current.contains_key(*id))
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in disconnected {
                    known.insert(id, false);
                }
            }
            for id in current.keys() {
                known.insert(id.clone(), true);
            }
            first = false;
            std::thread::sleep(Duration::from_secs(4));
        }
    });
}
