//! Memory use of the process, for the self-test's budget (filemar's own memory at most 100 MB).

/// Resident set size and its peak in bytes (`/proc/self/status`).
pub fn memory_usage() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    Some((status_field(&status, "VmRSS:")?, status_field(&status, "VmHWM:")?))
}

/// Resident anonymous memory in bytes (`RssAnon` of `/proc/self/status`: heap, stacks, private mappings).
pub fn private_memory() -> Option<u64> {
    status_field(&std::fs::read_to_string("/proc/self/status").ok()?, "RssAnon:")
}

/// A "Name:   1234 kB" field of `/proc/self/status` in bytes.
fn status_field(status: &str, name: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with(name))?;
    let kib: u64 = line[name.len()..].trim().trim_end_matches("kB").trim().parse().ok()?;
    Some(kib * 1024)
}

/// Resident anonymous bytes of the mappings named `[anon:<name>]` (`/proc/self/smaps`).
pub fn named_memory(name: &str) -> Option<u64> {
    Some(named_in_smaps(&std::fs::read_to_string("/proc/self/smaps").ok()?, name))
}

fn named_in_smaps(smaps: &str, name: &str) -> u64 {
    let tag = format!("[anon:{name}]");
    let mut inside = false;
    let mut kib = 0u64;
    for line in smaps.lines() {
        // Field lines start with "Name:"; every other line is the header of the next mapping ("7f..-7f.. rw-p …").
        let first = line.split_ascii_whitespace().next().unwrap_or("");
        if !first.ends_with(':') {
            inside = line.ends_with(&tag);
        } else if inside && first == "Anonymous:" {
            kib += line[first.len()..].trim().trim_end_matches("kB").trim().parse::<u64>().unwrap_or(0);
        }
    }
    kib * 1024
}

#[cfg(test)]
mod tests {
    #[test]
    fn named_in_smaps_sums_only_the_named_mappings() {
        let smaps = "\
7f0000000000-7f0040000000 rw-p 00000000 00:00 0                          [anon:mimalloc]
Size:            1048576 kB
Anonymous:         30000 kB
VmFlags: rd wr mr mw me ac
55d000000000-55d003000000 rw-p 00000000 00:00 0                          [heap]
Anonymous:         26000 kB
7f1000000000-7f1000400000 rw-p 00000000 00:00 0
Anonymous:          4096 kB
7f2000000000-7f2040000000 rw-p 00000000 00:00 0                          [anon:mimalloc]
Anonymous:          1000 kB
";
        assert_eq!(super::named_in_smaps(smaps, "mimalloc"), 31_000 * 1024);
    }
}
