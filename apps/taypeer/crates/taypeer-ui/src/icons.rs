//! Searchable offline Lucide selection shared by entry and group forms.
use super::style::*;
use gpui_kit::{
    base::actions::Confirm,
    component::{
        button::*,
        input::{Enter, Input, InputEvent, InputState, MoveDown},
        *,
    },
    prelude::FluentBuilder,
    *,
};
use std::rc::Rc;

/// Complete pinned local catalogue, including retained compatible names.
pub use taypeer_core::LUCIDE_KEYS as ICONS;

const COLUMNS: usize = 10;
const LOCALIZED_ICONS: &[&str] = &[
    "key-round",
    "globe",
    "folder",
    "server",
    "mail",
    "user",
    "heart",
    "star",
    "shield",
    "laptop",
    "terminal",
    "credit-card",
    "wallet",
    "home",
    "bookmark",
    "smartphone",
    "users",
    "database",
];

type SelectIcon = Rc<dyn Fn(&str, &mut App)>;

fn icon_option(name: &'static str, selected: bool, button: Button, cx: &App) -> AnyElement {
    let label = label(name);
    div()
        .id(SharedString::from(format!("icon-option-{name}")))
        .test_support()
        .role(Role::GridCell)
        .aria_label(label.clone())
        .aria_selected(selected)
        .w(rems(3.))
        .h(rems(2.75))
        .rounded(rems(0.25))
        .bg(if selected {
            cx.theme().list_active
        } else {
            cx.theme().button
        })
        .child(
            button
                .ghost()
                .selected(selected)
                .when(selected, |button| button.bg(cx.theme().list_active))
                .icon(icon(name).text_color(cx.theme().foreground))
                .tooltip(label.clone())
                .accessibility_label(label)
                .tab_stop(false)
                .w(rems(3.))
                .h(rems(2.75)),
        )
        .into_any_element()
}

fn label(name: &str) -> String {
    if LOCALIZED_ICONS.contains(&name) {
        format!("{} · {name}", tr(&format!("ui.icon.{name}")))
    } else {
        name.to_owned()
    }
}

fn matching_icons(query: &str) -> Vec<&'static str> {
    let query = query.trim().to_lowercase();
    ICONS
        .iter()
        .copied()
        .filter(|name| name.contains(&query) || label(name).to_lowercase().contains(&query))
        .collect()
}

struct IconPicker {
    search: Entity<InputState>,
    grid_focus: FocusHandle,
    matches: Vec<&'static str>,
    selected: Option<&'static str>,
    cursor: usize,
    scroll: UniformListScrollHandle,
    on_select: Option<SelectIcon>,
    _subscription: Subscription,
}

impl IconPicker {
    fn new(
        selected: &str,
        on_select: Option<SelectIcon>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_placeholder(tr("ui.icon_search"), window, cx);
            input
        });
        let subscription = cx.subscribe_in(
            &search,
            window,
            |this, search, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.matches = matching_icons(search.read(cx).value().as_str());
                    this.cursor = this
                        .selected
                        .and_then(|selected| this.matches.iter().position(|name| *name == selected))
                        .unwrap_or(0);
                    this.scroll
                        .scroll_to_item(this.cursor / COLUMNS, ScrollStrategy::Top);
                    cx.notify();
                }
            },
        );
        let selected = ICONS.iter().copied().find(|name| *name == selected);
        let cursor = selected
            .and_then(|selected| ICONS.iter().position(|name| *name == selected))
            .unwrap_or(0);
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(cursor / COLUMNS, ScrollStrategy::Center);
        Self {
            search,
            grid_focus: cx.focus_handle(),
            matches: ICONS.to_vec(),
            selected,
            cursor,
            scroll,
            on_select,
            _subscription: subscription,
        }
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.matches.get(index).copied() else {
            return;
        };
        self.cursor = index;
        self.selected = Some(name);
        self.grid_focus.focus(window, cx);
        self.scroll
            .scroll_to_item(index / COLUMNS, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn confirm(&self, name: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = name
            && let Some(on_select) = &self.on_select
        {
            on_select(name, cx);
            window.close_dialog(cx);
        }
    }

    fn confirm_candidate(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.focus_handle(cx).is_focused(window)
            || self.grid_focus.contains_focused(window, cx)
        {
            self.confirm(self.matches.get(self.cursor).copied(), window, cx);
            cx.stop_propagation();
        } else {
            cx.propagate();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.control
            || event.keystroke.modifiers.platform
            || event.keystroke.modifiers.alt
        {
            return;
        }
        let searching = self.search.focus_handle(cx).is_focused(window);
        let grid = self.grid_focus.contains_focused(window, cx);
        let key = event.keystroke.key.as_str();
        if !searching && !grid {
            return;
        }
        if key == "enter" {
            self.confirm(self.matches.get(self.cursor).copied(), window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.matches.is_empty() {
            return;
        }
        if searching && key == "down" {
            self.select(self.cursor, window, cx);
        } else if grid {
            if key == "up" && self.cursor < COLUMNS {
                self.search
                    .update(cx, |search, cx| search.focus(window, cx));
            } else {
                let cursor = match key {
                    "left" => self.cursor.saturating_sub(1),
                    "right" => (self.cursor + 1).min(self.matches.len() - 1),
                    "up" => self.cursor.saturating_sub(COLUMNS),
                    "down" => (self.cursor + COLUMNS).min(self.matches.len() - 1),
                    "home" => 0,
                    "end" => self.matches.len() - 1,
                    "space" => self.cursor,
                    _ => return,
                };
                self.select(cursor, window, cx);
            }
        } else {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn row(&self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let start = row * COLUMNS;
        let end = (start + COLUMNS).min(self.matches.len());
        h_flex()
            .id(("icon-row", row))
            .test_support()
            .role(Role::Row)
            .h(rems(3.375))
            .items_start()
            .gap(rems(0.875))
            .children((start..end).map(|index| {
                let name = self.matches[index];
                let selected = self.selected == Some(name);
                icon_option(
                    name,
                    selected,
                    Button::new(SharedString::from(format!("icon-choice-{name}"))).on_click(
                        cx.listener(move |this, _, window, cx| {
                            if let Some(index) = this.matches.iter().position(|key| *key == name) {
                                this.select(index, window, cx);
                            }
                        }),
                    ),
                    cx,
                )
            }))
            .into_any_element()
    }
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let caption = format!(
            "{} Lucide · {}",
            tr("ui.icon_selected"),
            self.selected.unwrap_or("—")
        );
        v_flex()
            .capture_key_down(cx.listener(Self::key_down))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                this.confirm_candidate(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Confirm, window, cx| {
                this.confirm_candidate(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.search.focus_handle(cx).is_focused(window) {
                    this.select(this.cursor, window, cx);
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .child(
                Input::new(&self.search)
                    .id("icon-search")
                    .aria_label(tr("ui.icon_search"))
                    .prefix(icon("search"))
                    .cleanable(true)
                    .bordered(false),
            )
            .child(
                div()
                    .id("icon-grid")
                    .test_support()
                    .role(Role::Grid)
                    .aria_label(tr("ui.choose_icon"))
                    .track_focus(&self.grid_focus)
                    .mt_7()
                    .h(rems(13.5))
                    .when(self.matches.is_empty(), |el| {
                        el.child(
                            div()
                                .id("icon-no-results")
                                .test_support()
                                .child(tr("ui.icons_not_found")),
                        )
                    })
                    .when(!self.matches.is_empty(), |el| {
                        el.child(
                            uniform_list(
                                "icon-results",
                                self.matches.len().div_ceil(COLUMNS),
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    range.map(|row| this.row(row, cx)).collect()
                                }),
                            )
                            .track_scroll(&self.scroll)
                            .h_full()
                            .w_full(),
                        )
                    }),
            )
            .child(
                div()
                    .id("icon-selection")
                    .test_support()
                    .aria_label(caption.clone())
                    .mt_4()
                    .text_size(rems(13. / 16.))
                    .text_color(cx.theme().muted_foreground)
                    .child(caption),
            )
            .child(
                h_flex()
                    .mt_8()
                    .pt_4()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .justify_end()
                    .gap_3()
                    .child(
                        default_button("cancel-icon")
                            .label(tr("cancel"))
                            .w(rems(6.5625))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-icon")
                            .primary()
                            .label(tr("ui.select_icon"))
                            .w(rems(10.))
                            .disabled(self.selected.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm(this.selected, window, cx)
                            })),
                    ),
            )
    }
}

/// Open the local catalogue. Selection remains staged until Choose or Enter; Cancel changes nothing.
pub fn choose(
    selected: String,
    on_select: impl Fn(&str, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let picker = cx.new(|cx| IconPicker::new(&selected, Some(Rc::new(on_select)), window, cx));
    let search = picker.read(cx).search.clone();
    window.open_dialog(cx, move |dialog, window, _| {
        dialog
            .title(tr("ui.choose_icon"))
            .width(window.rem_size() * 42.5)
            .child(picker.clone())
    });
    window.defer(cx, move |window, cx| {
        search.update(cx, |search, cx| search.focus(window, cx))
    });
}

#[cfg(feature = "component-rendering")]
/// Retained full-catalogue content using the real search, virtual grid, selection and footer.
pub fn icon_picker_preview(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| IconPicker::new("key-round", None, window, cx))
        .into()
}

#[cfg(feature = "component-rendering")]
/// One real catalogue cell matching the uniquely named saved FIG option.
pub fn icon_option_preview(_: &mut Window, cx: &mut App) -> AnyView {
    struct Preview;
    impl Render for Preview {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            icon_option("key-round", true, Button::new("icon-choice-key-round"), cx)
        }
    }
    cx.new(|_| Preview).into()
}

#[cfg(test)]
mod tests {
    use super::{ICONS, matching_icons};

    #[test]
    fn complete_catalogue_search_is_case_insensitive_and_allows_no_matches() {
        assert_eq!(matching_icons("").len(), ICONS.len());
        assert!(matching_icons("ALARM-CLOCK").contains(&"alarm-clock"));
        assert!(matching_icons("PUBLIC no such Lucide icon").is_empty());
        assert!(matching_icons("z").contains(&"zoom-in"));
    }
}
