use std::thread;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter};

const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SysStats {
    /// Whole-machine CPU usage, 0..=100.
    cpu: f32,
    used_memory: u64,
    total_memory: u64,
    /// Process using the most CPU since the last sample, if any.
    top_process: Option<String>,
}

/// Emits "sys-stats" every INTERVAL. CPU usage needs two samples, so the
/// first emit happens after one interval.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut system = System::new();
        system.refresh_cpu_usage();
        // Per-process usage is relative to one core.
        let logical = system.cpus().len().max(1) as f32;

        loop {
            thread::sleep(INTERVAL);

            system.refresh_cpu_usage();
            system.refresh_memory();
            system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu(),
            );

            let top_process = system
                .processes()
                .values()
                // The idle process reports idle time as usage.
                .filter(|process| process.pid().as_u32() != 0)
                .max_by(|a, b| a.cpu_usage().total_cmp(&b.cpu_usage()))
                .filter(|process| process.cpu_usage() / logical >= 0.5)
                .map(|process| {
                    let name = process.name().to_string_lossy();
                    name.strip_suffix(".exe").unwrap_or(&name).to_string()
                });

            let stats = SysStats {
                cpu: system.global_cpu_usage(),
                used_memory: system.used_memory(),
                total_memory: system.total_memory(),
                top_process,
            };

            if let Err(error) = app.emit("sys-stats", stats) {
                eprintln!("Failed to emit sys stats: {error}");
            }
        }
    });
}
