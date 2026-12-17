use crate::edit;
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Selectable, Sizable,
        button::{Button, ButtonGroup, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};
use lucille_settings::{Field, SettingChoice, Settings, Store};

type Control<S> = dyn Fn(&Entity<Store<S>>, &App) -> AnyElement;
type Reset<S> = dyn Fn(&mut Store<S>) -> Result<(), lucille_settings::Error>;

/// Each row is bound to one persistent preference. The field supplies both
/// the value and reset behavior, so neither needs a second UI declaration.
pub struct Row<S> {
    title: &'static str,
    description: &'static str,
    modified: Box<dyn Fn(&Store<S>) -> bool>,
    reset: std::rc::Rc<Reset<S>>,
    control: Box<Control<S>>,
}

impl<S: Settings> Row<S> {
    fn bound<V: Copy + PartialEq + 'static>(
        title: &'static str,
        field: Field<S, V>,
        control: impl Fn(&Entity<Store<S>>, &App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            title,
            description: field.description,
            modified: Box::new(move |store| store.modified(field)),
            reset: std::rc::Rc::new(move |store| store.reset_field(field)),
            control: Box::new(control),
        }
    }

    pub fn description(mut self, text: &'static str) -> Self {
        self.description = text;
        self
    }

    pub fn choices<V: SettingChoice>(title: &'static str, field: Field<S, V>) -> Self {
        Self::buttons(
            title,
            field,
            V::CHOICES
                .iter()
                .map(|choice| (choice.label, choice.value))
                .collect(),
        )
    }

    fn buttons<V: Copy + PartialEq + 'static>(
        title: &'static str,
        field: Field<S, V>,
        choices: Vec<(&'static str, V)>,
    ) -> Self {
        Self::bound(title, field, move |store, cx| {
            let selected = *field.get(store.read(cx).get());
            ButtonGroup::new("choices")
                .w(px(216.))
                .small()
                .children(choices.iter().map(|&(label, value)| {
                    let store = store.clone();
                    Button::new(label)
                        .debug_selector(move || label.into())
                        .label(label)
                        .flex_1()
                        .min_w_0()
                        .selected(selected == value)
                        .on_click(move |_, _, cx| {
                            let _ = edit(&store, cx, |store| store.update(|s| field.set(s, value)));
                        })
                }))
                .into_any_element()
        })
    }

    pub fn toggle(title: &'static str, field: Field<S, bool>) -> Self {
        Self::buttons(title, field, vec![("On", true), ("Off", false)])
    }

    pub fn stepper(title: &'static str, field: Field<S, u8>, unit: &'static str) -> Self {
        let (min, max) = field.bounds.unwrap_or((u8::MIN, u8::MAX));
        assert!(min <= max, "empty range for {title}");
        Self::bound(title, field, move |store, cx| {
            let value = *field.get(store.read(cx).get());
            let button = |label: &'static str, icon, delta: i8, disabled| {
                let store = store.clone();
                Button::new(label)
                    .debug_selector(move || label.into())
                    .ghost()
                    .small()
                    .icon(icon)
                    .tooltip(label)
                    .disabled(disabled)
                    .on_click(move |_, _, cx| {
                        let _ = edit(&store, cx, |store| {
                            store.update(|s| {
                                let next =
                                    field.get(s).saturating_add_signed(delta).clamp(min, max);
                                field.set(s, next);
                            })
                        });
                    })
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(button("Decrease", IconName::Minus, -1, value <= min))
                .child(
                    div()
                        .text_sm()
                        .text_center()
                        .child(format!("{value}{unit}")),
                )
                .child(button("Increase", IconName::Plus, 1, value >= max))
                .into_any_element()
        })
    }

    pub(super) fn matches(&self, query: &str) -> bool {
        self.title.to_lowercase().contains(query) || self.description.to_lowercase().contains(query)
    }

    pub(super) fn render(
        &self,
        store: &Entity<Store<S>>,
        stacked: bool,
        cx: &App,
    ) -> impl IntoElement + use<S> {
        let theme = cx.theme();
        let title = div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(24.))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title),
            )
            .when((self.modified)(store.read(cx)), |title| {
                let store = store.clone();
                let reset = self.reset.clone();
                title.child(
                    Button::new("reset-field")
                        .debug_selector(|| "reset-field".into())
                        .ghost()
                        .xsmall()
                        .icon(IconName::RotateCcw)
                        .tooltip("Reset to default")
                        .on_click(move |_, _, cx| {
                            let _ = edit(&store, cx, |store| reset(store));
                        }),
                )
            });
        div()
            .id(self.title)
            .debug_selector({
                let title = self.title;
                move || title.into()
            })
            .flex()
            .flex_none()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .when(stacked, |row| row.flex_col().gap_2())
            .when(!stacked, |row| row.items_center().justify_between().gap_6())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .when(!stacked, |d| d.flex_1())
                    .child(title)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(self.description),
                    ),
            )
            .child(div().flex_none().child((self.control)(store, cx)))
    }
}
