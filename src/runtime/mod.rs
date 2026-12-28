//! Fajar Lang runtime — OS, ML, and GPU execution backends.

pub mod gpu;
pub mod ml;
pub mod os;

/// Returns the list of supported IoT protocol names.
pub fn iot_protocol_names() -> Vec<&'static str> {
    vec!["wifi", "ble", "mqtt", "lorawan", "ota"]
}
