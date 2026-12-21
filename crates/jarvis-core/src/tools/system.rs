//! System tools: time, telemetry, shell, processes, power, calculator.

use super::*;
use crate::util;
use chrono::{Datelike, Local};
use serde_json::json;
use std::time::Duration;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(DateTime));
    r.add(Arc::new(SystemStatus));
    r.add(Arc::new(RunCommand));
    r.add(Arc::new(KillProcess));
    r.add(Arc::new(SystemPower));
    r.add(Arc::new(Calculator));
}

struct DateTime;

#[async_trait]
impl Tool for DateTime {
    fn name(&self) -> String {
        "get_datetime".into()
    }
    fn description(&self) -> String {
        "Get the current local date, time, weekday and timezone offset.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({}), &[])
    }
    async fn call(&self, _args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let now = Local::now();
        Ok(ToolOutput::json(&json!({
            "iso": now.to_rfc3339(),
            "date": now.format("%Y-%m-%d").to_string(),
            "time": now.format("%H:%M:%S").to_string(),
            "weekday": now.format("%A").to_string(),
            "week_of_year": now.iso_week().week(),
            "utc_offset": now.format("%:z").to_string(),
            "unix": now.timestamp(),
        })))
    }
}

struct SystemStatus;

#[async_trait]
impl Tool for SystemStatus {
    fn name(&self) -> String {
        "system_status".into()
    }
    fn description(&self) -> String {
        "Diagnostics of this computer: OS, CPU load per core, memory, swap, disks, network throughput, \
         temperatures, uptime and (optionally) the top processes by CPU."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"processes": {"type": "boolean", "description": "Include top processes"}}), &[])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let with_procs = arg_bool(&args, "processes").unwrap_or(true);
        let tele = ctx.telemetry.clone();
        let snap = tokio::task::spawn_blocking(move || {
            let mut t = tele.lock().unwrap();
            t.sample(with_procs);
            std::thread::sleep(Duration::from_millis(400));
            t.sample(with_procs)
        })
        .await?;
        let disks: Vec<Value> = snap
            .disks
            .iter()
            .map(|d| {
                json!({"mount": d.mount, "total": util::human_bytes(d.total), "free": util::human_bytes(d.available),
                       "used_pct": format!("{:.0}%", 100.0 * (1.0 - d.available as f64 / d.total.max(1) as f64))})
            })
            .collect();
        let procs: Vec<Value> = snap
            .top_processes
            .iter()
            .map(|p| json!({"pid": p.pid, "name": p.name, "cpu_pct": format!("{:.1}", p.cpu), "mem": util::human_bytes(p.memory)}))
            .collect();
        Ok(ToolOutput::json(&json!({
            "host": snap.host, "os": snap.os, "kernel": snap.kernel,
            "cpu": {"model": snap.cpu_brand, "cores": snap.cpu_cores, "usage_pct": format!("{:.1}", snap.cpu_usage),
                    "load_avg": snap.load_avg},
            "memory": {"used": util::human_bytes(snap.mem_used), "total": util::human_bytes(snap.mem_total),
                       "used_pct": format!("{:.0}%", snap.mem_fraction() * 100.0)},
            "swap": {"used": util::human_bytes(snap.swap_used), "total": util::human_bytes(snap.swap_total)},
            "disks": disks,
            "network": {"down_per_s": util::human_bytes(snap.net_rx_per_sec), "up_per_s": util::human_bytes(snap.net_tx_per_sec)},
            "max_temperature_c": snap.max_temp_c,
            "uptime": util::human_duration(snap.uptime_secs),
            "process_count": snap.process_count,
            "top_processes": procs,
        })))
    }
}

struct RunCommand;

#[async_trait]
impl Tool for RunCommand {
    fn name(&self) -> String {
        "run_command".into()
    }
    fn description(&self) -> String {
        let shell = if cfg!(windows) { "PowerShell" } else { "sh (POSIX shell)" };
        format!(
            "Run a shell command on the user's {} computer using {shell} and return stdout/stderr. \
             Use for anything without a dedicated tool (git, package managers, scripts, file ops). \
             Prefer non-interactive commands.",
            util::os_label()
        )
    }
    fn schema(&self) -> Value {
        schema(
            json!({
                "command": {"type": "string", "description": "Command line to execute"},
                "cwd": {"type": "string", "description": "Working directory (optional)"},
                "timeout_secs": {"type": "integer", "description": "Default 60, max 600"}
            }),
            &["command"],
        )
    }
    fn risk(&self, _args: &Value) -> Risk {
        Risk::Sensitive
    }
    fn describe_call(&self, args: &Value) -> String {
        let mut s = format!("$ {}", arg_str(args, "command").unwrap_or_default());
        if let Some(cwd) = arg_str(args, "cwd") {
            s.push_str(&format!("\n(cwd: {cwd})"));
        }
        s
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let command = req_str(&args, "command")?;
        let timeout = arg_f64(&args, "timeout_secs").unwrap_or(60.0).clamp(1.0, 600.0) as u64;
        let out = util::run_shell(&command, arg_str(&args, "cwd").as_deref(), Duration::from_secs(timeout)).await?;
        let mut text = format!("exit code: {}\n", out.code.map(|c| c.to_string()).unwrap_or_else(|| "killed".into()));
        text.push_str(&out.combined(12_000));
        Ok(ToolOutput { text, image: None, is_error: !out.success() })
    }
}

struct KillProcess;

#[async_trait]
impl Tool for KillProcess {
    fn name(&self) -> String {
        "kill_process".into()
    }
    fn description(&self) -> String {
        "Terminate processes by PID or by (case-insensitive) name.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"target": {"type": "string", "description": "PID or process name"}}), &["target"])
    }
    fn risk(&self, _args: &Value) -> Risk {
        Risk::Sensitive
    }
    fn describe_call(&self, args: &Value) -> String {
        format!("kill {}", arg_str(args, "target").unwrap_or_default())
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let target = req_str(&args, "target")?;
        let killed = tokio::task::spawn_blocking(move || {
            let mut sys = sysinfo::System::new();
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            let pid = target.parse::<u32>().ok();
            let needle = target.to_lowercase();
            let mut killed = Vec::new();
            for (p, proc_) in sys.processes() {
                let name = proc_.name().to_string_lossy().to_lowercase();
                let hit = match pid {
                    Some(n) => p.as_u32() == n,
                    None => name == needle || name.trim_end_matches(".exe") == needle,
                };
                if hit && proc_.kill() {
                    killed.push(format!("{} ({})", name, p.as_u32()));
                }
            }
            killed
        })
        .await?;
        if killed.is_empty() {
            Ok(ToolOutput::error("no matching process was terminated"))
        } else {
            Ok(ToolOutput::text(format!("terminated: {}", killed.join(", "))))
        }
    }
}

struct SystemPower;

#[async_trait]
impl Tool for SystemPower {
    fn name(&self) -> String {
        "system_power".into()
    }
    fn description(&self) -> String {
        "Lock the screen, suspend, restart or shut down the computer.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"action": {"type": "string", "enum": ["lock", "sleep", "restart", "shutdown"]}}), &["action"])
    }
    fn risk(&self, _args: &Value) -> Risk {
        Risk::Sensitive
    }
    fn describe_call(&self, args: &Value) -> String {
        format!("power: {}", arg_str(args, "action").unwrap_or_default())
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let action = req_str(&args, "action")?;
        let cmd: &str = match (action.as_str(), util::os_label()) {
            ("lock", "Windows") => "rundll32.exe user32.dll,LockWorkStation",
            ("sleep", "Windows") => "rundll32.exe powrprof.dll,SetSuspendState 0,1,0",
            ("restart", "Windows") => "shutdown /r /t 5",
            ("shutdown", "Windows") => "shutdown /s /t 5",
            ("lock", "macOS") => "pmset displaysleepnow",
            ("sleep", "macOS") => "pmset sleepnow",
            ("restart", "macOS") => "osascript -e 'tell application \"System Events\" to restart'",
            ("shutdown", "macOS") => "osascript -e 'tell application \"System Events\" to shut down'",
            ("lock", _) => "loginctl lock-session || xdg-screensaver lock || gnome-screensaver-command -l",
            ("sleep", _) => "systemctl suspend",
            ("restart", _) => "systemctl reboot",
            ("shutdown", _) => "systemctl poweroff",
            _ => anyhow::bail!("unknown power action `{action}`"),
        };
        let out = util::run_shell(cmd, None, Duration::from_secs(20)).await?;
        if out.success() {
            Ok(ToolOutput::text(format!("{action}: done")))
        } else {
            Ok(ToolOutput::error(format!("{action} failed: {}", out.combined(500))))
        }
    }
}

struct Calculator;

#[async_trait]
impl Tool for Calculator {
    fn name(&self) -> String {
        "calculator".into()
    }
    fn description(&self) -> String {
        "Evaluate a math expression exactly. Supports + - * / % ^, parentheses, and functions like \
         math::sqrt, math::sin, math::cos, math::ln, math::log10, math::abs, floor, round, min, max."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"expression": {"type": "string"}}), &["expression"])
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let expr = req_str(&args, "expression")?;
        // Make integer literals floats so 7/2 = 3.5, as a human would expect.
        let re = regex::Regex::new(r"(^|[^\w.])(\d+)([^\w.]|$)").unwrap();
        let mut floaty = expr.clone();
        for _ in 0..2 {
            floaty = re.replace_all(&floaty, "${1}${2}.0${3}").into_owned();
        }
        let result = evalexpr::eval(&floaty).or_else(|_| evalexpr::eval(&expr));
        match result {
            Ok(v) => Ok(ToolOutput::text(format!("{expr} = {v}"))),
            Err(e) => Ok(ToolOutput::error(format!("cannot evaluate `{expr}`: {e}"))),
        }
    }
}
