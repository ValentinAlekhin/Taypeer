//! Explicit destination selection for one saved entry in its captured session.
use super::*;
use crate::backend::Connection;
use gpui_kit::component::{button::*, *};
use gpui_kit::prelude::FluentBuilder;

struct MoveEntryForm {
    store: Entity<WorkspaceStore>,
    source: EntryMoveSource,
    groups: Vec<GroupChoice>,
    selected: Option<GroupId>,
    attempt: Option<EntryMove>,
    busy: bool,
    error: Option<FormError>,
}

pub(in crate::ui) struct EntryMoveSource {
    pub connection: Connection,
    pub epoch: u64,
    pub entry: EntryId,
    pub caption: String,
}

struct GroupChoice {
    id: GroupId,
    label: String,
    depth: usize,
}

#[derive(Clone)]
pub(in crate::ui) struct EntryMove {
    pub entry: EntryId,
    pub group: GroupId,
    pub operation: taypeer_core::OperationId,
}

impl MoveEntryForm {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(group) = self.selected.clone() else {
            return;
        };
        if self.attempt.is_none() {
            let Ok(operation) = taypeer_services::new_operation_id() else {
                self.error = Some(FormError::Backend);
                cx.notify();
                return;
            };
            self.attempt = Some(EntryMove {
                entry: self.source.entry.clone(),
                group,
                operation,
            });
        }
        let Some(request) = self.attempt.clone() else {
            return;
        };
        self.busy = true;
        self.error = None;
        let form = cx.entity().downgrade();
        let connection = self.source.connection.clone();
        let epoch = self.source.epoch;
        self.store.update(cx, |store, cx| {
            store.move_entry_to(
                connection,
                epoch,
                request,
                Box::new(move |result, window, cx| {
                    window.defer(cx, move |window, cx| {
                        let alive = form.update(cx, |form, cx| {
                            form.busy = false;
                            form.error = result.err().filter(|error| *error != FormError::Canceled);
                            cx.notify();
                        });
                        if alive.is_ok() && result.is_ok() {
                            window.close_dialog(cx);
                        }
                    });
                }),
                window,
                cx,
            );
        });
        cx.notify();
    }
}

impl Render for MoveEntryForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frozen = self.attempt.is_some();
        let rows = self.groups.iter().enumerate().map(|(index, group)| {
            let target = group.id.clone();
            destination_row(
                group,
                index,
                self.selected.as_ref() == Some(&group.id),
                self.busy || frozen,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(target.clone());
                this.error = None;
                cx.notify();
            }))
            .into_any_element()
        });
        move_entry_body(
            &self.source.caption,
            rows,
            self.error,
            move_entry_footer(
                default_button("cancel-entry-move")
                    .label(tr("cancel"))
                    .disabled(self.busy)
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                Button::new("confirm-entry-move")
                    .primary()
                    .label(tr("ui.move"))
                    .loading(self.busy)
                    .disabled(self.busy || self.selected.is_none())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                cx,
            ),
            cx,
        )
    }
}

fn destination_row(
    group: &GroupChoice,
    index: usize,
    selected: bool,
    disabled: bool,
    cx: &App,
) -> Button {
    Button::new(SharedString::from(format!(
        "move-entry-target-{}",
        group.id.as_str()
    )))
    .ghost()
    .accessibility_label(group.label.clone())
    .child(
        div()
            .w_full()
            .min_w_0()
            .text_left()
            .text_size(rems(13. / 16.))
            .font_weight(FontWeight::NORMAL)
            .text_color(if disabled {
                cx.theme().muted_foreground
            } else {
                cx.theme().foreground
            })
            .child(group.label.clone()),
    )
    .w_full()
    .h(rems(3.))
    .rounded_none()
    .border_b_1()
    .border_color(cx.theme().border)
    .px_4()
    .pl(rems(1. + group.depth as f32 * 0.875))
    .text_size(rems(13. / 16.))
    .font_weight(FontWeight::NORMAL)
    .when(!index.is_multiple_of(2), |button| {
        button.bg(cx.theme().button)
    })
    .when(selected, |button| button.bg(cx.theme().list_active))
    .selected(selected)
    .disabled(disabled)
}

fn move_entry_footer(cancel: Button, confirm: Button, cx: &App) -> AnyElement {
    h_flex()
        .mt(rems(2.625))
        .pt_4()
        .border_t_1()
        .border_color(cx.theme().border)
        .justify_end()
        .gap_3()
        .child(cancel.w(rems(6.5625)))
        .child(confirm.w(rems(10.)))
        .into_any_element()
}

fn move_entry_body(
    caption: &str,
    rows: impl IntoIterator<Item = AnyElement>,
    error: Option<FormError>,
    footer: AnyElement,
    cx: &App,
) -> AnyElement {
    v_flex()
        .child(
            div()
                .id("entry-move-source")
                .test_support()
                .aria_label(caption.to_owned())
                .mb_8()
                .text_size(rems(13. / 16.))
                .text_color(cx.theme().muted_foreground)
                .child(caption.to_owned()),
        )
        .child(destination_table(rows, cx))
        .when_some(error, |el, error| {
            el.child(
                div()
                    .id("entry-move-error")
                    .test_support()
                    .aria_label(tr(error.key()))
                    .mt_3()
                    .text_color(cx.theme().danger)
                    .child(tr(error.key())),
            )
        })
        .child(footer)
        .into_any_element()
}

fn destination_table(rows: impl IntoIterator<Item = AnyElement>, cx: &App) -> AnyElement {
    v_flex()
        .child(
            h_flex()
                .h(rems(2.375))
                .px_4()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_size(rems(12. / 16.))
                .text_color(cx.theme().muted_foreground)
                .child(tr("ui.destination_group")),
        )
        .child(
            v_flex()
                .id("entry-move-destinations")
                .max_h(rems(18.))
                .overflow_y_scroll()
                .children(rows),
        )
        .into_any_element()
}

fn group_choices(groups: &[taypeer_services::GroupInfo]) -> Vec<GroupChoice> {
    let mut result = Vec::new();
    let mut pending: Vec<_> = groups
        .iter()
        .rev()
        .filter(|group| group.group.parent.is_none())
        .map(|group| (group, 0))
        .collect();
    while let Some((group, depth)) = pending.pop() {
        result.push(GroupChoice {
            id: group.group.id.clone(),
            label: group.group.name.clone(),
            depth,
        });
        pending.extend(
            groups
                .iter()
                .rev()
                .filter(|child| child.group.parent.as_ref() == Some(&group.group.id))
                .map(|child| (child, depth + 1)),
        );
    }
    result
}

pub(in crate::ui) fn move_entry(
    store: Entity<WorkspaceStore>,
    source: EntryMoveSource,
    groups: Vec<taypeer_services::GroupInfo>,
    destination: Option<GroupId>,
    window: &mut Window,
    cx: &mut App,
) {
    let automatic = destination.is_some();
    let form = cx.new(|_| MoveEntryForm {
        store,
        source,
        groups: group_choices(&groups),
        selected: destination,
        attempt: None,
        busy: false,
        error: None,
    });
    let submit = form.downgrade();
    open_modal(window, cx, move |dialog, window, _| {
        let cancel = form.clone();
        dialog
            .title(tr("ui.move_entry"))
            .width(window.rem_size() * 42.5)
            .overlay_closable(false)
            .close_button(true)
            .child(form.clone())
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| !cancel.read(cx).busy)
    });
    if automatic {
        window.defer(cx, move |window, cx| {
            let _ = submit.update(cx, |form, cx| form.submit(window, cx));
        });
    }
}

#[cfg(feature = "component-rendering")]
/// The real destination table with inert actions and public synthetic groups.
pub fn entry_move_preview(_: &mut Window, cx: &mut App) -> AnyView {
    struct Preview;
    impl Render for Preview {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let groups = [
                ("Работа", 0),
                ("Сервисы", 1),
                ("Инфраструктура", 1),
                ("Личное", 0),
            ];
            let rows = groups
                .into_iter()
                .enumerate()
                .map(|(index, (label, depth))| {
                    destination_row(
                        &GroupChoice {
                            id: GroupId::new(format!("PUBLIC-{index}")),
                            label: label.into(),
                            depth,
                        },
                        index,
                        index == 3,
                        false,
                        cx,
                    )
                    .into_any_element()
                });
            destination_table(rows, cx)
        }
    }
    cx.new(|_| Preview).into()
}
