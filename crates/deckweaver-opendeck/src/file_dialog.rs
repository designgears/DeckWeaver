//! The desktop's own file dialog, through its portal, so no toolkit is needed to show one.

use std::collections::HashMap;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use deckweaver_core::SOUND_EXTENSIONS;
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant, Variant};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// The desktop portal's settings and dialogs.
pub async fn portal<'a>(
    connection: &zbus::Connection,
    interface: &'a str,
) -> zbus::Result<zbus::Proxy<'a>> {
    zbus::Proxy::new(connection, PORTAL, PORTAL_PATH, interface).await
}

pub async fn choose_file(folder: &Path) -> Option<PathBuf> {
    choose("Choose a sound", folder, false).await
}

pub async fn choose_folder(folder: &Path) -> Option<PathBuf> {
    choose("Choose a folder", folder, true).await
}

/// `None` if the dialog was cancelled or there is none.
async fn choose(title: &str, folder: &Path, directory: bool) -> Option<PathBuf> {
    match open(title, folder, directory).await {
        Ok(path) => path,
        Err(error) => {
            log::error!("Can't open the file dialog: {error}");
            None
        }
    }
}

async fn open(title: &str, folder: &Path, directory: bool) -> zbus::Result<Option<PathBuf>> {
    use futures_util::StreamExt;

    static COUNT: AtomicU32 = AtomicU32::new(0);
    let token = format!("deckweaver{}", COUNT.fetch_add(1, Ordering::Relaxed));
    let connection = zbus::Connection::session().await?;
    // Listened to before asking, or a quick answer would be missed.
    let sender = connection
        .unique_name()
        .map(|name| name.as_str())
        .unwrap_or_default();
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let request = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let request = ObjectPath::try_from(request)?;
    let answers = zbus::Proxy::new(
        &connection,
        PORTAL,
        request,
        "org.freedesktop.portal.Request",
    );
    let mut answers = answers.await?.receive_signal("Response").await?;

    let mut options: HashMap<&str, Variant> = HashMap::new();
    options.insert("handle_token", token.into());
    options.insert("directory", directory.into());
    // The dialog opens there only if it exists.
    let mut start = folder.as_os_str().as_bytes().to_vec();
    start.push(0);
    options.insert("current_folder", start.into());
    if !directory {
        let any_case = |extension: &&str| {
            let letters = extension.chars().map(|c| match c.is_ascii_alphabetic() {
                true => format!("[{c}{}]", c.to_ascii_uppercase()),
                false => c.to_string(),
            });
            (0u32, format!("*.{}", letters.collect::<String>()))
        };
        let patterns: Vec<(u32, String)> = SOUND_EXTENSIONS.iter().map(any_case).collect();
        options.insert("filters", vec![("Sounds", patterns)].into());
    }
    let chooser = portal(&connection, "org.freedesktop.portal.FileChooser").await?;
    let _: OwnedObjectPath = chooser.call("OpenFile", &("", title, options)).await?;

    let Some(answer) = answers.next().await else {
        return Ok(None);
    };
    let (code, mut results): (u32, HashMap<String, OwnedVariant>) = answer.body().deserialize()?;
    let uris = results.remove("uris").filter(|_| code == 0);
    let uris: Vec<String> = uris.map(Vec::try_from).transpose()?.unwrap_or_default();
    Ok(uris.first().and_then(|uri| path_of(uri)))
}

/// The path in a `file://` address.
fn path_of(uri: &str) -> Option<PathBuf> {
    let escaped = uri.strip_prefix("file://")?;
    // A host may come first, which can only be this one.
    let escaped = &escaped.as_bytes()[escaped.find('/')?..];
    let digit = |at: usize| (*escaped.get(at)? as char).to_digit(16);
    let mut path = Vec::with_capacity(escaped.len());
    let mut at = 0;
    while at < escaped.len() {
        let byte = digit(at + 1)
            .zip(digit(at + 2))
            .filter(|_| escaped[at] == b'%');
        match byte {
            Some((high, low)) => path.push((high * 16 + low) as u8),
            None => path.push(escaped[at]),
        }
        at += if byte.is_some() { 3 } else { 1 };
    }
    Some(std::ffi::OsString::from_vec(path).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_paths() {
        let path = |uri| path_of(uri).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(
            path("file:///home/a/air%20horn.wav").unwrap(),
            "/home/a/air horn.wav"
        );
        assert_eq!(path("file://host/t%C3%BCr.ogg").unwrap(), "/tür.ogg");
        assert_eq!(path("file:///100%.wav").unwrap(), "/100%.wav");
        assert_eq!(path("https://example.org/a.wav"), None);
    }
}
