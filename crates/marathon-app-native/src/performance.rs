//! Whole-device counters for Settings' Performance page. A counter the
//! kernel or driver doesn't offer is left out, never guessed.
use std::fs;

/// `(total, idle)` ticks from `/proc/stat`'s first line; guest time is
/// already in user and nice, I/O wait counts as idle.
fn cpu(text: &str) -> Option<(i64, i64)> {
    let mut fields = text.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let mut total = 0_i64;
    let mut idle = 0_i64;
    for index in 0..8 {
        let ticks = fields.next()?.parse::<i64>().ok().filter(|v| *v >= 0)?;
        total = total.checked_add(ticks)?;
        if index == 3 || index == 4 {
            idle += ticks;
        }
    }
    Some((total, idle))
}

/// `(total, used)` KiB from `/proc/meminfo`.
fn memory(text: &str) -> Option<(i64, i64)> {
    let read_kib = |key: &str| {
        let line = text.lines().find_map(|line| line.strip_prefix(key))?;
        let mut fields = line.split_whitespace();
        let amount = fields.next()?.parse::<i64>().ok()?;
        (fields.next()? == "kB" && amount >= 0).then_some(amount)
    };
    let total = read_kib("MemTotal:")?;
    let available = read_kib("MemAvailable:")?;
    (total > 0 && available <= total).then_some((total, total - available))
}

fn gpu_percent(text: &str) -> Option<i64> {
    text.trim().parse().ok().filter(|v| (0..=100).contains(v))
}

pub(crate) fn sample() -> Vec<(&'static str, i64)> {
    let mut fields = Vec::with_capacity(5);
    if let Some((total, idle)) = fs::read_to_string("/proc/stat")
        .ok()
        .as_deref()
        .and_then(cpu)
    {
        fields.extend([("ticks", total), ("idle", idle)]);
    }
    if let Some((total, used)) = fs::read_to_string("/proc/meminfo")
        .ok()
        .as_deref()
        .and_then(memory)
    {
        fields.extend([("totalKiB", total), ("usedKiB", used)]);
    }
    for card in 0..4 {
        let path = format!("/sys/class/drm/card{card}/device/gpu_busy_percent");
        if let Some(busy) = fs::read_to_string(path)
            .ok()
            .as_deref()
            .and_then(gpu_percent)
        {
            fields.push(("gpu", busy));
            break;
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_time_is_not_counted_twice_and_io_wait_is_idle() {
        assert_eq!(cpu("cpu  2 3 4 5 6 7 8 9 1 2\ncpu0 4"), Some((44, 11)));
        assert_eq!(cpu("cpu0 2 3 4 5 6 7 8 9"), None);
        assert_eq!(cpu("cpu 2 3 4 5"), None);
        assert_eq!(cpu("cpu 2 3 4 5 -1 7 8 9"), None);
    }

    #[test]
    fn a_missing_counter_is_not_zero() {
        assert_eq!(gpu_percent(" 0\n"), Some(0));
        assert_eq!(gpu_percent("101"), None);
        assert_eq!(gpu_percent("unknown"), None);
        assert_eq!(memory("MemTotal: 12 kB\nMemFree: 1 kB"), None);
        assert_eq!(memory("MemTotal: 12 kB\nMemAvailable: 13 kB"), None);
        assert_eq!(
            memory("MemTotal: 12 kB\nMemFree: 1 kB\nMemAvailable:  8 kB"),
            Some((12, 4))
        );
    }
}
