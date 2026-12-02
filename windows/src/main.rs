#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod pawnio;
mod protocol;
mod sensors;
mod startup;
mod tray;
mod win32;
mod worker;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use sensors::Reading;
use worker::{Snapshot, WorkerConfig};
use zgx::compose::prelude::*;
use zgx::reactive::Signal;
use zgx::theme::Appearance;
use zgx::timer::sleep;
use zgx_desktop::{Application, Titlebar, WindowOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // zgx's software-raster and custom DXGI presentation paths can stay blank on
    // indirect-display Windows VMs; wgpu's ordinary swap chain renders there.
    if std::env::var_os("ZGX_RENDERER").is_none() {
        std::env::set_var("ZGX_RENDERER", "gpu");
    }
    if std::env::var_os("ZGX_DXGI_PRESENT").is_none() {
        std::env::set_var("ZGX_DXGI_PRESENT", "0");
    }

    let mut cli = parse_args();
    startup::load_worker_options(&mut cli.worker);
    if cli.register_startup_only {
        startup::install(&cli.worker)?;
        return Ok(());
    }

    let Some(_instance) = win32::SingleInstance::acquire() else {
        return Ok(());
    };

    if cli.startup {
        if let Err(error) = startup::install(&cli.worker) {
            eprintln!("Could not register GCB200 to start at login: {error}");
        }
    }

    let running = Arc::new(AtomicBool::new(true));
    let (updates, receiver) = mpsc::channel();
    worker::spawn(cli.worker, running.clone(), updates);
    win32::remove_from_taskbar_soon("GCB200");

    Application::new()
        .window(WindowOptions {
            title: "GCB200".to_string(),
            width: 520.,
            height: 466.,
            titlebar: Titlebar::Hidden,
            visible: cli.show,
            ..Default::default()
        })
        .run(move |cx| {
            cx.window.set_theme(Some(Appearance::Dark));

            let tray = match tray::install(cx.window.clone()) {
                Ok(tray) => Some(tray),
                Err(error) => {
                    eprintln!("Could not create the system tray icon: {error}");
                    cx.window.set_visible(true);
                    None
                }
            };
            let close_window = cx.window.clone();
            let close_to_tray = tray.is_some();
            cx.on_close_requested(move || {
                let _keep_tray_alive = &tray;
                if close_to_tray {
                    close_window.set_visible(false);
                    false
                } else {
                    true
                }
            });

            let snapshot = cx.ui.signal(Snapshot {
                status: "Starting sensor and serial worker".to_string(),
                ..Default::default()
            });
            let paused = cx.ui.signal(false);

            let feeding = snapshot.clone();
            cx.tasks.spawn(async move {
                loop {
                    let mut latest = None;
                    while let Ok(next) = receiver.try_recv() {
                        latest = Some(next);
                    }
                    if let Some(next) = latest {
                        feeding.set(next);
                    }
                    sleep(Duration::from_millis(100)).await;
                }
            });

            let status = snapshot.clone();
            let port = snapshot.clone();
            let button_state = paused.clone();
            let button_running = running.clone();
            let button_label = paused.clone();
            let hide_window = cx.window.clone();

            cx.render(
                column()
                    .w_full()
                    .h_full()
                    .bg(rgb(0x0b0f14))
                    .child(
                        row()
                            .w_full()
                            .h(36.)
                            .items_center()
                            .justify_between()
                            .pl(16.)
                            .pr(8.)
                            .window_drag()
                            .child(text("GCB200").text_size(13.).text_color(rgb(0xc9d4e3)))
                            .child(
                                button()
                                    .w(30.)
                                    .h(24.)
                                    .rounded(6.)
                                    .bg(rgb(0x151d27))
                                    .text_color(rgb(0xc9d4e3))
                                    .hover(|style| style.bg(rgb(0x243041)))
                                    .active(|style| style.bg(rgb(0x0f151d)))
                                    .child(text("×").text_size(15.))
                                    .on_click(move || hide_window.request_close()),
                            ),
                    )
                    .child(
                        column()
                            .w_full()
                            .grow()
                            .p(24.)
                            .gap(18.)
                            .child(
                                row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        column()
                                            .gap(2.)
                                            .child(
                                                text("GCB200")
                                                    .text_size(24.)
                                                    .text_color(rgb(0xf0f6fc)),
                                            )
                                            .child(
                                                text("GPU bracket LCD controller")
                                                    .text_size(12.)
                                                    .text_color(rgb(0x8b98a9)),
                                            ),
                                    )
                                    .child(
                                        button()
                                            .w(92.)
                                            .h(36.)
                                            .rounded(8.)
                                            .bg(rgb(0x1f6feb))
                                            .text_color(rgb(0xffffff))
                                            .hover(|style| style.bg(rgb(0x388bfd)))
                                            .active(|style| style.bg(rgb(0x174fbd)))
                                            .child(text_signal(move || {
                                                if button_label.get() { "Resume".to_string() } else { "Pause".to_string() }
                                            }))
                                            .on_click(move || {
                                                let next = !button_state.get();
                                                button_state.set(next);
                                                button_running.store(!next, Ordering::Relaxed);
                                            }),
                                    ),
                            )
                            .child(
                                row()
                                    .gap(14.)
                                    .child(temperature_card("CPU", snapshot.clone(), Metric::Cpu))
                                    .child(temperature_card("GPU", snapshot.clone(), Metric::Gpu)),
                            )
                            .child(
                                column()
                                    .gap(6.)
                                    .rounded(10.)
                                    .p(14.)
                                    .bg(rgb(0x111820))
                                    .child(
                                        text_signal(move || status.get().status)
                                            .text_wrap(true)
                                            .text_color(rgb(0xc9d4e3)),
                                    )
                                    .child(text_signal(move || {
                                        port.get()
                                            .port
                                            .map(|name| format!("Port: {name}"))
                                            .unwrap_or_else(|| "Port: not connected".to_string())
                                    })
                                    .text_size(12.)
                                    .text_color(rgb(0x8b98a9))),
                            )
                            .child(
                                text("Sensors: ACPI thermal zones, nvidia-smi, or WMI from LibreHardwareMonitor/OpenHardwareMonitor. GCB200_CPU_TEMP and GCB200_GPU_TEMP override them.")
                                    .text_size(11.)
                                    .text_wrap(true)
                                    .text_color(rgb(0x687789)),
                            ),
                    ),
            );
        })?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Metric {
    Cpu,
    Gpu,
}

impl Metric {
    fn value(self, reading: &Reading) -> Option<f32> {
        match self {
            Self::Cpu => reading.cpu_c,
            Self::Gpu => reading.gpu_c,
        }
    }

    fn source(self, reading: &Reading) -> Option<&str> {
        match self {
            Self::Cpu => reading.cpu_source.as_deref(),
            Self::Gpu => reading.gpu_source.as_deref(),
        }
    }
}

fn temperature_card(label: &'static str, snapshot: Signal<Snapshot>, metric: Metric) -> View {
    let value = snapshot.clone();
    let source = snapshot;
    column()
        .grow()
        .gap(8.)
        .rounded(14.)
        .p(18.)
        .bg(rgb(0x151d27))
        .child(text(label).text_size(13.).text_color(rgb(0x8b98a9)))
        .child(
            text_signal(move || {
                metric
                    .value(&value.get().reading)
                    .map(|temperature| format!("{temperature:.0}°C"))
                    .unwrap_or_else(|| "--".to_string())
            })
            .text_size(48.)
            .text_color(rgb(0xf0f6fc)),
        )
        .child(
            text_signal(move || {
                metric
                    .source(&source.get().reading)
                    .unwrap_or("sensor unavailable")
                    .to_string()
            })
            .text_size(11.)
            .text_color(rgb(0x687789)),
        )
}

struct Cli {
    worker: WorkerConfig,
    show: bool,
    startup: bool,
    register_startup_only: bool,
}

fn parse_args() -> Cli {
    let mut worker = WorkerConfig::default();
    let mut show = false;
    let mut startup = true;
    let mut register_startup_only = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            print_help();
            std::process::exit(0);
        } else if arg == "--show" {
            show = true;
        } else if arg == "--no-startup" {
            startup = false;
        } else if arg == "--register-startup-only" {
            register_startup_only = true;
        } else if arg == "--port" {
            worker.port = args.next();
        } else if let Some(port) = arg.strip_prefix("--port=") {
            worker.port = Some(port.to_string());
        } else if arg == "--cpu-temp" {
            worker.cpu_override = args.next().and_then(|value| value.parse().ok());
        } else if let Some(value) = arg.strip_prefix("--cpu-temp=") {
            worker.cpu_override = value.parse().ok();
        } else if arg == "--gpu-temp" {
            worker.gpu_override = args.next().and_then(|value| value.parse().ok());
        } else if let Some(value) = arg.strip_prefix("--gpu-temp=") {
            worker.gpu_override = value.parse().ok();
        } else {
            eprintln!("Unknown argument: {arg}");
            print_help();
            std::process::exit(2);
        }
    }
    Cli {
        worker,
        show,
        startup,
        register_startup_only,
    }
}

fn print_help() {
    eprintln!(
        "GCB200 Windows\n\
         Usage: gcb200-windows [--show] [--no-startup] [--register-startup-only] [--port COM3] [--cpu-temp 45] [--gpu-temp 50]\n\
         Environment: GCB200_PORT, GCB200_CPU_TEMP, GCB200_GPU_TEMP"
    );
}
