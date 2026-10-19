//! Row actions retain their source identity instead of borrowing the table selection.
use super::{style::*, workspace::WorkspaceStore};
use crate::ui_state::{DatabaseId, EntryAction, EntryId, EntryTarget, GroupId, Route, SearchScope};
use gpui_kit::{
    component::{menu::*, tooltip::Tooltip, *},
    *,
};

#[derive(Clone)]
pub(super) struct CopyOrigin {
    route: Route,
    database: Option<DatabaseId>,
    entry: Option<EntryId>,
    group: Option<GroupId>,
    query: String,
    scope: SearchScope,
}
impl CopyOrigin {
    fn capture(store: &WorkspaceStore) -> Self {
        Self {
            route: store.route(),
            database: store.selected_database().cloned(),
            entry: store.state().selected.clone(),
            group: store.state().group.clone(),
            query: store.state().query.clone(),
            scope: store.state().scope,
        }
    }
    pub(super) fn is_current(&self, store: &WorkspaceStore) -> bool {
        self.route == Route::Workspace
            && store.route() == self.route
            && store.selected_database() == self.database.as_ref()
            && store.state().selected == self.entry
            && store.state().group == self.group
            && store.state().query == self.query
            && store.state().scope == self.scope
    }
}

fn action_item(
    label: &'static str,
    store: &Entity<WorkspaceStore>,
    target: &EntryTarget,
    action: EntryAction,
    disabled: bool,
) -> PopupMenuItem {
    let store = store.clone();
    let target = target.clone();
    PopupMenuItem::new(tr(label))
        .disabled(disabled)
        .on_click(move |_, window, cx| {
            store.update(cx, |store, cx| {
                store.request_entry_action(target.clone(), action.clone(), window, cx)
            });
        })
}

pub(super) fn context_menu(
    menu: PopupMenu,
    store: &Entity<WorkspaceStore>,
    target: EntryTarget,
    cx: &App,
) -> PopupMenu {
    let state = store.read(cx);
    let writable = state.entry_target_writable(&target, cx) && !state.busy();
    let readable = state.entry_target_current(&target, cx) && !state.busy();
    let origin = CopyOrigin::capture(state);
    let username_store = store.clone();
    let username_target = target.clone();
    let username_origin = origin.clone();
    let password_store = store.clone();
    let password_target = target.clone();
    let delete_store = store.clone();
    let delete_target = target.clone();
    menu.item(action_item(
        "edit",
        store,
        &target,
        EntryAction::Edit,
        !writable,
    ))
    .item(
        PopupMenuItem::element(|_, _| {
            div()
                .id("entry-context-clone")
                .test_support()
                .aria_label(tr("ui.clone_entry"))
                .child(tr("ui.clone_entry"))
                .tooltip(|window, cx| {
                    Tooltip::new(tr("ui.clone_entry_unavailable")).build(window, cx)
                })
        })
        .disabled(true),
    )
    .item(action_item(
        "ui.move_entry",
        store,
        &target,
        EntryAction::Move,
        !writable,
    ))
    .item(
        PopupMenuItem::element(|_, cx| {
            div()
                .id("entry-context-trash")
                .test_support()
                .aria_label(tr("ui.delete_entry"))
                .text_color(cx.theme().danger)
                .child(tr("ui.delete_entry"))
        })
        .disabled(!writable)
        .on_click(move |_, window, cx| {
            delete_store.update(cx, |store, cx| {
                store.request_entry_action(delete_target.clone(), EntryAction::Trash, window, cx)
            });
        }),
    )
    .item(
        PopupMenuItem::new(tr("ui.copy_username"))
            .disabled(!readable)
            .on_click(move |_, _, cx| {
                username_store.update(cx, |store, cx| {
                    store.copy_entry_username(&username_target, &username_origin, cx)
                });
            }),
    )
    .item(
        PopupMenuItem::new(tr("ui.copy_password"))
            .disabled(!readable)
            .on_click(move |_, _, cx| {
                password_store.update(cx, |store, cx| {
                    store.copy_entry_password(&password_target, &origin, cx)
                });
            }),
    )
}

#[derive(Clone)]
pub(super) struct EntryDrag {
    target: EntryTarget,
}

struct DragPreview {
    store: WeakEntity<WorkspaceStore>,
    drag: EntryDrag,
}
impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self.store.upgrade().and_then(|store| {
            let store = store.read(cx);
            if !drag_is_current(&self.drag, store, cx) {
                return None;
            }
            store
                .catalog()
                .read(cx)
                .entry(&self.drag.target.database, &self.drag.target.entry)
                .map(|entry| SharedString::from(entry.content.title.clone()))
        });
        let Some(label) = label else {
            return div().into_any_element();
        };
        h_flex()
            .id("entry-drag-preview")
            .test_support()
            .px_3()
            .py_1()
            .gap_2()
            .rounded_md()
            .bg(cx.theme().title_bar)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(icon("file-key-2"))
            .child(label)
            .into_any_element()
    }
}

fn drag_is_current(drag: &EntryDrag, store: &WorkspaceStore, cx: &App) -> bool {
    store.selected_database() == Some(&drag.target.database)
        && store.entry_target_writable(&drag.target, cx)
        && !store.busy()
}

pub(super) fn draggable_row(
    row: Stateful<Div>,
    target: EntryTarget,
    store: &Entity<WorkspaceStore>,
    cx: &App,
) -> Stateful<Div> {
    let drag = EntryDrag { target };
    if !drag_is_current(&drag, store.read(cx), cx) {
        return row;
    }
    let store = store.downgrade();
    row.on_drag(drag, move |drag, _, _, cx| {
        cx.stop_propagation();
        cx.new(|_| DragPreview {
            store: store.clone(),
            drag: drag.clone(),
        })
    })
}

fn accepts_drop(drag: &EntryDrag, group: &GroupId, store: &WorkspaceStore, cx: &App) -> bool {
    if !drag_is_current(drag, store, cx) {
        return false;
    }
    let catalog = store.catalog().read(cx);
    let Some(database) = catalog.database(&drag.target.database) else {
        return false;
    };
    database
        .groups
        .iter()
        .any(|candidate| &candidate.id == group)
        && catalog
            .entry(&drag.target.database, &drag.target.entry)
            .is_some_and(|entry| &entry.group != group)
}

/// Add entry placement without replacing the group's typed ordering gesture.
pub(super) fn group_drop_target(
    row: Stateful<Div>,
    group: &GroupId,
    store: &Entity<WorkspaceStore>,
) -> Stateful<Div> {
    let paint_store = store.clone();
    let paint_group = group.clone();
    let drop_store = store.clone();
    let drop_group = group.clone();
    row.drag_over::<EntryDrag>(move |style, drag, _, cx| {
        if accepts_drop(drag, &paint_group, paint_store.read(cx), cx) {
            style
                .bg(cx.theme().list_active)
                .border_1()
                .rounded_md()
                .border_color(cx.theme().ring)
        } else {
            style
        }
    })
    .on_drop(move |drag: &EntryDrag, window, cx| {
        cx.stop_propagation();
        if !accepts_drop(drag, &drop_group, drop_store.read(cx), cx) {
            return;
        }
        drop_store.update(cx, |store, cx| {
            store.request_entry_action(
                drag.target.clone(),
                EntryAction::MoveTo(drop_group.clone()),
                window,
                cx,
            )
        });
    })
}
