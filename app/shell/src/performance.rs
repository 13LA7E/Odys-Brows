//! What the limits the user sets (N-10) need to know and do: how much memory the browser uses, how
//! many processor cores it may run on, and whether the computer is on its battery.

/// Private memory of this program and every process it started, in bytes, and how many there are.
/// On Linux it is the sum of PSS (shared pages split between their users), on Windows of private
/// bytes: the same figures `tools/bench/bench.py` uses. `None` when the system won't say.
pub fn memory_in_use() -> Option<(u64, usize)> {
    let me = std::process::id();
    let all = processes()?;
    let mut ours = vec![me];
    let mut at = 0;
    while at < ours.len() {
        let parent = ours[at];
        for &(pid, ppid) in &all {
            if ppid == parent && !ours.contains(&pid) {
                ours.push(pid);
            }
        }
        at += 1;
    }
    let total = ours.iter().filter_map(|&pid| private_bytes(pid)).sum();
    Some((total, ours.len()))
}

/// Every process as (its number, its parent's).
#[cfg(target_os = "linux")]
fn processes() -> Option<Vec<(u32, u32)>> {
    let list = std::fs::read_dir("/proc").ok()?;
    Some(
        list.flatten()
            .filter_map(|entry| {
                let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
                let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
                Some((pid, parent_from_stat(&stat)?))
            })
            .collect(),
    )
}

/// `/proc/<pid>/stat` is `pid (name) state ppid ...`, and the name may hold spaces and brackets.
#[cfg(any(target_os = "linux", test))]
fn parent_from_stat(stat: &str) -> Option<u32> {
    let after = &stat[stat.rfind(')')? + 1..];
    after.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(target_os = "linux")]
fn private_bytes(pid: u32) -> Option<u64> {
    let kib = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
        .ok()
        .and_then(|text| {
            let line = text.lines().find(|l| l.starts_with("Pss:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        });
    if let Some(kib) = kib {
        return Some(kib * 1024);
    }
    // A sandboxed process may not let us read that: resident minus shared pages (4 KiB each).
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let mut fields = statm.split_whitespace().skip(1);
    let resident: u64 = fields.next()?.parse().ok()?;
    let shared: u64 = fields.next()?.parse().ok()?;
    Some(resident.saturating_sub(shared) * 4096)
}

#[cfg(windows)]
fn processes() -> Option<Vec<(u32, u32)>> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    // SAFETY: the snapshot handle is used only here and closed; the entry has its size set.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).ok()?,
            ..Default::default()
        };
        let mut list = Vec::new();
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            list.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        Some(list)
    }
}

#[cfg(windows)]
fn private_bytes(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is closed here, and the counters' size is passed with them.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?;
        let ok = K32GetProcessMemoryInfo(
            process,
            std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
        .as_bool();
        let _ = CloseHandle(process);
        ok.then_some(counters.PrivateUsage as u64)
    }
}

/// Whether the computer runs on its battery right now. `false` without one, or when unsure.
#[cfg(target_os = "linux")]
pub fn on_battery() -> bool {
    // The folder can be pointed elsewhere to try this without pulling the plug.
    let dir = std::env::var_os("CONSTELLATIONS_POWER_DIR").map_or_else(
        || "/sys/class/power_supply".into(),
        std::path::PathBuf::from,
    );
    on_battery_in(&dir)
}

#[cfg(target_os = "linux")]
fn on_battery_in(dir: &std::path::Path) -> bool {
    let Ok(list) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut discharging = false;
    for supply in list.flatten() {
        let read = |name: &str| {
            std::fs::read_to_string(supply.path().join(name))
                .map(|t| t.trim().to_string())
                .unwrap_or_default()
        };
        match read("type").as_str() {
            "Mains" if read("online") == "1" => return false,
            // A mouse or a headset has a battery too ("scope" says Device).
            "Battery" if read("scope") != "Device" && read("status") == "Discharging" => {
                discharging = true;
            }
            _ => {}
        }
    }
    discharging
}

#[cfg(windows)]
pub fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills the struct we own.
    let ok = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    ok && status.ACLineStatus == 0
}

static TOTAL_CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Call before [`limit_cores`], so that the settings page can say how many there are.
pub fn remember_total_cores() {
    TOTAL_CORES.get_or_init(cores);
}

pub fn total_cores() -> usize {
    TOTAL_CORES.get().copied().unwrap_or_else(cores)
}

/// How many cores this program may run on now.
pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// Keeps this process, and every process it starts from now on, on at most `n` cores. Call it
/// before anything else is started. `false` when nothing was changed.
#[cfg(target_os = "linux")]
pub fn limit_cores(n: usize) -> bool {
    // From glibc, which the standard library already links.
    unsafe extern "C" {
        fn sched_getaffinity(pid: i32, size: usize, mask: *mut u64) -> i32;
        fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
    }
    let mut allowed = [0u64; 16];
    let size = size_of_val(&allowed);
    // SAFETY: the mask is `size` bytes long, as both calls are told; 0 means this thread.
    if n == 0 || unsafe { sched_getaffinity(0, size, allowed.as_mut_ptr()) } != 0 {
        return false;
    }
    let mut chosen = [0u64; 16];
    let mut left = n;
    for (word, out) in allowed.iter().zip(&mut chosen) {
        for bit in 0..64 {
            if left > 0 && word & (1 << bit) != 0 {
                *out |= 1 << bit;
                left -= 1;
            }
        }
    }
    // SAFETY: as above.
    unsafe { sched_setaffinity(0, size, chosen.as_ptr()) == 0 }
}

#[cfg(windows)]
pub fn limit_cores(n: usize) -> bool {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessAffinityMask, SetProcessAffinityMask,
    };
    let (mut allowed, mut system) = (0usize, 0usize);
    // SAFETY: the pseudo handle of this process; both masks are ours.
    unsafe {
        if n == 0 || GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system).is_err()
        {
            return false;
        }
        let mut chosen = 0usize;
        let mut left = n;
        for bit in 0..usize::BITS {
            if left > 0 && allowed & (1 << bit) != 0 {
                chosen |= 1 << bit;
                left -= 1;
            }
        }
        SetProcessAffinityMask(GetCurrentProcess(), chosen).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_parent_even_with_an_odd_name() {
        assert_eq!(parent_from_stat("12 (a) b (c)) S 7 12 12 0"), Some(7));
        assert_eq!(parent_from_stat("nonsense"), None);
    }

    #[test]
    fn counts_its_own_memory() {
        let (bytes, processes) = memory_in_use().expect("the system says");
        assert!(bytes > 100_000 && processes >= 1, "{bytes} {processes}");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn knows_when_it_is_on_battery() {
        let dir = std::env::temp_dir().join(format!("power-test-{}", std::process::id()));
        let put = |supply: &str, name: &str, value: &str| {
            let folder = dir.join(supply);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), value).unwrap();
        };
        put("BAT0", "type", "Battery\n");
        put("BAT0", "status", "Discharging\n");
        put("AC", "type", "Mains\n");
        put("AC", "online", "0\n");
        assert!(on_battery_in(&dir));
        put("AC", "online", "1\n");
        assert!(!on_battery_in(&dir));
        // Only a mouse running down: not the computer.
        std::fs::remove_dir_all(&dir).unwrap();
        put("mouse", "type", "Battery\n");
        put("mouse", "scope", "Device\n");
        put("mouse", "status", "Discharging\n");
        assert!(!on_battery_in(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
