use crate::{Row, edit};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Icon, Sizable, WindowExt,
        button::ButtonVariant,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder,
    *,
};
use lucille_settings::{Settings, Store};

pub struct Page<S> {
    title: &'static str,
    rows: Vec<Row<S>>,
}

impl<S> Page<S> {
    pub fn new(title: &'static str) -> Self {
        Self {
            title,
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, row: Row<S>) -> Self {
        self.rows.push(row);
        self
    }
}

/// Render in a GPUI Kit window. Search shows all matching rows together,
/// in declaration order. Selecting a category exits search.
pub struct SettingsView<S> {
    store: Entity<Store<S>>,
    pages: Vec<Page<S>>,
    selected: usize,
    search: Entity<InputState>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl<S: Settings> SettingsView<S> {
    pub fn new(
        store: Entity<Store<S>>,
        pages: impl IntoIterator<Item = Page<S>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pages: Vec<_> = pages.into_iter().collect();
        assert!(!pages.is_empty(), "expected at least one settings page");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search settings…"));
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    let _ = edit(&this.store, cx, Store::reload);
                }
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            store,
            pages,
            selected: 0,
            search,
            focus,
            _subscriptions: subscriptions,
        }
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = index;
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn confirm_reset(&self, window: &mut Window, cx: &mut App) {
        let store = self.store.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let store = store.clone();
            alert
                .title("Reset to defaults?")
                .description("Reset all local settings to their defaults.")
                .show_cancel(true)
                .ok_text("Reset")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    let _ = edit(&store, cx, Store::reset);
                    true
                })
        });
    }
}

impl<S: Settings> Render for SettingsView<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let query = self.search.read(cx).value().trim().to_lowercase();
        let stacked = window.viewport_size().width < px(720.);
        let action = |title: &'static str| {
            div()
                .id(title)
                .debug_selector(move || title.into())
                .px_2()
                .py_1()
                .rounded_md()
                .flex()
                .items_center()
                .justify_between()
                .text_sm()
                .cursor_pointer()
                .hover(|row| row.bg(theme.sidebar_accent.opacity(0.5)))
                .child(title)
        };
        let mut sidebar = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_none()
            .w(px(220.))
            .h_full()
            .p_3()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                div().pb_2().child(
                    Input::new(&self.search).small().cleanable(true).prefix(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            );
        let mut content = div()
            .id("settings-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px_8()
            .pb_8()
            .flex()
            .flex_col();
        if let Some(problem) = self.store.read(cx).problem() {
            content = content.child(
                div()
                    .mt_4()
                    .p_3()
                    .text_sm()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.danger)
                    .child(
                        problem
                            .lines()
                            .next()
                            .unwrap_or("Invalid settings")
                            .to_owned(),
                    ),
            );
        }
        let mut found = false;
        for (index, page) in self.pages.iter().enumerate() {
            let whole_page = query.is_empty() || page.title.to_lowercase().contains(&query);
            let mut rows = page
                .rows
                .iter()
                .filter(|row| whole_page || row.matches(&query))
                .peekable();
            if rows.peek().is_none() {
                continue;
            }
            let active = query.is_empty() && index == self.selected;
            sidebar = sidebar.child(
                action(page.title)
                    .when(active, |row| {
                        row.bg(theme.sidebar_accent)
                            .text_color(theme.sidebar_accent_foreground)
                    })
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.select(index, window, cx)),
                    ),
            );
            if !active && query.is_empty() {
                continue;
            }
            found = true;
            content = content
                .child(
                    div()
                        .pt_4()
                        .pb_1()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(page.title),
                )
                .child(
                    div()
                        .id(page.title)
                        .flex_none()
                        .flex()
                        .flex_col()
                        .children(rows.map(|row| row.render(&self.store, stacked, cx))),
                );
        }
        if !found {
            content = content.child(
                div()
                    .pt_8()
                    .text_sm()
                    .child(format!("No settings match “{query}”.")),
            );
        }
        sidebar = sidebar
            .child(div().flex_1())
            .child(div().h(px(1.)).my_2().bg(theme.sidebar_border))
            .child(
                action("Edit settings.yaml")
                    .child(Icon::new(IconName::ExternalLink).xsmall())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.open_with_system(this.store.read(cx).path())
                    })),
            )
            .child(
                action("Reset to defaults")
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_reset(window, cx))),
            );
        div()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && !event.keystroke.modifiers.modified()
                    && !window.has_active_dialog(cx)
                {
                    cx.stop_propagation();
                    window.remove_window();
                }
            }))
            .size_full()
            .flex()
            .overflow_hidden()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(sidebar)
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, Row, SettingsView};
    use gpui_kit as gpui;
    use gpui_kit::{
        AppContext, Modifiers, TestAppContext, VisualTestContext,
        component::{Root, WindowExt},
        px, size,
    };
    use lucille_settings::{Settings, Store, field};
    use serde::{Deserialize, Serialize};

    #[derive(Serialize, Deserialize, Clone, PartialEq)]
    struct Prefs {
        size: u8,
        compact: bool,
    }
    impl Settings for Prefs {
        const DEFAULTS: &str = "size: 14\ncompact: false\n";
    }

    fn pages() -> [Page<Prefs>; 2] {
        [
            Page::new("Appearance").row(Row::stepper(
                "Text size",
                field!(Prefs, size),
                11..=20,
                " px",
            )),
            Page::new("Layout").row(
                Row::toggle("Compact", field!(Prefs, compact)).description("Reduce text spacing."),
            ),
        ]
    }

    #[gpui::test]
    fn search_across_pages_and_persist_resets(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.yaml");
        let store = cx.update(|cx| {
            gpui::init(cx);
            cx.new(|_| Store::<Prefs>::open(&path).unwrap())
        });
        let initial = std::fs::read_to_string(&path).unwrap();
        let mut view = None;
        let (_, window) = cx.add_window_view(|window, cx| {
            let settings = cx.new(|cx| SettingsView::new(store.clone(), pages(), window, cx));
            view = Some(settings.clone());
            Root::new(settings, window, cx)
        });
        let view = view.unwrap();
        let draw = |w: &mut VisualTestContext| w.update(|window, cx| window.draw(cx).clear(cx));
        let click = |w: &mut VisualTestContext, target| {
            draw(w);
            let bounds = w
                .debug_bounds(target)
                .unwrap_or_else(|| panic!("missing {target}"));
            w.simulate_click(bounds.center(), Modifiers::default());
        };
        window.simulate_resize(size(px(820.), px(560.)));
        draw(window);
        assert!(window.debug_bounds("Compact").is_none());
        window.update(|window, cx| {
            view.read(cx)
                .search
                .clone()
                .update(cx, |input, cx| input.set_value("text", window, cx));
        });
        draw(window);
        assert!(window.debug_bounds("Compact").is_some());
        assert!(window.debug_bounds("Text size").is_some());
        click(window, "Layout");
        draw(window);
        assert!(window.debug_bounds("Text size").is_none());
        click(window, "On");
        assert!(window.update(|_, cx| store.read(cx).get().compact));
        click(window, "reset-field");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
        window.simulate_resize(size(px(560.), px(360.)));
        click(window, "Appearance");
        click(window, "Increase");
        assert_eq!(window.update(|_, cx| store.read(cx).get().size), 15);
        click(window, "Reset to defaults");
        assert!(window.update(|window, cx| window.has_active_dialog(cx)));
        window.simulate_keystrokes("enter");
        assert_eq!(std::fs::read_to_string(path).unwrap(), initial);
    }
}
