//! Paired-device discovery.
//!
//! On Windows this enumerates paired Bluetooth devices through WinRT and maps
//! each to a normalized `AA:BB:CC:DD:EE:FF` address. Devices are filtered by
//! name for Sennheiser/MOMENTUM so auto-connect has a deterministic target.

use serde::{Deserialize, Serialize};

/// A paired Bluetooth device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub name: String,
    pub address: String,
}

/// Validate and normalize `aa-bb-cc-dd-ee-ff` / `AA:BB:…` to upper colon form.
pub fn normalize_address(address: &str) -> Result<String, String> {
    let normalized = address.trim().replace('-', ":").to_ascii_uppercase();
    let parts: Vec<&str> = normalized.split(':').collect();
    let valid = parts.len() == 6
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()));
    if valid {
        Ok(normalized)
    } else {
        Err(format!("invalid Bluetooth address: {address}"))
    }
}

fn looks_like_headphones(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("sennheiser") || lower.contains("momentum") || lower.contains("m4aebt")
}

/// Filter paired devices down to likely Sennheiser headphones, sorted by name.
pub fn headphones(devices: Vec<PairedDevice>) -> Vec<PairedDevice> {
    let mut matched: Vec<PairedDevice> = devices
        .into_iter()
        .filter(|device| looks_like_headphones(&device.name))
        .collect();
    matched.sort_by(|a, b| a.name.cmp(&b.name));
    matched
}

/// Enumerate every paired Bluetooth device.
pub async fn list_paired_devices() -> Result<Vec<PairedDevice>, String> {
    #[cfg(windows)]
    {
        windows_list()
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos_impl::paired_devices()
    }
    #[cfg(target_os = "linux")]
    {
        crate::linux_impl::paired_devices().await
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Err("paired-device discovery is not implemented on this platform".to_string())
    }
}

/// Auto-connect target: the previously used address if still present,
/// otherwise the only match, otherwise the first by name.
pub async fn pick_headphones(preferred: Option<&str>) -> Result<Option<PairedDevice>, String> {
    let devices = headphones(list_paired_devices().await?);
    if let Some(preferred) = preferred {
        if let Some(found) = devices.iter().find(|d| d.address == preferred) {
            return Ok(Some(found.clone()));
        }
    }
    Ok(devices.into_iter().next())
}

#[cfg(windows)]
fn windows_list() -> Result<Vec<PairedDevice>, String> {
    use windows::Devices::Bluetooth::BluetoothDevice;
    use windows::Devices::Enumeration::DeviceInformation;

    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)
        .map_err(|error| error.to_string())?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&selector)
        .map_err(|error| error.to_string())?
        .get()
        .map_err(|error| error.to_string())?;

    let mut devices: Vec<PairedDevice> = Vec::new();
    for id in &found {
        let Ok(id_string) = id.Id().map(|h| h.to_string()) else {
            continue;
        };
        // The AQS id is `Bluetooth#Bluetooth<adapter>-<device>`. Mirror image
        // Bluetooth device ids carry the device address in reverse colon form,
        // and the trailing part is the one that answers RFCOMM.
        let Some((_, pair)) = id_string.split_once('-') else {
            continue;
        };
        let Ok(address) = normalize_address(pair) else {
            continue;
        };
        let name = id.Name().map(|name| name.to_string()).unwrap_or_default();
        devices.push(PairedDevice { name, address });
    }
    // Deterministic order for auto-selection.
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalized_and_validated() {
        assert_eq!(
            normalize_address(" aa-bb-cc-dd-ee-ff ").unwrap(),
            "AA:BB:CC:DD:EE:FF"
        );
        assert!(normalize_address("not-an-address").is_err());
        assert!(normalize_address("AA:BB:CC:DD:EE").is_err());
    }

    #[test]
    fn headphones_filter_and_sort() {
        let devices = vec![
            PairedDevice {
                name: "WH-1000XM5".into(),
                address: "AA:AA:AA:AA:AA:AA".into(),
            },
            PairedDevice {
                name: "MOMENTUM 4 Wireless".into(),
                address: "AA:BB:CC:DD:EE:FF".into(),
            },
            PairedDevice {
                name: "sennheiser BTD 800".into(),
                address: "11:11:11:11:11:11".into(),
            },
            PairedDevice {
                name: String::new(),
                address: "22:22:22:22:22:22".into(),
            },
        ];
        let matched = headphones(devices);
        assert_eq!(
            matched,
            vec![
                PairedDevice {
                    name: "MOMENTUM 4 Wireless".into(),
                    address: "AA:BB:CC:DD:EE:FF".into()
                },
                PairedDevice {
                    name: "sennheiser BTD 800".into(),
                    address: "11:11:11:11:11:11".into()
                },
            ]
        );
    }
}
