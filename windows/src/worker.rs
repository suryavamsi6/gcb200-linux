use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serialport::{DataBits, FlowControl, Parity, SerialPort, SerialPortType, StopBits};

use crate::protocol::stats_packet;
use crate::sensors::{Reading, Sensors};

pub const SERIAL_NEEDLE: &str = "USB35INCHIPSV2";
const INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub reading: Reading,
    pub port: Option<String>,
    pub status: String,
    pub streaming: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WorkerConfig {
    pub port: Option<String>,
    pub cpu_override: Option<f32>,
    pub gpu_override: Option<f32>,
}

pub fn spawn(config: WorkerConfig, running: Arc<AtomicBool>, updates: Sender<Snapshot>) {
    thread::spawn(move || run(config, running, updates));
}

fn run(config: WorkerConfig, running: Arc<AtomicBool>, updates: Sender<Snapshot>) {
    let latest_reading = Arc::new(Mutex::new(Reading::default()));
    spawn_sensors(&config, latest_reading.clone());
    let mut serial: Option<Box<dyn SerialPort>> = None;
    let mut port_name: Option<String> = None;
    let mut frame = 0_u8;

    loop {
        if !running.load(Ordering::Relaxed) {
            serial = None;
            port_name = None;
            let _ = updates.send(Snapshot {
                reading: current_reading(&latest_reading),
                port: None,
                status: "Paused".to_string(),
                streaming: false,
            });
            thread::sleep(INTERVAL);
            continue;
        }

        if serial.is_none() {
            match find_port(config.port.as_deref())
                .and_then(|found| open_port(&found).map(|port| (found, port)))
            {
                Ok((found, port)) => {
                    serial = Some(port);
                    port_name = Some(found);
                }
                Err(error) => {
                    let _ = updates.send(Snapshot {
                        reading: current_reading(&latest_reading),
                        port: None,
                        status: error,
                        streaming: false,
                    });
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
            }
        }

        let reading = current_reading(&latest_reading);
        let cpu = reading.cpu_c.unwrap_or(0.0);
        let gpu = reading.gpu_c.unwrap_or(0.0);
        let packet = stats_packet(cpu, gpu, frame);
        let write_result = serial.as_mut().map(|port| {
            port.write_all(&packet)
                .and_then(|_| port.flush())
                .map_err(|error| error.to_string())
        });

        match write_result {
            Some(Ok(())) => {
                let _ = updates.send(Snapshot {
                    reading,
                    port: port_name.clone(),
                    status: "Streaming command 169 every 500 ms".to_string(),
                    streaming: true,
                });
                frame = if frame >= 7 { 0 } else { frame + 1 };
                thread::sleep(INTERVAL);
            }
            Some(Err(error)) => {
                serial = None;
                port_name = None;
                let _ = updates.send(Snapshot {
                    reading,
                    port: None,
                    status: format!("Serial error: {error}; reconnecting"),
                    streaming: false,
                });
                thread::sleep(Duration::from_secs(1));
            }
            None => thread::sleep(INTERVAL),
        }
    }
}

fn spawn_sensors(config: &WorkerConfig, latest: Arc<Mutex<Reading>>) {
    let cpu_override = config.cpu_override;
    let gpu_override = config.gpu_override;
    thread::spawn(move || {
        let mut sensors = Sensors::new(cpu_override, gpu_override);
        loop {
            let started = Instant::now();
            let reading = sensors.refresh();
            if let Ok(mut latest) = latest.lock() {
                *latest = reading;
            }
            thread::sleep(
                Duration::from_secs(5)
                    .saturating_sub(started.elapsed())
                    .max(Duration::from_secs(1)),
            );
        }
    });
}

fn current_reading(shared: &Mutex<Reading>) -> Reading {
    shared
        .lock()
        .map(|reading| reading.clone())
        .unwrap_or_default()
}

pub fn find_port(explicit: Option<&str>) -> Result<String, String> {
    if let Some(port) = explicit.filter(|port| !port.trim().is_empty()) {
        return Ok(port.to_string());
    }
    if let Ok(port) = std::env::var("GCB200_PORT") {
        if !port.trim().is_empty() {
            return Ok(port);
        }
    }

    let ports = serialport::available_ports().map_err(|error| error.to_string())?;
    for port in ports {
        let SerialPortType::UsbPort(usb) = &port.port_type else {
            continue;
        };
        let serial_matches = usb
            .serial_number
            .as_deref()
            .is_some_and(|serial| serial.to_ascii_uppercase().contains(SERIAL_NEEDLE));
        if serial_matches {
            return Ok(port.port_name);
        }
    }
    Err(format!(
        "GCB200 not found (serial {SERIAL_NEEDLE}); pass --port if Windows does not expose it"
    ))
}

fn open_port(path: &str) -> Result<Box<dyn SerialPort>, String> {
    let mut port = serialport::new(path, 115_200)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::None)
        .timeout(Duration::from_secs(1))
        .open()
        .map_err(|error| format!("Could not open {path}: {error}"))?;
    let _ = port.write_data_terminal_ready(true);
    let _ = port.write_request_to_send(true);
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_port_wins() {
        assert_eq!(find_port(Some("COM7")).unwrap(), "COM7");
    }
}
