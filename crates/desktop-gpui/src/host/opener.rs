//! The system browser and file manager.

use std::path::Path;

use presentation::{
    ipc::error::IpcError,
    lifecycle::{ExplorerTarget, explorer_failed, without_verbatim_prefix},
    navigation::browser_url_allowed,
};
use url::Url;

/// Opens a web address in the system browser; anything else is ignored.
pub fn open_url(url: &Url) {
    if browser_url_allowed(url) && open::that_detached(url.as_str()).is_err() {
        tracing::warn!("the system browser could not be opened");
    }
}

/// Shows a folder, or a folder with one item selected. Blocks until the launch returns.
pub fn open_explorer(target: ExplorerTarget) -> Result<(), IpcError> {
    let shown = match target {
        ExplorerTarget::OpenFolder(path) => open_folder(&without_verbatim_prefix(&path)),
        ExplorerTarget::RevealItem(path) => reveal(&without_verbatim_prefix(&path)),
    };
    shown.map_err(|()| {
        tracing::warn!("the file manager could not be opened");
        explorer_failed()
    })
}

fn open_folder(path: &Path) -> Result<(), ()> {
    // The launcher reports no missing folder, so look first.
    if !path.is_dir() {
        return Err(());
    }
    open::that_detached(path).map_err(|_| ())
}

fn parent(path: &Path) -> Result<&Path, ()> {
    path.parent().ok_or(())
}

#[cfg(windows)]
fn reveal(path: &Path) -> Result<(), ()> {
    use std::{os::windows::ffi::OsStrExt as _, ptr::null};

    use windows_sys::Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
    };

    if !path.exists() {
        return Err(());
    }
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (folder_path, item_path) = (wide(parent(path)?), wide(path));
    // SAFETY: the paths are nul terminated, both lists are freed once, and COM is released
    // only if this call initialised it.
    let selected = unsafe {
        let initialised = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let folder = ILCreateFromPathW(folder_path.as_ptr());
        let item = ILCreateFromPathW(item_path.as_ptr());
        let selected = !folder.is_null() && !item.is_null() && {
            let items = [item.cast_const()];
            SHOpenFolderAndSelectItems(folder, 1, items.as_ptr(), 0) >= 0
        };
        for list in [folder, item] {
            if !list.is_null() {
                ILFree(list);
            }
        }
        if initialised {
            CoUninitialize();
        }
        selected
    };
    if selected {
        Ok(())
    } else {
        open_folder(parent(path)?)
    }
}

#[cfg(target_os = "linux")]
fn reveal(path: &Path) -> Result<(), ()> {
    if !path.exists() {
        return Err(());
    }
    if show_items(path).is_ok() {
        return Ok(());
    }
    open_folder(parent(path)?)
}

/// The freedesktop file manager interface selects the item; not every desktop has it.
#[cfg(target_os = "linux")]
fn show_items(path: &Path) -> Result<(), ()> {
    const NAME: &str = "org.freedesktop.FileManager1";
    let uri = Url::from_file_path(path)?;
    zbus::blocking::Connection::session()
        .and_then(|connection| {
            connection.call_method(
                Some(NAME),
                "/org/freedesktop/FileManager1",
                Some(NAME),
                "ShowItems",
                &(vec![uri.as_str()], ""),
            )
        })
        .map(|_| ())
        .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_missing_target_is_reported_without_opening_anything() {
        let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("no-such-folder");
        for target in [
            ExplorerTarget::OpenFolder(missing.clone()),
            ExplorerTarget::RevealItem(missing.join("item")),
        ] {
            assert_eq!(open_explorer(target).unwrap_err().code, "explorer_failed");
        }
    }
}
