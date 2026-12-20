//! Descriptive history comes from confirmed service revisions, never reconstructed from inputs.
use super::{style::*, workspace::WorkspaceStore};
use crate::{backend::Connection, ui_state::Route};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        menu::{DropdownMenu, PopupMenuItem},
        *,
    },
    *,
};

#[derive(Clone)]
pub(super) struct Target {
    connection: Connection,
    generation: u64,
    epoch: u64,
    route: Route,
    group: Option<taypeer_core::GroupId>,
}
impl Target {
    pub(super) fn capture(
        store: &WorkspaceStore,
        group: Option<taypeer_core::GroupId>,
    ) -> Option<Self> {
        let connection = store.connection()?.clone();
        let target = Self {
            generation: connection.control.status().generation,
            connection,
            epoch: store.secret_epoch(),
            route: store.route(),
            group,
        };
        target.is_current(store).then_some(target)
    }
    pub(super) fn connection(&self) -> &Connection {
        &self.connection
    }
    pub(super) fn is_current(&self, store: &WorkspaceStore) -> bool {
        self.connection.control.is_open()
            && store.state().is_unlocked()
            && store.selected_database() == Some(&self.connection.database)
            && store.secret_epoch() == self.epoch
            && store.route() == self.route
            && store.connection().is_some_and(|connection| {
                connection.control.is_open()
                    && connection.control.status().generation == self.generation
            })
            && match &self.group {
                Some(group) => store.state().group.as_ref() == Some(group),
                None => self.route == Route::Settings,
            }
    }
    fn can_purge(&self, store: &WorkspaceStore, cx: &App) -> bool {
        self.is_current(store) && store.writable(cx)
    }
}

pub(super) struct Row {
    pub id: taypeer_core::RevisionId,
    pub saved: i64,
    pub name: String,
    pub description: Option<String>,
}
fn version_row(row: &Row, cx: &App) -> impl IntoElement {
    let description = row.description.clone().unwrap_or_default();
    super::history::version(
        SharedString::from(format!("metadata-history-version-{}", row.id.as_str())),
        row.saved,
        v_flex()
            .gap_1()
            .child(
                div()
                    .id(SharedString::from(format!(
                        "metadata-history-name-{}",
                        row.id.as_str()
                    )))
                    .test_support()
                    .aria_label(row.name.clone())
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .id(SharedString::from(format!(
                        "metadata-history-description-{}",
                        row.id.as_str()
                    )))
                    .test_support()
                    .aria_label(description.clone())
                    .text_size(rems(13. / 16.))
                    .child(description),
            ),
        false,
        false,
        cx,
    )
}
pub(super) fn show(
    store: WeakEntity<WorkspaceStore>,
    target: Target,
    rows: Vec<Row>,
    window: &mut Window,
    cx: &mut App,
) {
    let revisions: Vec<_> = rows.iter().map(|row| row.id.clone()).collect();
    let rows = std::rc::Rc::new(rows);
    open_modal(window, cx, move |dialog, window, cx| {
        let current = store
            .read_with(cx, |store, _| target.is_current(store))
            .unwrap_or(false);
        let writable = store
            .read_with(cx, |store, cx| target.can_purge(store, cx))
            .unwrap_or(false);
        let clear_store = store.clone();
        let clear_target = target.clone();
        let revisions = revisions.clone();
        dialog
            .title(tr(if target.group.is_some() {
                "ui.group_history"
            } else {
                "ui.database_history"
            }))
            .width(window.rem_size() * 38.75)
            .child(
                v_flex()
                    .child(super::history::column_header(cx))
                    .when(current, |view| {
                        view.children(rows.iter().rev().map(|row| version_row(row, cx)))
                    }),
            )
            .footer(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        icon_button("metadata-history-menu", "ellipsis", "ui.entry_actions")
                            .disabled(!writable || revisions.is_empty())
                            .dropdown_menu(move |menu, _, cx| {
                                let store = clear_store.clone();
                                let target = clear_target.clone();
                                let revisions = revisions.clone();
                                let writable = store
                                    .read_with(cx, |store, cx| target.can_purge(store, cx))
                                    .unwrap_or(false);
                                menu.item(
                                    PopupMenuItem::new(tr("ui.clear_history"))
                                        .disabled(!writable || revisions.is_empty())
                                        .on_click(move |_, window, cx| {
                                            confirm_purge(
                                                store.clone(),
                                                target.clone(),
                                                revisions.clone(),
                                                window,
                                                cx,
                                            )
                                        }),
                                )
                            }),
                    )
                    .child(
                        default_button("close-history")
                            .label(tr("back"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
}
fn confirm_purge(
    store: WeakEntity<WorkspaceStore>,
    target: Target,
    revisions: Vec<taypeer_core::RevisionId>,
    window: &mut Window,
    cx: &mut App,
) {
    if !store
        .read_with(cx, |store, cx| target.can_purge(store, cx))
        .unwrap_or(false)
    {
        return;
    }
    let Ok(operation) = taypeer_services::new_operation_id() else {
        return;
    };
    super::forms::text_form(
        "ui.clear_history",
        Vec::new(),
        Box::new(move |_, _, cx| {
            if !store
                .read_with(cx, |store, cx| target.can_purge(store, cx))
                .unwrap_or(false)
            {
                return Err(taypeer_ui::FormError::Runtime(
                    taypeer_runtime::RuntimeError::Closed,
                ));
            }
            let store = store.clone();
            let target = target.clone();
            let revisions = revisions.clone();
            let operation = operation.clone();
            Ok(Some(Box::new(move |done, window, cx| {
                let Some(store) = store.upgrade() else {
                    done(Err(taypeer_ui::FormError::MissingObject), window, cx);
                    return;
                };
                store.update(cx, |store, cx| {
                    if !target.can_purge(store, cx) {
                        done(
                            Err(taypeer_ui::FormError::Runtime(
                                taypeer_runtime::RuntimeError::Closed,
                            )),
                            window,
                            cx,
                        );
                        return;
                    }
                    let command = if let Some(group) = target.group.clone() {
                        taypeer_runtime::Command::PurgeGroupHistory {
                            group,
                            revisions,
                            operation,
                        }
                    } else {
                        taypeer_runtime::Command::PurgeDatabaseHistory {
                            revisions,
                            operation,
                        }
                    };
                    store.watch(
                        target.connection.command::<()>(command),
                        move |store, result, window, cx| {
                            if !target.is_current(store) {
                                done(
                                    Err(taypeer_ui::FormError::Runtime(
                                        taypeer_runtime::RuntimeError::Closed,
                                    )),
                                    window,
                                    cx,
                                );
                                return;
                            }
                            store.refresh(cx);
                            if result.is_ok() {
                                window.close_all_dialogs(cx);
                            }
                            done(result.map_err(taypeer_ui::FormError::Runtime), window, cx);
                        },
                    );
                });
            })))
        }),
        window,
        cx,
    );
}
