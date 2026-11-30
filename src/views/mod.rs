pub mod add_vn;
pub mod detail;
pub mod dropdown;
pub mod icons;
pub mod library;
pub mod settings;
pub use add_vn::{AddVnForm, NewVN};
pub use detail::DetailView;
pub use dropdown::{Dropdown, DropdownOption};
pub use library::{LibraryView, invalidate_cover_cache, local_path_to_data_url};
pub use settings::SettingsView;

use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static FILE_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

struct ActiveFileDialogGuard;

impl Drop for ActiveFileDialogGuard {
    fn drop(&mut self) {
        FILE_DIALOG_OPEN.store(false, Ordering::Release);
    }
}

/// Runs a native file or folder dialog asynchronously outside Dioxus event dispatch.
pub fn spawn_file_dialog<Open, Fut, OnPick>(open_dialog: Open, mut on_pick: OnPick)
where
    Open: FnOnce() -> Fut,
    Fut: Future<Output = Option<rfd::FileHandle>> + 'static,
    OnPick: FnMut(PathBuf) + 'static,
{
    if FILE_DIALOG_OPEN
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let dialog_fut = open_dialog();
    dioxus::prelude::spawn(async move {
        let _guard = ActiveFileDialogGuard;
        if let Some(file) = dialog_fut.await {
            on_pick(file.path().to_path_buf());
        }
    });
}
