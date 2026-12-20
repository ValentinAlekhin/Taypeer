//! Window navigation and acceptance of generation-scoped background results.
mod editing;
mod entry_actions;
mod lifecycle;
mod password_rotation;
mod sync;
mod trash;
use crate::{
    backend::{Backend, Connection, Query, Ticket},
    ui_state::*,
};
use gpui_kit::{
    component::{button::ButtonVariants, *},
    *,
};
use std::{collections::BTreeMap, path::PathBuf};
use taypeer_runtime::{Command, RuntimeError, session::LockReason};
type Pending =
    Box<dyn FnMut(&mut WorkspaceStore, &mut Window, &mut Context<WorkspaceStore>) -> bool>;
/// Database workflow owner; coordinates sessions, navigation, drafts, and projections.
pub struct WorkspaceStore {
    sync: Entity<taypeer_sync_ui::state::SyncState>,
    settings: Entity<taypeer_settings_ui::state::DeviceSettingsState>,
    state: NavigationState,
    catalog: Entity<CatalogStore>,
    editor: Option<Entity<EditorStore>>,
    metadata: Option<Entity<super::forms::metadata::MetadataForm>>,
    password_rotation: Option<Entity<super::forms::password_rotation::PasswordRotation>>,
    trash: Option<Entity<super::trash::TrashView>>,
    undo: Option<(
        Connection,
        taypeer_services::PreparedLifecycle,
        taypeer_core::OperationId,
    )>,
    backend: Option<std::sync::Arc<Backend>>,
    connections: BTreeMap<DatabaseId, Connection>,
    requests: BTreeMap<DatabaseId, u64>,
    reported_locks: std::collections::BTreeSet<(DatabaseId, u64)>,
    pending: Vec<Pending>,
    notice: Option<&'static str>,
    saving: bool,
    quit_requested: bool,
    settings_requested: bool,
    opening: bool,
    discard_requested: bool,
    navigation_waiting_for_save: bool,
    operation: u64,
    secret_epoch: u64,
    _catalog_subscription: Subscription,
    _feature_subscriptions: Vec<Subscription>,
}
impl WorkspaceStore {
    #[cfg(feature = "ui-test-support")]
    /// Whether database and delegated feature operations have settled for a UI scenario.
    pub fn test_idle(&self, cx: &App) -> bool {
        !self.busy()
            && !self.trash_pending(cx)
            && self.pending.is_empty()
            && !self.sync.read(cx).model().busy()
            && !self
                .editor
                .as_ref()
                .is_some_and(|e| e.read(cx).busy() || e.read(cx).saving())
            && !self
                .metadata
                .as_ref()
                .is_some_and(|form| form.read(cx).pending())
            && !self
                .password_rotation
                .as_ref()
                .is_some_and(|form| form.read(cx).pending())
    }
    #[cfg(feature = "ui-test-support")]
    /// Revocation handles for synthetic worker-lifetime assertions.
    pub fn test_controls(&self) -> Vec<taypeer_runtime::WorkerControl> {
        self.connections
            .values()
            .map(|connection| connection.control.clone())
            .collect()
    }
    #[cfg(feature = "ui-test-support")]
    /// Nonsecret workflow diagnostics for a failed synthetic scenario.
    pub fn test_status(&self, cx: &App) -> String {
        format!(
            "unlocked={}, editing={}, busy={}, writable={}, selected={}, notice={:?}",
            self.state.is_unlocked(),
            self.editor.is_some(),
            self.busy() || self.editor.as_ref().is_some_and(|e| e.read(cx).busy()),
            self.writable(cx),
            self.state.selected.is_some(),
            self.notice
        ) + &format!(
            ", sync_status={}, sync_error={:?}",
            self.sync.read(cx).model().status(),
            self.sync.read(cx).model().error()
        )
    }

    /// Compose database workflow with independently owned device and exchange services.
    pub fn new(
        backend: Option<std::sync::Arc<Backend>>,
        settings: Entity<taypeer_settings_ui::state::DeviceSettingsState>,
        sync: Entity<taypeer_sync_ui::state::SyncState>,
        notice: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let catalog = cx.new(|_| CatalogStore::default());
        let subscriptions = vec![
            cx.observe(&settings, |this, settings, cx| {
                let settings = settings.read(cx);
                let recent = settings.values().recent.clone();
                this.catalog.update(cx, |catalog, cx| {
                    for item in recent {
                        catalog.add_path(item.database, item.path);
                    }
                    cx.notify();
                });
                cx.notify();
            }),
            cx.observe(&sync, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &sync,
                window,
                |this, _, received: &taypeer_sync_ui::state::ReceivedDatabase, window, cx| {
                    this.select_path(received.0.clone(), window, cx);
                },
            ),
        ];
        let mut store = Self {
            sync,
            settings,
            state: Default::default(),
            catalog: catalog.clone(),
            editor: None,
            metadata: None,
            password_rotation: None,
            trash: None,
            undo: None,
            backend,
            connections: BTreeMap::new(),
            requests: BTreeMap::new(),
            reported_locks: Default::default(),
            pending: Vec::new(),
            notice,
            saving: false,
            quit_requested: false,
            settings_requested: false,
            opening: false,
            discard_requested: false,
            navigation_waiting_for_save: false,
            operation: 0,
            secret_epoch: 0,
            _catalog_subscription: cx.observe(&catalog, |_, _, cx| cx.notify()),
            _feature_subscriptions: subscriptions,
        };
        if let Some(backend) = &store.backend {
            let ticket = backend.catalog();
            store.pending.push(Box::new(move |store, _, cx| {
                let Some(result) = ticket.try_take() else {
                    return false;
                };
                match result {
                    Ok(copies) => store.catalog.update(cx, |catalog, cx| {
                        for copy in copies {
                            catalog.add_path(copy.database, copy.path);
                        }
                        cx.notify();
                    }),
                    Err(error) => store.notice = Some(error_key(&error)),
                }
                cx.notify();
                true
            }));
        }
        store
    }
    pub(crate) fn local<'a>(&self, cx: &'a App) -> &'a crate::local_settings::LocalSettings {
        self.settings.read(cx).values()
    }
    pub(crate) fn idle_seconds(&self, cx: &App) -> u32 {
        self.settings.read(cx).idle_seconds()
    }
    pub(crate) fn settings_busy(&self, cx: &App) -> bool {
        self.settings.read(cx).is_busy()
    }
    pub(crate) fn set_idle(&mut self, seconds: u32, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.set_idle(seconds, None, cx));
    }
    pub(crate) fn save_local(
        &mut self,
        local: crate::local_settings::LocalSettings,
        cx: &mut Context<Self>,
    ) {
        self.settings
            .update(cx, |settings, cx| settings.save(local, None, cx));
    }
    pub(crate) fn save_local_form(
        &mut self,
        local: crate::local_settings::LocalSettings,
        done: super::forms::Done,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings
            .update(cx, |settings, cx| settings.save(local, Some(done), cx));
    }
    pub(crate) fn set_idle_form(
        &mut self,
        seconds: u32,
        done: super::forms::Done,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.update(cx, |settings, cx| {
            settings.set_idle(seconds, Some(done), cx)
        });
    }
    fn remember(&mut self, db: DatabaseId, path: PathBuf, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.remember(db, path, cx));
    }
    pub(crate) fn state(&self) -> &NavigationState {
        &self.state
    }
    pub(crate) fn catalog(&self) -> &Entity<CatalogStore> {
        &self.catalog
    }
    pub(crate) fn editor(&self) -> Option<&Entity<EditorStore>> {
        self.editor.as_ref()
    }
    pub(crate) fn connection(&self) -> Option<&Connection> {
        self.state
            .database
            .as_ref()
            .and_then(|db| self.connections.get(db))
    }
    /// Current localized workflow failure or notice.
    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }
    pub(crate) fn busy(&self) -> bool {
        self.saving || self.opening || self.discard_requested
    }
    /// Monotonic revocation generation used to reject stale secret results.
    pub fn secret_epoch(&self) -> u64 {
        self.secret_epoch
    }
    pub(crate) fn writable(&self, cx: &App) -> bool {
        self.state.is_unlocked()
            && self
                .state
                .database
                .as_ref()
                .and_then(|db| self.catalog.read(cx).database(db))
                .is_some_and(|db| db.writable)
    }
    pub(crate) fn set_notice(&mut self, notice: &'static str, cx: &mut Context<Self>) {
        self.notice = Some(notice);
        cx.notify();
    }
    /// Whether navigation must resolve an unsaved database draft.
    pub fn dirty(&self, cx: &App) -> bool {
        self.password_rotation.is_some()
            || self.editor.as_ref().is_some_and(|e| e.read(cx).dirty())
            || self
                .metadata
                .as_ref()
                .is_some_and(|form| form.read(cx).dirty())
    }
    /// Record interaction against the shared session inactivity policy.
    pub fn activity(&self) {
        if let Some(backend) = &self.backend {
            backend.sessions.activity().touch();
        }
    }
    pub(crate) fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.state.query != query {
            self.state.query = query;
            self.state.bookmark = None;
            self.refresh(cx);
        }
    }
    pub(crate) fn set_scope(&mut self, scope: SearchScope, cx: &mut Context<Self>) {
        self.state.scope = scope;
        self.refresh(cx);
    }
    pub(crate) fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        self.state.sort_by(column);
        cx.notify();
    }
    pub(crate) fn toggle_column(&mut self, column: Column, cx: &mut Context<Self>) {
        if column != Column::Title {
            if let Some(i) = self.state.columns.iter().position(|c| *c == column) {
                self.state.columns.remove(i);
            } else {
                self.state.columns.push(column);
            }
        }
        cx.notify();
    }
    pub(crate) fn move_column(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.state.move_column(from, to);
        cx.notify();
    }
    pub(crate) fn reset_table_layout(&mut self, cx: &mut Context<Self>) {
        self.state.reset_table_layout();
        cx.notify();
    }
    pub(crate) fn watch<T: 'static>(
        &mut self,
        ticket: Ticket<T>,
        callback: impl FnOnce(&mut Self, Result<T, RuntimeError>, &mut Window, &mut Context<Self>)
        + 'static,
    ) {
        let mut callback = Some(callback);
        self.pending.push(Box::new(move |this, window, cx| {
            let Some(result) = ticket.try_take() else {
                return false;
            };
            if let Some(callback) = callback.take() {
                callback(this, result, window, cx);
            }
            true
        }));
    }
    fn watch_operation<T: 'static>(
        &mut self,
        ticket: Ticket<T>,
        callback: impl FnOnce(&mut Self, Result<T, RuntimeError>, &mut Window, &mut Context<Self>)
        + 'static,
    ) {
        let operation = self.operation;
        self.watch(ticket, move |store, result, window, cx| {
            if store.operation == operation {
                callback(store, result, window, cx);
            }
        });
    }
    /// Polling does not renew activity and never blocks on a worker.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        if self.trash_blocks_navigation(cx) {
            return;
        }
        if self
            .password_rotation
            .as_ref()
            .is_some_and(|form| !form.read(cx).editing())
        {
            return;
        }
        self.quit_requested = true;
        cx.notify();
    }
    /// Poll database operations and platform events, committing coherent transitions.
    pub fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_requested && !self.busy() && self.state.pending.is_none() {
            self.settings_requested = false;
            self.navigate(Destination::Settings, window, cx);
        }
        if self.quit_requested && !self.busy() && self.state.pending.is_none() {
            self.quit_requested = false;
            self.navigate(Destination::Quit, window, cx);
        }
        let events = cx
            .try_global::<taypeer_desktop_platform::Platform>()
            .map(|platform| platform.drain())
            .unwrap_or_default();
        {
            for event in events {
                if let taypeer_desktop_platform::Event::Clipboard { success, notify } = event {
                    if notify || !success {
                        use gpui_kit::component::notification::{Notification, NotificationType};
                        window.push_notification(
                            Notification::new()
                                .with_type(if success {
                                    NotificationType::Success
                                } else {
                                    NotificationType::Error
                                })
                                .message(super::style::tr(if success {
                                    "ui.copied"
                                } else {
                                    "ui.clipboard_error"
                                })),
                            cx,
                        );
                    }
                    continue;
                }
                if let taypeer_desktop_platform::Event::Suspended(reason) = event {
                    self.sync.update(cx, |sync, cx| sync.pause(cx));
                    self.clear_password_rotation(window, cx);
                    self.clear_trash(window, cx);
                    taypeer_ui::forms::clear_sensitive(window, cx);
                    self.secret_epoch += 1;
                    self.operation += 1;
                    self.opening = false;
                    window.close_all_dialogs(cx);
                    if let Some(backend) = &self.backend {
                        backend.sessions.lock_all(reason);
                    }
                    cx.notify();
                }
            }
        }
        let closed: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, c)| !c.control.is_open())
            .map(|(db, c)| (db.clone(), c.control.status()))
            .collect();
        for (db, status) in closed {
            if self.state.unlocked.contains(&db) {
                self.hide_database(&db, window, cx);
            }
            if let Some(outcome) = status.outcome
                && self.reported_locks.insert((db.clone(), status.generation))
                && (outcome.error.is_some()
                    || outcome.draft != taypeer_runtime::session::DraftDisposition::Preserved)
            {
                self.notice = Some("ui.draft_unconfirmed");
                cx.notify();
            }
        }
        let mut updated = false;
        for connection in self.connections.values() {
            updated |= connection.take_updates();
        }
        if updated {
            self.refresh(cx);
        }
        if let Some(editor) = &self.editor
            && editor.update(cx, |editor, cx| {
                let changed = editor.poll();
                if let Some(preview) = editor.take_preview() {
                    super::images::Images::install(editor.database(), preview, cx);
                }
                for result in editor.take_image_feedback() {
                    if editor.editable() {
                        super::image_feedback::show(result, window, cx);
                    }
                }
                if changed {
                    cx.notify();
                }
                changed
            })
        {
            cx.notify();
        }
        self.poll_editor_save(window, cx);
        self.poll_metadata(window, cx);
        self.poll_password_rotation(window, cx);
        self.poll_trash(window, cx);
        self.poll_discard(window, cx);
        let pending = std::mem::take(&mut self.pending);
        for mut job in pending {
            if !job(self, window, cx) {
                self.pending.push(job);
            }
        }
    }
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        let targets: Vec<_> =
            if !self.state.query.is_empty() && self.state.scope == SearchScope::AllUnlocked {
                self.state.unlocked.iter().cloned().collect()
            } else {
                self.state.database.iter().cloned().collect()
            };
        for db in targets {
            let Some(connection) = self
                .connections
                .get(&db)
                .filter(|c| c.control.is_open())
                .cloned()
            else {
                continue;
            };
            let revision = self.requests.entry(db.clone()).or_default();
            *revision += 1;
            let request = *revision;
            let query = Query::new(
                if self.state.query.is_empty() {
                    self.state.group.clone()
                } else {
                    None
                },
                self.state.query.clone(),
                if self.state.database.as_ref() == Some(&db) {
                    self.state.selected.clone()
                } else {
                    None
                },
            );
            let control = connection.control.clone();
            let generation = control.status().generation;
            self.watch(connection.query(query), move |this, result, _, cx| {
                if !control.is_open()
                    || this.requests.get(&db) != Some(&request)
                    || this
                        .connections
                        .get(&db)
                        .is_none_or(|c| c.control.status().generation != generation)
                {
                    return;
                }
                match result {
                    Ok(mut snapshot) => {
                        for preview in std::mem::take(&mut snapshot.previews) {
                            super::images::Images::install(&db, preview, cx);
                        }
                        this.catalog.update(cx, |catalog, cx| {
                            catalog.apply(&db, snapshot);
                            cx.notify();
                        });
                        if this.state.database.as_ref() == Some(&db)
                            && this.state.query.is_empty()
                            && this.editor.is_none()
                        {
                            let groups = &this
                                .catalog
                                .read(cx)
                                .database(&db)
                                .expect("applied database exists")
                                .groups;
                            if this.state.group.as_ref().is_none_or(|selected| {
                                !groups.iter().any(|group| &group.id == selected)
                            }) {
                                let selected = groups.first().map(|group| group.id.clone());
                                if this.state.group != selected {
                                    this.state.group = selected;
                                    this.state.selected = None;
                                    this.refresh(cx);
                                }
                            }
                        }
                    }
                    Err(error) => this.notice = Some(error_key(&error)),
                }
                cx.notify();
            });
        }
        cx.notify();
    }
    pub(crate) fn select_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        let ticket = crate::backend::inspect_path(path.clone());
        self.watch(ticket, move |this, result, window, cx| match result {
            Ok(id) => {
                this.catalog.update(cx, |catalog, cx| {
                    catalog.add_path(id.clone(), path.clone());
                    cx.notify();
                });
                this.remember(id.clone(), path, cx);
                this.navigate(Destination::Database(id), window, cx);
            }
            Err(error) => this.set_notice(error_key(&error), cx),
        });
        let _ = window;
    }
    pub(crate) fn open_file(
        &mut self,
        path: PathBuf,
        password: String,
        form: Option<taypeer_services::CreateDatabase>,
        done: impl FnOnce(Result<(), RuntimeError>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut password = zeroize::Zeroizing::new(password);
        if self.busy() || self.editor.is_some() {
            self.set_notice("ui.finish_editing", cx);
            done(
                Err(RuntimeError::Service(
                    taypeer_services::ServiceError::EditorAlreadyOpen,
                )),
                window,
                cx,
            );
            return;
        }
        if cx
            .try_global::<taypeer_desktop_platform::Platform>()
            .is_none_or(|p| !p.available())
        {
            self.set_notice("ui.platform_unavailable", cx);
            done(Err(RuntimeError::Closed), window, cx);
            return;
        }
        let Some(backend) = &self.backend else {
            self.set_notice("ui.operation_failed", cx);
            done(Err(RuntimeError::Closed), window, cx);
            return;
        };
        let ticket = backend.open(&path, std::mem::take(&mut *password), form);
        self.watch_opened(ticket, done, cx);
    }
    pub(crate) fn create_database(
        &mut self,
        form: taypeer_services::CreateDatabase,
        password: String,
        operation: taypeer_core::OperationId,
        done: impl FnOnce(Result<(), RuntimeError>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let password = zeroize::Zeroizing::new(password);
        let Some(backend) = &self.backend else {
            done(Err(RuntimeError::Closed), window, cx);
            return;
        };
        let ticket = backend.create_internal(form, password.to_string(), operation);
        self.watch_opened(ticket, done, cx);
    }
    fn watch_opened(
        &mut self,
        ticket: Ticket<crate::backend::Opened>,
        done: impl FnOnce(Result<(), RuntimeError>, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.opening = true;
        self.operation += 1;
        self.notice = None;
        self.watch_operation(ticket, move |this, result, window, cx| {
            this.opening = false;
            match result {
                Ok(mut opened) if opened.connection.control.is_open() => {
                    let db = opened.connection.database.clone();
                    for preview in std::mem::take(&mut opened.snapshot.previews) {
                        super::images::Images::install(&db, preview, cx);
                    }
                    this.catalog.update(cx, |catalog, cx| {
                        catalog.add_path(db.clone(), opened.path.clone());
                        catalog.apply(&db, opened.snapshot);
                        cx.notify();
                    });
                    this.remember(db.clone(), opened.path, cx);
                    this.connections.insert(db.clone(), opened.connection);
                    this.state.unlocked.insert(db.clone());
                    this.state.select_database(db, this.catalog.read(cx));
                    this.start_sync(cx);
                    this.refresh(cx);
                    this.resume_active_draft(cx);
                    done(Ok(()), window, cx);
                }
                Ok(_) => done(Err(RuntimeError::Closed), window, cx),
                Err(error) => {
                    this.notice = Some(error_key(&error));
                    done(Err(error), window, cx);
                }
            }
            cx.notify();
        });
        cx.notify();
    }
    pub(crate) fn unlock(&mut self, password: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .state
            .database
            .as_ref()
            .and_then(|db| self.catalog.read(cx).database(db))
            .map(|db| db.path.clone())
        else {
            return;
        };
        self.open_file(path, password, None, |_, _, _| {}, window, cx);
    }
    /// Resolve unsaved input before changing the selected object, screen, or application lifetime.
    pub fn navigate(
        &mut self,
        destination: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.trash_blocks_navigation(cx) {
            return;
        }
        if let Some(form) = &self.password_rotation {
            if !form.read(cx).editing() {
                return;
            }
            self.clear_password_rotation(window, cx);
            window.close_dialog(cx);
        }
        if self.busy() || self.state.pending.is_some() {
            return;
        }
        if destination != Destination::Trash {
            self.clear_trash(window, cx);
        }
        if self.editor.is_none() && self.metadata.is_none() {
            self.perform(destination, window, cx);
            return;
        }
        self.state.pending = Some(destination);
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.read(cx).saving())
            || self
                .metadata
                .as_ref()
                .is_some_and(|form| form.read(cx).saving())
        {
            self.navigation_waiting_for_save = true;
            cx.notify();
            return;
        }
        if self.dirty(cx) {
            self.confirm_navigation(window, cx);
        } else {
            self.discard_requested = true;
            self.poll_discard(window, cx);
        }
        cx.notify();
    }
    fn confirm_navigation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = cx.entity();
        super::style::open_modal(window, cx, move |dialog, window, _| {
            let save = store.clone();
            let discard = store.clone();
            let stay = store.clone();
            let cancel = store.clone();
            dialog
                .title(super::style::tr("unsaved"))
                .width(window.rem_size() * 30.)
                .overlay_closable(false)
                .close_button(false)
                .child(div().child(super::style::tr("unsaved_body")))
                .footer(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            button::Button::new("unsaved-stay")
                                .label(super::style::tr("stay"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    stay.update(cx, |store, cx| {
                                        store.state.pending = None;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            button::Button::new("unsaved-discard")
                                .label(super::style::tr("discard"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    discard.update(cx, |store, cx| {
                                        store.discard_requested = true;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            button::Button::new("unsaved-save")
                                .primary()
                                .label(super::style::tr("save"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    save.update(cx, |store, cx| store.save(cx));
                                }),
                        ),
                )
                .on_cancel(move |_, _, cx| {
                    cancel.update(cx, |store, cx| {
                        store.state.pending = None;
                        cx.notify();
                    });
                    true
                })
        });
    }
    fn continue_navigation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.metadata.is_some() || self.editor.is_some() {
            return;
        }
        if let Some(destination) = self.state.pending.take() {
            self.perform(destination, window, cx);
        }
    }
    fn poll_editor_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        match editor.update(cx, |editor, _| editor.take_save_event()) {
            Some(SaveEvent::Confirmed(outcome)) => {
                let identity = match &outcome {
                    taypeer_services::DraftSaveOutcome::Saved { identity, .. }
                    | taypeer_services::DraftSaveOutcome::Unchanged { identity, .. } => identity,
                };
                if let taypeer_services::DraftTarget::Entry(id)
                | taypeer_services::DraftTarget::NewEntry { entry: id, .. } = &identity.target
                {
                    self.state.selected = Some(id.clone());
                }
                self.notice = Some("ui.saved");
                self.refresh(cx);
                if editor.read(cx).durably_current() && editor.read(cx).error().is_none() {
                    self.discard_requested = true;
                } else if !self.discard_requested {
                    if self.navigation_waiting_for_save && self.state.pending.is_some() {
                        self.confirm_navigation(window, cx);
                    } else {
                        // A save confirms only its snapshot; newer input needs another explicit action.
                        self.state.pending = None;
                    }
                }
                self.navigation_waiting_for_save = false;
            }
            Some(SaveEvent::Failed(error)) => {
                self.notice = Some(error_key(&error));
                self.navigation_waiting_for_save = false;
                if !self.discard_requested {
                    self.state.pending = None;
                }
            }
            None => {}
        }
    }
    /// Cancel removes only the current local form after any started publication has finished.
    pub fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        if self.saving || self.opening {
            return;
        }
        self.state.pending = Some(Destination::CancelEdit);
        self.discard_requested = true;
        cx.notify();
    }
    fn poll_discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !self.discard_requested || self.saving {
            return;
        }
        let draft = if let Some(editor) = &self.editor {
            let editor = editor.read(cx);
            if editor.saving() {
                return;
            }
            Some((editor.connection().clone(), editor.draft_id().clone()))
        } else if let Some(form) = &self.metadata {
            let form = form.read(cx);
            if form.saving() {
                return;
            }
            Some((form.connection().clone(), form.draft_id().clone()))
        } else {
            None
        };
        let Some((connection, draft)) = draft else {
            self.discard_requested = false;
            return;
        };
        self.saving = true;
        let had_metadata = self.metadata.is_some();
        self.watch_operation(
            connection.command::<()>(Command::DeleteDraft(draft)),
            move |store, result, window, cx| {
                store.saving = false;
                store.discard_requested = false;
                match result {
                    Ok(()) => {
                        store.editor = None;
                        store.metadata = None;
                        if had_metadata {
                            window.close_dialog(cx);
                        }
                        store.refresh(cx);
                        store.continue_navigation(window, cx);
                    }
                    Err(error) => {
                        store.state.pending = None;
                        store.notice = Some(error_key(&error));
                    }
                }
                cx.notify();
            },
        );
    }
    fn perform(&mut self, destination: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        if self.state.route == Route::Receive && destination != Destination::Receive {
            self.sync.update(cx, |sync, cx| sync.pause(cx));
        }
        match destination {
            Destination::Trash => {
                self.open_trash(window, cx);
                return;
            }
            Destination::EntryAction { target, action } => {
                self.perform_entry_action(target, action, window, cx);
                return;
            }
            Destination::Settings => {
                self.state.route = if self.state.route == Route::Settings {
                    Route::Workspace
                } else {
                    Route::Settings
                }
            }
            Destination::Draft(id) => {
                self.resume_draft(id, cx);
                return;
            }
            Destination::Home => {
                self.state.route = if self.state.database.is_some() {
                    Route::Workspace
                } else {
                    Route::Welcome
                };
            }
            Destination::Devices => {
                self.state.route = Route::Devices;
                self.start_sync(cx);
            }
            Destination::Receive => {
                self.state.route = Route::Receive;
                self.start_sync(cx);
            }
            Destination::Database(db) => self.state.select_database(db, self.catalog.read(cx)),
            Destination::Group(group) => {
                self.state.route = Route::Workspace;
                self.state.group = Some(group);
                self.state.selected = None;
                self.state.query.clear();
                self.state.bookmark = None;
            }
            Destination::MoveEntry {
                database,
                epoch,
                entry,
            } => {
                self.open_move_entry(database, epoch, entry, window, cx);
                return;
            }
            Destination::MoveGroup {
                database,
                epoch,
                group,
                parent,
                position,
            } => {
                self.move_group(database, epoch, group, parent, position, cx);
                return;
            }
            Destination::Entry(db, id) => {
                self.state
                    .select_entry(db.clone(), id.clone(), self.catalog.read(cx));
                let draft = self.catalog.read(cx).database(&db).and_then(|db| db.drafts.iter().find(|draft| matches!(&draft.identity.target, taypeer_services::DraftTarget::Entry(entry) | taypeer_services::DraftTarget::NewEntry {entry,..} if entry == &id))).map(|draft| draft.identity.draft.clone());
                if let Some(draft) = draft {
                    self.resume_draft(draft, cx);
                }
            }
            Destination::ClearEntry => self.state.selected = None,
            Destination::GroupForm { id, parent } => {
                let store = cx.entity();
                window.defer(cx, move |window, cx| {
                    super::forms::group(store, id, parent, window, cx)
                });
                return;
            }
            Destination::CreateDatabase => {
                let store = cx.entity();
                window.defer(cx, move |window, cx| {
                    super::forms::database(store, None, window, cx)
                });
                return;
            }
            Destination::CloneGroup => {
                let store = cx.entity();
                window.defer(cx, move |window, cx| {
                    super::forms::clone_group(store, window, cx)
                });
                return;
            }
            Destination::TrashGroup => {
                let store = cx.entity();
                window.defer(cx, move |window, cx| {
                    super::forms::trash_group(store, window, cx)
                });
                return;
            }
            Destination::TrashEntry => {
                if let Some(entry) = self.state.selected.clone() {
                    self.trash_target(taypeer_services::ObjectId::Entry(entry), cx);
                }
                return;
            }
            Destination::UndoTrash => {
                self.undo(cx);
                return;
            }
            Destination::NewEntry => {
                if self.writable(cx)
                    && let Some(group) = self.state.group.clone()
                {
                    self.start_editor(Command::BeginCreate(group), cx);
                }
                return;
            }
            Destination::CloseDatabase => {
                if let Some(db) = self.state.database.clone() {
                    self.lock(window, cx);
                    if let Some(connection) = self.connections.remove(&db)
                        && let Some(backend) = &self.backend
                    {
                        self.watch(
                            backend.close(db, connection.control),
                            |store, result, _, cx| {
                                if let Err(error) = result {
                                    store.set_notice(error_key(&error), cx);
                                }
                            },
                        );
                    }
                }
                self.state.close_database(self.catalog.read(cx));
            }
            Destination::CancelEdit => {}
            Destination::SearchResults => self.state.return_to_search(),
            Destination::RestoreRevision(revision) => {
                self.confirm_history(Some(revision), window, cx);
                return;
            }
            Destination::ClearHistory => {
                self.confirm_history(None, window, cx);
                return;
            }
            Destination::Quit => {
                if let Some(backend) = &self.backend {
                    backend.sessions.lock_all(LockReason::HostExited);
                }
                cx.quit();
                return;
            }
        }
        self.refresh(cx);
    }
    fn hide_database(&mut self, db: &DatabaseId, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.state.database.as_ref() == Some(db);
        if active {
            cx.stop_active_drag(window);
        }
        self.state.lock(db);
        super::images::Images::clear(db, cx);
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.read(cx).database() == db)
        {
            if self
                .editor
                .as_ref()
                .is_some_and(|e| e.read(cx).unacknowledged())
            {
                self.notice = Some("ui.input_unconfirmed");
            }
            self.editor = None;
        }
        if self
            .metadata
            .as_ref()
            .is_some_and(|form| form.read(cx).database() == db)
        {
            self.metadata = None;
        }
        if self
            .password_rotation
            .as_ref()
            .is_some_and(|form| &form.read(cx).connection().database == db)
        {
            self.clear_password_rotation(window, cx);
        }
        self.catalog.update(cx, |catalog, cx| {
            catalog.clear(db);
            cx.notify();
        });
        if active {
            self.clear_trash(window, cx);
            taypeer_ui::forms::clear_sensitive(window, cx);
            self.secret_epoch += 1;
            self.operation += 1;
            self.saving = false;
            self.opening = false;
            self.discard_requested = false;
            self.navigation_waiting_for_save = false;
            window.close_all_dialogs(cx);
        }
        cx.notify();
    }
    /// Revoke plaintext access and clear window-owned transient surfaces.
    pub fn lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opening
            && let Some(backend) = &self.backend
        {
            // The opening worker may not have supplied its database ID yet.
            backend.sessions.lock_all(LockReason::Manual);
        }
        if let Some(db) = self.state.database.clone() {
            if let Some(connection) = self.connections.get(&db) {
                connection.control.invalidate(LockReason::Manual);
            }
            self.hide_database(&db, window, cx);
        }
    }
    pub(crate) fn select_tab(&mut self, tab: EntryTab, cx: &mut Context<Self>) {
        self.state.tab = tab;
        cx.notify();
    }
    /// Toggle settings while retaining the database workflow.
    pub fn settings(&mut self, cx: &mut Context<Self>) {
        self.settings_requested = true;
        cx.notify();
    }
    pub(crate) fn load_revision(&mut self, revision: RevisionId, _cx: &mut Context<Self>) {
        let (Some(connection), Some(entry)) =
            (self.connection().cloned(), self.state.selected.clone())
        else {
            return;
        };
        let db = connection.database.clone();
        let preview_db = db.clone();
        self.watch(
            connection.command::<Option<taypeer_services::IconPreview>>(Command::IconPreview(
                taypeer_services::BinaryTarget::Revision {
                    entry: entry.clone(),
                    revision: revision.clone(),
                },
            )),
            move |_, result, _, cx| {
                if let Ok(Some(preview)) = result {
                    super::images::Images::install(&preview_db, preview, cx);
                    cx.notify();
                }
            },
        );
        self.watch(
            connection.command(Command::Revision {
                entry: entry.clone(),
                revision: revision.clone(),
            }),
            move |this, result, _, cx| {
                match result {
                    Ok(view) => this.catalog.update(cx, |catalog, cx| {
                        catalog.set_revision(&db, &entry, &revision, view);
                        cx.notify();
                    }),
                    Err(error) => this.notice = Some(error_key(&error)),
                }
                cx.notify();
            },
        );
    }
    fn confirm_history(
        &self,
        revision: Option<RevisionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.writable(cx) {
            return;
        }
        let (Some(connection), Some(db), Some(entry)) = (
            self.connection().cloned(),
            self.state.database.as_ref(),
            self.state.selected.as_ref(),
        ) else {
            return;
        };
        let Some(view) = self.catalog.read(cx).entry(db, entry) else {
            return;
        };
        let group = view.group.clone();
        let revisions: std::collections::BTreeSet<_> =
            view.revisions.iter().map(|r| r.sequence.clone()).collect();
        let entry = entry.clone();
        let store = cx.entity().downgrade();
        let Ok(operation) = taypeer_services::new_operation_id() else {
            return;
        };
        super::forms::text_form(
            if revision.is_some() {
                "ui.restore_revision"
            } else {
                "ui.clear_history"
            },
            Vec::new(),
            Box::new(move |_, _, _| {
                let command = if let Some(revision) = revision.clone() {
                    Command::RestoreRevision {
                        entry: entry.clone(),
                        revision,
                        group: group.clone(),
                        operation: operation.clone(),
                    }
                } else {
                    Command::PurgeHistory {
                        entry: entry.clone(),
                        revisions: revisions.clone(),
                        operation: operation.clone(),
                    }
                };
                let ticket = connection.command::<serde_json::Value>(command);
                let store = store.clone();
                Ok(Some(Box::new(move |done, window, cx| {
                    if let Some(store) = store.upgrade() {
                        store.update(cx, |store, _| {
                            store.watch(ticket, move |store, result, window, cx| {
                                let result = result.map(|_| ()).map_err(|_| FormError::Backend);
                                if result.is_ok() {
                                    store.refresh(cx);
                                }
                                done(result, window, cx);
                            })
                        });
                    } else {
                        done(Err(FormError::MissingObject), window, cx);
                    }
                })))
            }),
            window,
            cx,
        );
    }
}
pub(super) use crate::backend::error_key;

impl taypeer_settings_ui::host::SettingsHost for WorkspaceStore {
    fn local<'a>(&self, cx: &'a App) -> &'a crate::local_settings::LocalSettings {
        WorkspaceStore::local(self, cx)
    }
    fn idle_seconds(&self, cx: &App) -> u32 {
        WorkspaceStore::idle_seconds(self, cx)
    }
    fn settings_busy(&self, cx: &App) -> bool {
        WorkspaceStore::settings_busy(self, cx)
    }
    fn set_idle(&mut self, seconds: u32, cx: &mut Context<Self>) {
        WorkspaceStore::set_idle(self, seconds, cx)
    }
    fn save_local(
        &mut self,
        settings: crate::local_settings::LocalSettings,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::save_local(self, settings, cx)
    }
    fn save_local_form(
        &mut self,
        settings: crate::local_settings::LocalSettings,
        done: super::forms::Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::save_local_form(self, settings, done, window, cx)
    }
    fn set_idle_form(
        &mut self,
        seconds: u32,
        done: super::forms::Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::set_idle_form(self, seconds, done, window, cx)
    }
    fn set_relay(
        &mut self,
        relay: crate::local_settings::RelayPreference,
        done: Option<super::forms::Done>,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::set_relay(self, relay, done, cx)
    }
    fn settings(&mut self, cx: &mut Context<Self>) {
        WorkspaceStore::settings(self, cx)
    }
    fn exchange_busy(&self, cx: &App) -> bool {
        self.sync.read(cx).model().busy()
    }
}
impl taypeer_sync_ui::host::SyncHost for WorkspaceStore {
    fn sync<'a>(&self, cx: &'a App) -> &'a SyncStore {
        WorkspaceStore::sync(self, cx)
    }
    fn secret_epoch(&self) -> u64 {
        WorkspaceStore::secret_epoch(self)
    }
    fn writable(&self, cx: &App) -> bool {
        WorkspaceStore::writable(self, cx)
    }
    fn application_status(&self) -> Option<crate::backend::ApplicationStatus> {
        WorkspaceStore::application_status(self)
    }
    fn sync_now(&mut self, peer: Option<taypeer_trust::DeviceId>, cx: &mut Context<Self>) {
        WorkspaceStore::sync_now(self, peer, cx)
    }
    fn share_database(&mut self, cx: &mut Context<Self>) {
        WorkspaceStore::share_database(self, cx)
    }
    fn invitation_action(
        &mut self,
        request: taypeer_trust::Digest,
        action: InvitationAction,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::invitation_action(self, request, action, cx)
    }
    fn pause_sync_task(&mut self, cx: &mut Context<Self>) {
        WorkspaceStore::pause_sync_task(self, cx)
    }
    fn join_database(
        &mut self,
        code: taypeer_runtime::InvitationCode,
        password: String,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::join_database(self, code, password, cx)
    }
    fn resume_join(
        &mut self,
        request: taypeer_trust::Digest,
        password: String,
        cx: &mut Context<Self>,
    ) {
        WorkspaceStore::resume_join(self, request, password, cx)
    }
    fn set_notice(&mut self, notice: &'static str, cx: &mut Context<Self>) {
        WorkspaceStore::set_notice(self, notice, cx)
    }
    fn selected_database(&self) -> Option<&DatabaseId> {
        self.state.database.as_ref()
    }
    fn is_unlocked(&self) -> bool {
        self.state.is_unlocked()
    }
    fn is_receiving(&self) -> bool {
        self.state.route == Route::Receive
    }
    fn device_name<'a>(&self, cx: &'a App) -> &'a str {
        &self.local(cx).device_name
    }
    fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Destination::Home, window, cx);
    }
}

impl WorkspaceStore {
    /// Current destination without exposing navigation internals.
    pub fn route(&self) -> Route {
        self.state.route
    }
    /// Whether the current database is unlocked.
    pub fn is_unlocked(&self) -> bool {
        self.state.is_unlocked()
    }
    /// Stable ID of the selected database, even when locked.
    pub fn selected_database(&self) -> Option<&DatabaseId> {
        self.state.database.as_ref()
    }
    /// Whether the window owns an active entry draft.
    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }
    pub(in crate::ui) fn has_metadata_form(&self) -> bool {
        self.metadata.is_some()
    }
    /// Whether the window owns a retained group/database form ready for an explicit save action.
    pub fn is_metadata_editing(&self) -> bool {
        self.metadata.is_some() && self.state.pending.is_none()
    }
    /// Whether the selected entry or draft needs an inspector.
    pub fn has_inspector(&self) -> bool {
        self.is_unlocked() && (self.state.selected.is_some() || self.is_editing())
    }

    /// Last observed size of the selected working file.
    pub fn file_bytes(&self, cx: &App) -> u64 {
        self.state
            .database
            .as_ref()
            .and_then(|id| self.catalog.read(cx).database(id))
            .and_then(|db| db.usage.as_ref())
            .map_or(0, |usage| usage.file_bytes)
    }
}
