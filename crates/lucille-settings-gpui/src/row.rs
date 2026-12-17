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
use std::{cell::RefCell, path::PathBuf, rc::Rc};

type Control<S> = dyn Fn(&Entity<Store<S>>, &App) -> AnyElement;
type Modified<S> = dyn Fn(&Store<S>) -> bool;
type Reset<S> = dyn Fn(&mut Store<S>) -> Result<(), lucille_settings::Error>;
type Problem = dyn Fn(&App) -> Option<String>;
type Keep = dyn Fn(PathBuf, &mut App) -> Task<Result<PathBuf, String>>;

/// One button of a group of choices, the selected one filled with the theme's primary color. Public so that an app's other windows can match.
pub fn choice(label: &'static str, selected: bool, cx: &App) -> Button {
    let theme = cx.theme();
    Button::new(label)
        .label(label)
        .flex_1()
        .min_w_0()
        .selected(selected)
        .when(selected, |button| {
            button
                .bg(theme.primary)
                .border_color(theme.primary)
                .text_color(theme.primary_foreground)
        })
}

/// Each row is bound to one persistent preference. The field supplies both the value and reset behavior, so neither needs a second UI declaration.
pub struct Row<S> {
    title: &'static str,
    description: &'static str,
    modified: Box<Modified<S>>,
    reset: Rc<Reset<S>>,
    control: Box<Control<S>>,
    problem: Option<Box<Problem>>,
}

impl<S: Settings> Row<S> {
    fn bound<V: Clone + PartialEq + 'static>(
        title: &'static str,
        field: Field<S, V>,
        control: impl Fn(&Entity<Store<S>>, &App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            title,
            description: field.description,
            modified: Box::new({
                let field = field.clone();
                move |store| store.modified(field.clone())
            }),
            reset: Rc::new(move |store| store.reset_field(field.clone())),
            control: Box::new(control),
            problem: None,
        }
    }

    pub fn description(mut self, text: &'static str) -> Self {
        self.description = text;
        self
    }

    /// Something wrong with the setting's value that only the app can tell, shown under the row: say, a file that's gone. Notify the view when it changes.
    pub fn problem(mut self, problem: impl Fn(&App) -> Option<String> + 'static) -> Self {
        self.problem = Some(match self.problem.take() {
            Some(first) => Box::new(move |cx| first(cx).or_else(|| problem(cx))),
            None => Box::new(problem),
        });
        self
    }

    /// A file, shown by name, with a button to choose another. `keep` gets the file chosen and returns the path to store, or why it can't be used, which shows under the row. It may check the file, copy it somewhere safe, or shorten its path.
    pub fn file(
        title: &'static str,
        field: Field<S, Option<PathBuf>>,
        keep: impl Fn(PathBuf, &mut App) -> Task<Result<PathBuf, String>> + 'static,
    ) -> Self {
        let keep: Rc<Keep> = Rc::new(keep);
        let refused = Rc::new(RefCell::new(None::<String>));
        let mut row = Self::bound(title, field.clone(), {
            let refused = refused.clone();
            move |store, cx| {
                let name = match field.get(store.read(cx).get()) {
                    Some(path) => path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                    None => "None".into(),
                };
                let (field, keep, refused) = (field.clone(), keep.clone(), refused.clone());
                let store_ = store.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .max_w(px(160.))
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(name),
                    )
                    .child(
                        Button::new("choose-file")
                            .debug_selector(|| "choose-file".into())
                            .outline()
                            .small()
                            .label("Choose…")
                            // Nothing can be stored until the file is fixed.
                            .disabled(store.read(cx).problem().is_some())
                            .on_click(move |_, _, cx| {
                                choose(
                                    store_.clone(),
                                    field.clone(),
                                    keep.clone(),
                                    refused.clone(),
                                    cx,
                                )
                            }),
                    )
                    .into_any_element()
            }
        });
        let reset = row.reset.clone();
        row.reset = Rc::new({
            let refused = refused.clone();
            move |store| {
                refused.take();
                reset(store)
            }
        });
        row.problem(move |_| refused.borrow().clone())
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
                .outline()
                .small()
                .children(choices.iter().map(|&(label, value)| {
                    let store = store.clone();
                    choice(label, selected == value, cx)
                        .debug_selector(move || label.into())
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
        let content = div()
            .flex()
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
            .child(div().flex_none().child((self.control)(store, cx)));
        div()
            .id(self.title)
            .debug_selector({
                let title = self.title;
                move || title.into()
            })
            .flex()
            .flex_col()
            .flex_none()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(content)
            .children(
                self.problem
                    .as_ref()
                    .and_then(|problem| problem(cx))
                    .map(|problem| {
                        div()
                            .debug_selector(|| "row-problem".into())
                            .pt_1()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(problem)
                    }),
            )
    }
}

/// Ask for a file, pass it through `keep`, and store what comes back. Clicks have no error channel, so a refusal is left for the row to show.
fn choose<S: Settings>(
    store: Entity<Store<S>>,
    field: Field<S, Option<PathBuf>>,
    keep: Rc<Keep>,
    refused: Rc<RefCell<Option<String>>>,
    cx: &mut App,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |cx| {
        let kept = match picked.await {
            Ok(Ok(Some(paths))) => {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                cx.update(|cx| keep(path, cx)).await
            }
            Ok(Ok(None)) | Err(_) => return,
            Ok(Err(error)) => Err(format!("Couldn't open a file dialog: {error}")),
        };
        cx.update(|cx| {
            *refused.borrow_mut() = match kept {
                Ok(path) => {
                    let _ = edit(&store, cx, |store| {
                        store.update(|settings| field.set(settings, Some(path)))
                    });
                    None
                }
                Err(why) => Some(why),
            };
            // The refusal isn't in the store, so `edit` doesn't announce it.
            cx.refresh_windows();
        });
    })
    .detach();
}
