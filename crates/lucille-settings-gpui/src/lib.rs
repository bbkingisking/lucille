//! A searchable settings view for Lucille applications.
//!
//! Share one `Entity<Store<S>>` between the app and the window. Observe it
//! to apply the current settings, including external edits. Window creation,
//! activation policy and application side effects stay with the host.
mod row;
mod view;

use gpui_kit::{App, Entity};
use lucille_settings::{Error, Settings, Store};
pub use row::Row;
pub use view::{Page, SettingsView};

/// Notify even on failure. The banner may have changed, and a valid external
/// edit may have been picked up before a proposed UI change failed.
pub fn edit<S: Settings>(
    store: &Entity<Store<S>>,
    cx: &mut App,
    operation: impl FnOnce(&mut Store<S>) -> Result<(), Error>,
) -> Result<(), Error> {
    store.update(cx, |store, cx| {
        let result = operation(store);
        cx.notify();
        result
    })
}
