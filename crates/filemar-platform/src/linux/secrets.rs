//! Stored secrets on Linux: the Secret Service (GNOME Keyring, KWallet, KeePassXC) through `oo7`, in the default
//! collection. An item's label is its name, its attributes `application = filemar` and `name`. The calls run on
//! the calling worker; the service may ask the user to unlock the collection first.

use filemar_core::secret::Secret;
use std::io;

/// The attributes that find the item `name`.
fn attributes(name: &str) -> [(&'static str, &str); 2] {
    [("application", "filemar"), ("name", name)]
}

/// No Secret Service on the session bus is `Unsupported`; the rest keeps its message.
fn error(e: oo7::Error) -> io::Error {
    let text = e.to_string();
    // No D-Bus error names survive in `oo7`'s errors, only their texts.
    let missing = ["ServiceUnknown", "NameHasNoOwner", "not provided by any .service files"];
    if missing.iter().any(|m| text.contains(m)) {
        io::Error::new(io::ErrorKind::Unsupported, "no Secret Service (keyring) is running")
    } else {
        io::Error::other(text)
    }
}

/// The default collection, unlocked.
async fn keyring() -> io::Result<oo7::Keyring> {
    let keyring = oo7::Keyring::new().await.map_err(error)?;
    keyring.unlock().await.map_err(error)?;
    Ok(keyring)
}

pub fn set(name: &str, secret: &str) -> io::Result<()> {
    async_io::block_on(async {
        let keyring = keyring().await?;
        keyring.create_item(name, &attributes(name), oo7::Secret::text(secret), true).await.map_err(error)
    })
}

pub fn get(name: &str) -> io::Result<Option<Secret>> {
    async_io::block_on(async {
        let keyring = keyring().await?;
        let Some(item) = keyring.search_items(&attributes(name)).await.map_err(error)?.into_iter().next() else {
            return Ok(None);
        };
        item.unlock().await.map_err(error)?;
        // `oo7::Secret` overwrites its bytes when it is dropped.
        let secret = item.secret().await.map_err(error)?;
        let text = std::str::from_utf8(secret.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the stored secret is no text"))?;
        Ok(Some(Secret::new(text)))
    })
}

pub fn delete(name: &str) -> io::Result<()> {
    async_io::block_on(async { keyring().await?.delete(&attributes(name)).await.map_err(error) })
}
