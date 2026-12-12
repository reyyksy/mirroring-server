use serde::Serialize;
use std::sync::Mutex;
use sysinfo::{Components, Disks, Networks, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize)]
pub struct CpuCoreMetric {
    pub name: String,
    pub usage: f32,
    pub frequency_mhz: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskMetric {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub kind: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub usage_percent: f32,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkMetric {
    pub interface: String,
    pub rx_bytes_total: u64,
    pub tx_bytes_total: u64,
    pub rx_bytes_per_sec: u64,
    pub tx_bytes_per_sec: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessMetric {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory_bytes: u64,
    pub status: String,
    pub user: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemperatureMetric {
    pub label: String,
    pub temperature_c: Option<f32>,
    pub max_c: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    pub timestamp_unix: i64,
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub architecture: String,
    pub uptime_seconds: u64,
    pub boot_time_unix: u64,
    pub load_avg: [f64; 3],
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub cpu_global_usage: f32,
    pub cpu_cores: Vec<CpuCoreMetric>,
    pub memory_total_bytes: u64,
    pub memory_used_bytes: u64,
    pub memory_available_bytes: u64,
    pub memory_usage_percent: f32,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_usage_percent: f32,
    pub disks: Vec<DiskMetric>,
    pub networks: Vec<NetworkMetric>,
    pub top_processes: Vec<ProcessMetric>,
    pub temperatures: Vec<TemperatureMetric>,
}

struct MonitorInner {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
}

pub struct SystemMonitor {
    inner: Mutex<MonitorInner>,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();

        Self {
            inner: Mutex::new(MonitorInner {
                sys,
                disks,
                networks,
                components,
            }),
        }
    }

    pub fn collect(&self) -> SystemSnapshot {
        let mut guard = self.inner.lock().expect("SystemMonitor mutex poisoned");
        let MonitorInner {
            sys,
            disks,
            networks,
            components,
        } = &mut *guard;

        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        disks.refresh_list();
        disks.refresh();
        networks.refresh_list();
        networks.refresh();
        components.refresh();

        let hostname = System::host_name().unwrap_or_else(|| "unknown-host".to_string());
        let os_name = System::name().unwrap_or_else(|| "Linux".to_string());
        let os_version = System::os_version().unwrap_or_else(|| "-".to_string());
        let kernel_version = System::kernel_version().unwrap_or_else(|| "-".to_string());
        let architecture = System::cpu_arch().unwrap_or_else(|| "unknown".to_string());
        let uptime_seconds = System::uptime();
        let boot_time_unix = System::boot_time();
        let load = System::load_average();
        let load_avg = [load.one, load.five, load.fifteen];

        let cpu_global_usage = sys.global_cpu_usage();
        let cpus = sys.cpus();
        let cpu_brand = cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Generic CPU".to_string());
        let physical_cores = sys.physical_core_count().unwrap_or(cpus.len());
        let logical_cores = cpus.len();

        let cpu_cores: Vec<CpuCoreMetric> = cpus
            .iter()
            .enumerate()
            .map(|(idx, c)| CpuCoreMetric {
                name: format!("CPU {}", idx),
                usage: c.cpu_usage(),
                frequency_mhz: c.frequency(),
            })
            .collect();

        let memory_total_bytes = sys.total_memory();
        let memory_used_bytes = sys.used_memory();
        let memory_available_bytes = sys.available_memory();
        let memory_usage_percent = if memory_total_bytes > 0 {
            (memory_used_bytes as f64 / memory_total_bytes as f64 * 100.0) as f32
        } else {
            0.0
        };

        let swap_total_bytes = sys.total_swap();
        let swap_used_bytes = sys.used_swap();
        let swap_usage_percent = if swap_total_bytes > 0 {
            (swap_used_bytes as f64 / swap_total_bytes as f64 * 100.0) as f32
        } else {
            0.0
        };

        let mut disk_list: Vec<DiskMetric> = disks
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                let total = d.total_space();
                let avail = d.available_space();
                let used = total.saturating_sub(avail);
                let pct = (used as f64 / total as f64 * 100.0) as f32;
                DiskMetric {
                    name: d.name().to_string_lossy().to_string(),
                    mount_point: d.mount_point().to_string_lossy().to_string(),
                    file_system: d.file_system().to_string_lossy().to_string(),
                    kind: format!("{:?}", d.kind()),
                    total_bytes: total,
                    available_bytes: avail,
                    used_bytes: used,
                    usage_percent: pct,
                    is_removable: d.is_removable(),
                }
            })
            .collect();
        disk_list.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));

        let mut net_list: Vec<NetworkMetric> = networks
            .iter()
            .map(|(iface, data)| NetworkMetric {
                interface: iface.clone(),
                rx_bytes_total: data.total_received(),
                tx_bytes_total: data.total_transmitted(),
                rx_bytes_per_sec: data.received(),
                tx_bytes_per_sec: data.transmitted(),
            })
            .collect();
        net_list.sort_by(|a, b| a.interface.cmp(&b.interface));

        let mut procs: Vec<ProcessMetric> = sys
            .processes()
            .iter()
            .map(|(pid, proc_info)| ProcessMetric {
                pid: pid.as_u32(),
                name: proc_info.name().to_string_lossy().to_string(),
                cpu_usage: proc_info.cpu_usage(),
                memory_bytes: proc_info.memory(),
                status: format!("{:?}", proc_info.status()),
                user: proc_info
                    .user_id()
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| "-".to_string()),
            })
            .collect();
        procs.sort_by(|a, b| {
            b.cpu_usage
                .partial_cmp(&a.cpu_usage)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
        });
        procs.truncate(20);

        let temperatures: Vec<TemperatureMetric> = components
            .iter()
            .map(|c| TemperatureMetric {
                label: c.label().to_string(),
                temperature_c: Some(c.temperature()),
                max_c: Some(c.max()),
            })
            .collect();

        SystemSnapshot {
            timestamp_unix: chrono::Utc::now().timestamp(),
            hostname,
            os_name,
            os_version,
            kernel_version,
            architecture,
            uptime_seconds,
            boot_time_unix,
            load_avg,
            cpu_brand,
            physical_cores,
            logical_cores,
            cpu_global_usage,
            cpu_cores,
            memory_total_bytes,
            memory_used_bytes,
            memory_available_bytes,
            memory_usage_percent,
            swap_total_bytes,
            swap_used_bytes,
            swap_usage_percent,
            disks: disk_list,
            networks: net_list,
            top_processes: procs,
            temperatures,
        }
    }
}
