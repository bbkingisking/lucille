//! A searchable settings view for Lucille applications.
//!
//! The pages hold settings only: every row is bound to a stored field. What an app wants within reach but isn't a setting, such as its account window, is a [Link] in the sidebar.
//!
//! Share one `Entity<Store<S>>` between the app and the window. Observe it to apply the current settings, including external edits. Window creation, activation policy and application side effects stay with the host.
mod row;
mod view;

use gpui_kit::{App, Entity};
use lucille_settings::{Error, Settings, Store};
pub use row::{Row, choice};
pub use view::{Link, Page, SettingsView};

/// Notify if the settings or the problem changed, even on failure: the banner may be new, and a valid external edit may have been picked up before a proposed UI change failed. Otherwise stay quiet, as a reload on every window activation mostly finds nothing new.
pub fn edit<S: Settings>(
    store: &Entity<Store<S>>,
    cx: &mut App,
    operation: impl FnOnce(&mut Store<S>) -> Result<(), Error>,
) -> Result<(), Error> {
    store.update(cx, |store, cx| {
        let settings = store.get().clone();
        let problem = store.problem().map(str::to_owned);
        let result = operation(store);
        if *store.get() != settings || store.problem() != problem.as_deref() {
            cx.notify();
        }
        result
    })
}
