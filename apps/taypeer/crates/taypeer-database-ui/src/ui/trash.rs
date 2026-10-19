//! Retained trash screen, exact lifecycle review and durable batch progress.
mod operations;
use super::{style::*, workspace::WorkspaceStore};
use crate::{
    backend::{Connection, Ticket},
    ui_state::Route,
};
use gpui_kit::{
    component::{
        button::*,
        form::{Field, Form},
        select::{Select, SelectEvent, SelectItem, SelectState},
        table::{Column, DataTable, TableDelegate, TableEvent, TableState},
        *,
    },
    prelude::FluentBuilder,
    *,
};
use operations::{Batch, Destination, Row, Snapshot};
use taypeer_services::{LifecycleAction, ObjectAddress, ObjectId};

impl SelectItem for Destination {
    type Value = Option<taypeer_core::GroupRef>;
    fn title(&self) -> SharedString {
        self.label.clone().into()
    }
    fn value(&self) -> &Self::Value {
        &self.group
    }
}
fn row_id(address: &ObjectAddress) -> String {
    format!(
        "{}-{}-{}",
        match address.object {
            ObjectId::Group(_) => "group",
            ObjectId::Entry(_) => "entry",
        },
        address.object.as_str(),
        address.generation.as_str()
    )
}
struct Rows(Vec<Row>);
impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        4
    }
    fn rows_count(&self, _: &App) -> usize {
        self.0.len()
    }
    fn column(&self, index: usize, cx: &App) -> Column {
        let (key, width) = [
            ("name", 18.),
            ("ui.original_group", 18.),
            ("ui.deleted", 10.),
            ("ui.object_state", 14.),
        ][index];
        Column::new(key, tr(key)).width(cx.theme().font_size * width)
    }
    fn render_tr(
        &mut self,
        index: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        div().id(SharedString::from(format!(
            "trash-row-{}",
            row_id(&self.0[index].address)
        )))
    }
    fn render_td(
        &mut self,
        index: usize,
        column: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let row = &self.0[index];
        let value = match column {
            0 => row.name.clone(),
            1 => row.parent.clone(),
            // The current runtime has no deletion timestamp; modification is not deletion.
            2 => "—".into(),
            _ => tr(if row.conflicted {
                "ui.trash_alternatives"
            } else if matches!(row.address.object, ObjectId::Group(_)) {
                "ui.trash_group"
            } else {
                "ui.trash_entry"
            })
            .to_string(),
        };
        div()
            .id(SharedString::from(format!(
                "trash-cell-{}-{column}",
                row_id(&row.address)
            )))
            .test_support()
            .aria_label(value.clone())
            .child(value)
    }
    fn render_empty(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .id("trash-empty")
            .test_support()
            .p_6()
            .child(tr("ui.trash_empty"))
    }
}
enum Phase {
    Loading(Ticket<Snapshot>),
    Ready,
    Choosing {
        row: Row,
        select: Entity<SelectState<Vec<Destination>>>,
        _subscription: Subscription,
    },
    Preparing(Ticket<Batch>),
    Review(Batch),
    Sending {
        batch: Batch,
        ticket: Ticket<Vec<ObjectId>>,
    },
    Retry(Batch),
    Cleared,
}
#[derive(Clone)]
pub(in crate::ui) enum TrashAction {
    Select(ObjectAddress),
    Refresh,
    Restore,
    PrepareRestore,
    Purge,
    Empty,
    Confirm,
    Cancel,
    CreateGroup,
}
pub(in crate::ui) enum TrashUpdate {
    Unchanged,
    Changed,
    Committed,
}
/// Owns the masked trash projection, destination input and exact submitted lifecycle requests.
pub struct TrashView {
    store: WeakEntity<WorkspaceStore>,
    connection: Connection,
    epoch: u64,
    generation: u64,
    database_name: String,
    catalog_version: u64,
    snapshot: Option<Snapshot>,
    selected: Option<ObjectAddress>,
    table: Entity<TableState<Rows>>,
    phase: Phase,
    error: Option<taypeer_ui::FormError>,
    subscriptions: Vec<Subscription>,
}
impl TrashView {
    pub(in crate::ui) fn new(
        store: WeakEntity<WorkspaceStore>,
        connection: Connection,
        epoch: u64,
        database_name: String,
        catalog_version: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = cx.new(|cx| {
            TableState::new(Rows(Vec::new()), window, cx)
                .row_selectable(true)
                .col_selectable(false)
        });
        let subscriptions = vec![cx.subscribe_in(
            &table,
            window,
            |this, table, event: &TableEvent, window, cx| {
                if let TableEvent::SelectRow(index) = event
                    && let Some(row) = table.read(cx).delegate().0.get(*index)
                {
                    this.dispatch(TrashAction::Select(row.address.clone()), window, cx);
                }
            },
        )];
        let generation = connection.control.status().generation;
        let phase = Phase::Loading(operations::load(&connection, database_name.clone()));
        Self {
            store,
            connection,
            epoch,
            generation,
            database_name,
            catalog_version,
            snapshot: None,
            selected: None,
            table,
            phase,
            error: None,
            subscriptions,
        }
    }
    pub(in crate::ui) fn is_current(&self, store: &WorkspaceStore) -> bool {
        store.route() == Route::Trash
            && store.is_unlocked()
            && store.selected_database() == Some(&self.connection.database)
            && store.secret_epoch() == self.epoch
            && self.connection.control.is_open()
            && store.connection().is_some_and(|current| {
                current.control.is_open() && current.control.status().generation == self.generation
            })
    }
    pub(in crate::ui) fn blocks_navigation(&self) -> bool {
        matches!(self.phase, Phase::Sending { .. } | Phase::Retry(_))
    }
    pub(in crate::ui) fn pending(&self) -> bool {
        matches!(
            self.phase,
            Phase::Loading(_) | Phase::Preparing(_) | Phase::Sending { .. }
        )
    }
    pub(in crate::ui) fn needs_reload(&self, catalog_version: u64) -> bool {
        matches!(self.phase, Phase::Ready) && self.catalog_version != catalog_version
    }
    pub(in crate::ui) fn has_dialog(&self) -> bool {
        matches!(
            self.phase,
            Phase::Choosing { .. }
                | Phase::Preparing(_)
                | Phase::Review(_)
                | Phase::Sending { .. }
                | Phase::Retry(_)
        )
    }
    fn writable(&self, cx: &App) -> bool {
        self.store
            .read_with(cx, |store, cx| self.is_current(store) && store.writable(cx))
            .unwrap_or(false)
    }
    fn current(&self, cx: &App) -> bool {
        self.store
            .read_with(cx, |store, _| self.is_current(store))
            .unwrap_or(false)
    }
    fn dispatch(&self, action: TrashAction, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let owner = cx.entity().downgrade();
        window.defer(cx, move |window, cx| {
            if let Some(owner) = owner.upgrade() {
                let _ = store.update(cx, |store, cx| {
                    store.trash_action(&owner, action, window, cx)
                });
            }
        });
    }
    fn selected_row(&self) -> Option<&Row> {
        self.snapshot
            .as_ref()?
            .rows
            .iter()
            .find(|row| Some(&row.address) == self.selected.as_ref())
    }
    fn reload(&mut self) {
        self.phase = Phase::Loading(operations::load(
            &self.connection,
            self.database_name.clone(),
        ));
        self.error = None;
    }
    fn prepare(
        &mut self,
        action: LifecycleAction,
        targets: Vec<ObjectAddress>,
        destination: Option<taypeer_core::GroupRef>,
    ) {
        self.phase = Phase::Preparing(operations::prepare(
            &self.connection,
            action,
            targets,
            destination,
        ));
        self.error = None;
    }
    /// The workspace validates the exact owner and session before each action.
    pub(in crate::ui) fn apply(
        &mut self,
        action: TrashAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            TrashAction::Select(address) if matches!(self.phase, Phase::Ready) => {
                self.selected = Some(address)
            }
            TrashAction::Refresh if matches!(self.phase, Phase::Ready) => self.reload(),
            TrashAction::Restore if matches!(self.phase, Phase::Ready) => {
                let Some(row) = self.selected_row().cloned() else {
                    return;
                };
                let mut choices = self
                    .snapshot
                    .as_ref()
                    .map(|snapshot| snapshot.destinations.clone())
                    .unwrap_or_default();
                if matches!(row.address.object, ObjectId::Group(_)) {
                    choices.insert(
                        0,
                        Destination {
                            group: None,
                            label: tr("ui.top_level").to_string(),
                        },
                    );
                }
                let index = choices
                    .iter()
                    .position(|choice| {
                        choice.group.as_ref().map(|group| &group.id) == row.parent_id.as_ref()
                    })
                    .map(IndexPath::new);
                let select = cx.new(|cx| SelectState::new(choices, index, window, cx));
                let subscription = cx
                    .subscribe(&select, |_, _, _: &SelectEvent<Vec<Destination>>, cx| {
                        cx.notify()
                    });
                self.phase = Phase::Choosing {
                    row,
                    select,
                    _subscription: subscription,
                };
                self.open_dialog(window, cx);
            }
            TrashAction::PrepareRestore => {
                let Phase::Choosing { row, select, .. } = &self.phase else {
                    return;
                };
                let Some(destination) = select.read(cx).selected_value().cloned() else {
                    return;
                };
                let address = row.address.clone();
                self.prepare(LifecycleAction::Restore, vec![address], destination);
            }
            TrashAction::Purge | TrashAction::Empty if matches!(self.phase, Phase::Ready) => {
                let targets: Vec<_> = if matches!(action, TrashAction::Empty) {
                    self.snapshot
                        .as_ref()
                        .map(|snapshot| {
                            snapshot
                                .rows
                                .iter()
                                .map(|row| row.address.clone())
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    self.selected.clone().into_iter().collect()
                };
                if targets.is_empty() {
                    return;
                }
                self.prepare(LifecycleAction::Purge, targets, None);
                self.open_dialog(window, cx);
            }
            TrashAction::Confirm => {
                let phase = std::mem::replace(&mut self.phase, Phase::Cleared);
                match phase {
                    Phase::Review(batch) | Phase::Retry(batch) => {
                        let ticket = batch.send(&self.connection);
                        self.phase = Phase::Sending { batch, ticket };
                        self.error = None;
                    }
                    other => self.phase = other,
                }
            }
            TrashAction::Cancel | TrashAction::CreateGroup
                if self.has_dialog() && !self.blocks_navigation() =>
            {
                self.phase = Phase::Ready;
                self.error = None;
                window.close_dialog(cx);
            }
            _ => return,
        }
        cx.notify();
    }
    /// Drop masked contents and all retained operations before the owning route is revoked.
    pub(in crate::ui) fn clear(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Cleared;
        self.snapshot = None;
        self.selected = None;
        self.database_name.clear();
        self.subscriptions.clear();
        self.table.update(cx, |table, cx| {
            table.delegate_mut().0.clear();
            table.clear_selection(cx);
            table.refresh(cx);
            cx.notify();
        });
        cx.notify();
    }
    pub(in crate::ui) fn poll(
        &mut self,
        catalog_version: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TrashUpdate {
        if self.needs_reload(catalog_version) {
            self.catalog_version = catalog_version;
            self.reload();
            cx.notify();
            return TrashUpdate::Changed;
        }
        if let Phase::Loading(ticket) = &self.phase {
            let Some(result) = ticket.try_take() else {
                return TrashUpdate::Unchanged;
            };
            self.phase = Phase::Ready;
            match result {
                Ok(snapshot) => {
                    if self.selected.as_ref().is_none_or(|selected| {
                        !snapshot.rows.iter().any(|row| &row.address == selected)
                    }) {
                        self.selected = snapshot.rows.first().map(|row| row.address.clone());
                    }
                    let selected = self.selected.clone();
                    self.table.update(cx, |table, cx| {
                        table.delegate_mut().0 = snapshot.rows.clone();
                        table.clear_selection(cx);
                        table.refresh(cx);
                        if let Some(index) = table
                            .delegate()
                            .0
                            .iter()
                            .position(|row| Some(&row.address) == selected.as_ref())
                        {
                            table.set_selected_row(index, cx);
                        }
                        cx.notify();
                    });
                    self.snapshot = Some(snapshot);
                }
                Err(error) => self.error = Some(taypeer_ui::FormError::Runtime(error)),
            }
        } else if let Phase::Preparing(ticket) = &self.phase {
            let Some(result) = ticket.try_take() else {
                return TrashUpdate::Unchanged;
            };
            match result {
                Ok(batch) => self.phase = Phase::Review(batch),
                Err(error) => {
                    self.phase = Phase::Ready;
                    self.error = Some(taypeer_ui::FormError::Runtime(error));
                    window.close_dialog(cx);
                }
            }
        } else if let Phase::Sending { ticket, .. } = &self.phase {
            let Some(result) = ticket.try_take() else {
                return TrashUpdate::Unchanged;
            };
            let Phase::Sending { mut batch, .. } =
                std::mem::replace(&mut self.phase, Phase::Cleared)
            else {
                return TrashUpdate::Unchanged;
            };
            match result {
                Ok(_) => {
                    batch.completed += 1;
                    if batch.completed == batch.requests.len() {
                        // Durable acknowledgement resolves the operation before a projection can fail.
                        self.reload();
                        window.close_dialog(cx);
                    } else {
                        let ticket = batch.send(&self.connection);
                        self.phase = Phase::Sending { batch, ticket };
                    }
                    cx.notify();
                    return TrashUpdate::Committed;
                }
                Err(error) => {
                    self.error = Some(taypeer_ui::FormError::Runtime(error));
                    self.phase = Phase::Retry(batch);
                }
            }
        } else {
            return TrashUpdate::Unchanged;
        }
        cx.notify();
        TrashUpdate::Changed
    }
    fn open_dialog(&self, window: &mut Window, cx: &mut Context<Self>) {
        let observed = cx.entity();
        let owner = observed.downgrade();
        let dialog = cx.new(|cx| {
            let subscription = cx.observe(&observed, |_, _, cx| cx.notify());
            TrashDialog {
                owner: owner.clone(),
                _subscription: subscription,
            }
        });
        window.open_dialog(cx, move |dialog_builder, window, cx| {
            let blocked = owner
                .read_with(cx, |owner, _| owner.blocks_navigation())
                .unwrap_or(true);
            let cancel = owner.clone();
            let submit = owner.clone();
            dialog_builder
                .title(tr("ui.trash"))
                .width(window.rem_size() * 42.5)
                .overlay_closable(false)
                .close_button(false)
                .keyboard(!blocked)
                .child(dialog.clone())
                .on_cancel(move |_, window, cx| {
                    dispatch(&cancel, TrashAction::Cancel, window, cx);
                    false
                })
                .on_ok(move |_, window, cx| {
                    if let Ok(action) = submit.read_with(cx, |owner, _| {
                        if matches!(owner.phase, Phase::Choosing { .. }) {
                            TrashAction::PrepareRestore
                        } else {
                            TrashAction::Confirm
                        }
                    }) {
                        dispatch(&submit, action, window, cx);
                    }
                    false
                })
        });
    }
}

struct TrashDialog {
    owner: WeakEntity<TrashView>,
    _subscription: Subscription,
}
fn dispatch(owner: &WeakEntity<TrashView>, action: TrashAction, window: &mut Window, cx: &mut App) {
    let _ = owner.update(cx, |owner, cx| owner.dispatch(action, window, cx));
}
impl Render for TrashDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().into_any_element();
        };
        let state = owner.read(cx);
        if !state.current(cx) {
            return div().into_any_element();
        }
        let mut body = v_flex().id("trash-review").test_support().gap_4();
        if let Phase::Choosing { row, select, .. } = &state.phase {
            body = body
                .child(
                    div()
                        .id("trash-destination-name")
                        .test_support()
                        .aria_label(row.name.clone())
                        .truncate()
                        .child(row.name.clone()),
                )
                .child(
                    Form::horizontal().child(
                        Field::new()
                            .label(tr("ui.destination_group"))
                            .child(Select::new(select).id("trash-destination")),
                    ),
                )
                .child(tr("ui.trash_destination_hint"))
                .child(
                    action_button(
                        "trash-create-group",
                        "add_group",
                        &owner,
                        TrashAction::CreateGroup,
                    )
                    .ghost(),
                );
        }
        let batch = match &state.phase {
            Phase::Review(batch) | Phase::Sending { batch, .. } | Phase::Retry(batch) => {
                Some(batch)
            }
            _ => None,
        };
        if let Some(batch) = batch {
            let counts = tr("ui.trash_review_counts")
                .replace("{groups}", &batch.groups.to_string())
                .replace("{entries}", &batch.entries.to_string());
            body = body.child(
                div()
                    .id("trash-review-counts")
                    .test_support()
                    .aria_label(counts.clone())
                    .child(counts),
            );
            if batch.action == LifecycleAction::Purge {
                body = body.child(tr("ui.trash_purge_warning"));
            }
            let progress = tr("ui.trash_progress")
                .replace("{done}", &batch.completed.to_string())
                .replace("{total}", &batch.requests.len().to_string());
            body = body.child(
                div()
                    .id("trash-progress")
                    .test_support()
                    .aria_label(progress.clone())
                    .child(progress),
            );
        }
        if matches!(state.phase, Phase::Preparing(_) | Phase::Sending { .. }) {
            body = body.child(tr("ui.working"));
        }
        if let Some(error) = state.error {
            body = body.child(
                div()
                    .id("trash-error")
                    .test_support()
                    .text_color(cx.theme().danger)
                    .child(tr(error.key())),
            );
        }
        if matches!(state.phase, Phase::Retry(_)) {
            body = body.child(tr("ui.trash_retry"));
        }
        let (action, label, available) = match &state.phase {
            Phase::Choosing { select, .. } => (
                TrashAction::PrepareRestore,
                "ui.restore_from_trash",
                select.read(cx).selected_value().is_some(),
            ),
            Phase::Review(batch) => (
                TrashAction::Confirm,
                if batch.action == LifecycleAction::Restore {
                    "ui.restore_from_trash"
                } else {
                    "ui.delete_permanently"
                },
                true,
            ),
            Phase::Retry(_) => (TrashAction::Confirm, "ui.retry", true),
            _ => (TrashAction::Confirm, "ui.confirm", false),
        };
        let confirm = action_button("trash-confirm", label, &owner, action).disabled(!available);
        let confirm = if batch.is_some_and(|batch| batch.action == LifecycleAction::Purge) {
            confirm.danger()
        } else {
            confirm.primary()
        };
        body.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    action_button("trash-cancel", "cancel", &owner, TrashAction::Cancel)
                        .disabled(state.blocks_navigation()),
                )
                .child(confirm),
        )
        .into_any_element()
    }
}
fn action_button(
    id: &'static str,
    label: &'static str,
    owner: &Entity<TrashView>,
    action: TrashAction,
) -> Button {
    let owner = owner.downgrade();
    Button::new(id)
        .label(tr(label))
        .on_click(move |_, window, cx| dispatch(&owner, action.clone(), window, cx))
}
impl Render for TrashView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.current(cx) {
            return div().into_any_element();
        }
        let owner = cx.entity();
        let ready = matches!(self.phase, Phase::Ready);
        let writable = self.writable(cx);
        let selected = self.selected_row();
        let table_size = gpui_kit::component::Size::Medium;
        let rows = self.table.read(cx).delegate().0.len();
        // The padded empty state needs more space than one ordinary table row.
        let table_height =
            table_size.table_row_height() * if rows == 0 { 4. } else { rows as f32 + 1. };
        v_flex()
            .id("trash-screen")
            .test_support()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(
                h_flex()
                    .id("trash-toolbar")
                    .test_support()
                    .h(rems(2.75))
                    .flex_shrink_0()
                    .px_6()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(tr("ui.trash")))
                    .child(
                        action_button("trash-refresh", "ui.refresh", &owner, TrashAction::Refresh)
                            .disabled(!ready),
                    )
                    .child(
                        action_button("empty-trash", "ui.empty_trash", &owner, TrashAction::Empty)
                            .danger()
                            .disabled(
                                !ready
                                    || !writable
                                    || self
                                        .snapshot
                                        .as_ref()
                                        .is_none_or(|snapshot| snapshot.rows.is_empty()),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .gap_6()
                    .child(
                        div()
                            .id("trash-table-region")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .max_h(table_height)
                            .child(
                                DataTable::new(&self.table)
                                    .with_size(table_size)
                                    .bordered(false)
                                    .stripe(false),
                            ),
                    )
                    .when_some(selected, |body, row| {
                        body.child(
                            v_flex()
                                .flex_shrink_0()
                                .gap_4()
                                .child(
                                    div()
                                        .id("trash-selection")
                                        .test_support()
                                        .aria_label(row.name.clone())
                                        .text_lg()
                                        .truncate()
                                        .child(row.name.clone()),
                                )
                                .when(matches!(row.address.object, ObjectId::Group(_)), |body| {
                                    body.child(tr("ui.trash_group_hint"))
                                })
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(
                                            action_button(
                                                "restore-trash",
                                                "ui.restore_from_trash",
                                                &owner,
                                                TrashAction::Restore,
                                            )
                                            .primary()
                                            .disabled(!ready || !writable),
                                        )
                                        .child(
                                            action_button(
                                                "purge-trash",
                                                "ui.delete_permanently",
                                                &owner,
                                                TrashAction::Purge,
                                            )
                                            .danger()
                                            .disabled(!ready || !writable),
                                        ),
                                ),
                        )
                    })
                    .when_some(self.error, |body, error| {
                        body.child(
                            div()
                                .id("trash-screen-error")
                                .test_support()
                                .text_color(cx.theme().danger)
                                .child(tr(error.key())),
                        )
                    })
                    .when(self.pending(), |body| {
                        body.child(
                            div()
                                .id("trash-working")
                                .test_support()
                                .aria_label(tr("ui.working"))
                                .child(tr("ui.working")),
                        )
                    }),
            )
            .into_any_element()
    }
}
