//! Live system telemetry for the HUD and the `system_status` tool.

use serde::Serialize;
use sysinfo::{Components, Disks, Networks, ProcessesToUpdate, System};

#[derive(Debug, Clone, Default, Serialize)]
pub struct DiskInfo {
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Snapshot {
    pub host: String,
    pub os: String,
    pub kernel: String,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_usage: f32,
    pub per_core: Vec<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub uptime_secs: u64,
    pub process_count: usize,
    pub disks: Vec<DiskInfo>,
    pub net_rx_per_sec: u64,
    pub net_tx_per_sec: u64,
    pub max_temp_c: Option<f32>,
    pub top_processes: Vec<ProcInfo>,
    pub load_avg: [f64; 3],
}

impl Snapshot {
    pub fn mem_fraction(&self) -> f32 {
        if self.mem_total == 0 {
            0.0
        } else {
            self.mem_used as f32 / self.mem_total as f32
        }
    }

    pub fn main_disk(&self) -> Option<&DiskInfo> {
        self.disks
            .iter()
            .find(|d| d.mount == "/" || d.mount.eq_ignore_ascii_case("C:\\"))
            .or_else(|| self.disks.iter().max_by_key(|d| d.total))
    }
}

/// Stateful sampler: CPU usage and network rates need two samples.
pub struct Telemetry {
    sys: System,
    networks: Networks,
    components: Components,
    disks: Disks,
    last: std::time::Instant,
    tick: u64,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl Telemetry {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        Self {
            sys,
            networks: Networks::new_with_refreshed_list(),
            components: Components::new_with_refreshed_list(),
            disks: Disks::new_with_refreshed_list(),
            last: std::time::Instant::now(),
            tick: 0,
        }
    }

    /// Take a sample. Call at most every ~500 ms for meaningful CPU numbers.
    pub fn sample(&mut self, with_processes: bool) -> Snapshot {
        let elapsed = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = std::time::Instant::now();
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.networks.refresh(true);
        if self.tick.is_multiple_of(10) {
            self.disks.refresh(true);
            self.components.refresh(true);
        }
        self.tick += 1;

        let (rx, tx) = self.networks.iter().fold((0u64, 0u64), |(r, t), (_, n)| (r + n.received(), t + n.transmitted()));

        let mut top_processes = Vec::new();
        let mut process_count = 0;
        if with_processes {
            self.sys.refresh_processes(ProcessesToUpdate::All, true);
            process_count = self.sys.processes().len();
            let mut procs: Vec<ProcInfo> = self
                .sys
                .processes()
                .values()
                .map(|p| ProcInfo {
                    pid: p.pid().as_u32(),
                    name: p.name().to_string_lossy().into_owned(),
                    cpu: p.cpu_usage(),
                    memory: p.memory(),
                })
                .collect();
            procs.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then(b.memory.cmp(&a.memory)));
            procs.truncate(8);
            top_processes = procs;
        }

        let load = System::load_average();
        let max_temp_c = self
            .components
            .iter()
            .filter_map(|c| {
                let t = c.temperature()?;
                (t.is_finite() && t > 0.0 && t < 150.0).then_some(t)
            })
            .fold(None, |acc: Option<f32>, t| Some(acc.map_or(t, |a| a.max(t))));

        Snapshot {
            host: System::host_name().unwrap_or_default(),
            os: System::long_os_version().unwrap_or_else(|| crate::util::os_label().to_string()),
            kernel: System::kernel_version().unwrap_or_default(),
            cpu_brand: self.sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
            cpu_cores: self.sys.cpus().len(),
            cpu_usage: self.sys.global_cpu_usage(),
            per_core: self.sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            uptime_secs: System::uptime(),
            process_count,
            disks: self
                .disks
                .iter()
                .filter(|d| d.total_space() > 0)
                .map(|d| DiskInfo {
                    mount: d.mount_point().to_string_lossy().into_owned(),
                    total: d.total_space(),
                    available: d.available_space(),
                })
                .collect(),
            net_rx_per_sec: (rx as f64 / elapsed) as u64,
            net_tx_per_sec: (tx as f64 / elapsed) as u64,
            max_temp_c,
            top_processes,
            load_avg: [load.one, load.five, load.fifteen],
        }
    }
}
