//! The Recycle Bin's own record of an item: next to the content `$R<code>.<ext>` lies `$I<code>.<ext>` with the
//! original size and the deletion time as a `FILETIME` (100 ns), where the shell only reports whole seconds.

use std::ffi::OsStr;
use std::path::Path;

/// The deletion time of the Recycle Bin item `id` (its path inside `$Recycle.Bin`) in 100 ns steps, from its `$I`
/// file. Layout of both versions (Vista: 544 bytes, Windows 10: variable): version, size, `FILETIME` at byte 16.
pub fn deleted_ticks(id: &OsStr) -> Option<u64> {
    let path = Path::new(id);
    let name = path.file_name()?.to_str()?;
    let info = path.with_file_name(format!("$I{}", name.strip_prefix("$R")?));
    let mut head = [0u8; 24];
    std::io::Read::read_exact(&mut std::fs::File::open(info).ok()?, &mut head).ok()?;
    Some(u64::from_le_bytes(head[16..24].try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::deleted_ticks;

    #[test]
    fn the_time_comes_from_the_i_file_next_to_the_item() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = vec![2u8, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0];
        record.extend_from_slice(&0x01DC_1234_5678_9ABCu64.to_le_bytes());
        std::fs::write(dir.path().join("$IAB12CD.txt"), record).unwrap();
        let item = dir.path().join("$RAB12CD.txt");
        assert_eq!(deleted_ticks(item.as_os_str()), Some(0x01DC_1234_5678_9ABC));
        assert_eq!(deleted_ticks(dir.path().join("$RXX.txt").as_os_str()), None, "no record");
        assert_eq!(deleted_ticks(dir.path().join("other.txt").as_os_str()), None, "no Recycle Bin item");
    }
}
