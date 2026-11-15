//! Volumes through UDisks2 on the system bus (what Nautilus and Dolphin use): the volumes that can be mounted,
//! mounting and unmounting them, and ejecting a removable drive (unmount, then power it off or eject the medium).
//! The user's session normally may do all of this without a password (polkit). Mount changes are noticed from
//! `/proc/self/mountinfo`, which signals a change with `POLLPRI`.

use crate::Volume;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
type Objects = HashMap<OwnedObjectPath, Interfaces>;

fn objects(conn: &Connection) -> io::Result<Objects> {
    let reply = conn
        .call_method(
            Some(SERVICE),
            "/org/freedesktop/UDisks2",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .map_err(other)?;
    reply.body().deserialize::<Objects>().map_err(other)
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn prop<'a>(ifaces: &'a Interfaces, iface: &str, name: &str) -> Option<&'a Value<'static>> {
    ifaces.get(iface)?.get(name).map(|v| &**v)
}

fn flag(ifaces: &Interfaces, iface: &str, name: &str) -> bool {
    matches!(prop(ifaces, iface, name), Some(Value::Bool(true)))
}

/// A byte string property (`ay`, NUL-terminated), e.g. the device path.
fn bytes(value: &Value) -> Option<String> {
    let Value::Array(array) = value else { return None };
    let raw: Vec<u8> = array.iter().filter_map(|v| if let Value::U8(b) = v { Some(*b) } else { None }).collect();
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).into_owned())
}

/// The mount points of a file system (`aay`).
fn mount_points(ifaces: &Interfaces) -> Vec<PathBuf> {
    let Some(Value::Array(points)) = prop(ifaces, FILESYSTEM, "MountPoints") else { return Vec::new() };
    points.iter().filter_map(bytes).map(PathBuf::from).collect()
}

fn text(ifaces: &Interfaces, iface: &str, name: &str) -> String {
    match prop(ifaces, iface, name) {
        Some(Value::Str(s)) => s.to_string(),
        _ => String::new(),
    }
}

/// File systems the user would mount: not hidden or system volumes, not mounted yet.
pub fn mountable() -> Vec<Volume> {
    let Ok(conn) = Connection::system() else { return Vec::new() };
    let Ok(objects) = objects(&conn) else { return Vec::new() };
    let mut volumes: Vec<Volume> = objects
        .values()
        .filter(|i| i.contains_key(FILESYSTEM) && mount_points(i).is_empty())
        .filter(|i| text(i, BLOCK, "IdUsage") == "filesystem")
        .filter(|i| !flag(i, BLOCK, "HintIgnore") && !flag(i, BLOCK, "HintSystem"))
        .filter_map(|i| {
            let device = bytes(prop(i, BLOCK, "Device")?)?;
            let label = text(i, BLOCK, "IdLabel");
            let size = match prop(i, BLOCK, "Size") {
                Some(Value::U64(n)) => *n,
                _ => 0,
            };
            let name = if label.is_empty() { size_name(size) } else { label };
            Some(Volume { device, name })
        })
        .collect();
    volumes.sort_by(|a, b| a.device.cmp(&b.device));
    volumes
}

/// "16 GB volume" for a volume without label (decimal units, like the drives are sold).
fn size_name(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 1.0 {
        filemar_core::tf!("platform.gb_volume", format!("{gb:.0}"))
    } else {
        filemar_core::tf!("platform.mb_volume", format!("{:.0}", bytes as f64 / 1e6))
    }
}

/// The object of the block device named `device`, or of the file system mounted at `mount`.
fn find(objects: &Objects, device: Option<&str>, mount: Option<&Path>) -> Option<(OwnedObjectPath, Interfaces)> {
    objects
        .iter()
        .find(|(_, i)| {
            let dev = prop(i, BLOCK, "Device").and_then(bytes);
            device.is_some_and(|d| dev.as_deref() == Some(d))
                || mount.is_some_and(|m| i.contains_key(FILESYSTEM) && mount_points(i).iter().any(|p| p == m))
        })
        .map(|(path, i)| (path.clone(), i.clone()))
}

fn call(conn: &Connection, object: &OwnedObjectPath, iface: &str, method: &str) -> io::Result<zbus::Message> {
    let options: HashMap<&str, Value> = HashMap::new();
    conn.call_method(Some(SERVICE), object.as_str(), Some(iface), method, &(options,)).map_err(other)
}

/// Mounts `device` where UDisks2 puts it (`/run/media/<user>/<label>`).
pub fn mount(device: &str) -> io::Result<PathBuf> {
    let conn = Connection::system().map_err(other)?;
    let objects = objects(&conn)?;
    let (object, _) = find(&objects, Some(device), None).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let reply = call(&conn, &object, FILESYSTEM, "Mount")?;
    reply.body().deserialize::<String>().map(PathBuf::from).map_err(other)
}

/// Unmounts the file system mounted at `path`; with `eject` also powers off or ejects its drive.
pub fn unmount(path: &Path, eject: bool) -> io::Result<()> {
    let conn = Connection::system().map_err(other)?;
    let objects = objects(&conn)?;
    let (object, ifaces) = find(&objects, None, Some(path)).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    call(&conn, &object, FILESYSTEM, "Unmount")?;
    if !eject {
        return Ok(());
    }
    let Some(Value::ObjectPath(drive)) = prop(&ifaces, BLOCK, "Drive") else { return Ok(()) };
    let drive = OwnedObjectPath::from(drive.to_owned());
    let Some(drive_ifaces) = objects.get(&drive) else { return Ok(()) };
    // A USB stick or disk is powered off (safe to pull); an optical drive ejects its disc.
    if flag(drive_ifaces, DRIVE, "CanPowerOff") {
        call(&conn, &drive, DRIVE, "PowerOff").map(drop)
    } else if flag(drive_ifaces, DRIVE, "Ejectable") {
        call(&conn, &drive, DRIVE, "Eject").map(drop)
    } else {
        Ok(())
    }
}

/// Calls `changed` whenever the mounts change (a thread waiting for `POLLPRI` on `/proc/self/mountinfo`).
pub fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("volume-watch".into()).spawn(move || {
        use rustix::event::{PollFd, PollFlags, poll};
        let Ok(file) = std::fs::File::open("/proc/self/mountinfo") else { return };
        loop {
            let mut fds = [PollFd::new(&file, PollFlags::PRI)];
            match poll(&mut fds, None) {
                Ok(_) if fds[0].revents().contains(PollFlags::PRI) => changed(),
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("filemar: cannot watch the volumes: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_strings_end_at_the_nul() {
        let value = Value::from(vec![b'/', b'd', b'e', b'v', 0u8]);
        assert_eq!(bytes(&value).as_deref(), Some("/dev"));
    }

    #[test]
    fn unlabeled_volumes_are_named_by_size() {
        assert_eq!(size_name(16_000_000_000), "16 GB volume");
    }
}
