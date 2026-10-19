//! Entry/metadata editor lifetime and acceptance of generation-scoped replies.
use super::*;
impl WorkspaceStore {
    fn entry_move_is_current(
        &self,
        connection: &Connection,
        epoch: u64,
        entry: &EntryId,
        cx: &App,
    ) -> bool {
        connection.control.is_open()
            && self.secret_epoch == epoch
            && self.state.route == Route::Workspace
            && self.state.database.as_ref() == Some(&connection.database)
            && self.state.selected.as_ref() == Some(entry)
            && self.connection().is_some_and(|current| {
                current.control.status().generation == connection.control.status().generation
            })
            && self.writable(cx)
    }

    pub(super) fn open_move_entry(
        &mut self,
        database: DatabaseId,
        epoch: u64,
        entry: EntryId,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_entry_move(database, epoch, entry, None, cx);
    }

    pub(super) fn open_move_entry_to(
        &mut self,
        database: DatabaseId,
        epoch: u64,
        entry: EntryId,
        group: GroupId,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_entry_move(database, epoch, entry, Some(group), cx);
    }

    fn prepare_entry_move(
        &mut self,
        database: DatabaseId,
        epoch: u64,
        entry: EntryId,
        destination: Option<GroupId>,
        cx: &mut Context<Self>,
    ) {
        let Some(connection) = self.connection().cloned() else {
            return;
        };
        if connection.database != database
            || !self.entry_move_is_current(&connection, epoch, &entry, cx)
        {
            return;
        }
        self.saving = true;
        self.operation += 1;
        self.watch_operation(
            connection.command::<Vec<taypeer_services::GroupInfo>>(Command::GroupInfo),
            move |store, result, window, cx| {
                store.saving = false;
                if !store.entry_move_is_current(&connection, epoch, &entry, cx) {
                    return;
                }
                match result {
                    Ok(groups) => {
                        if destination.as_ref().is_some_and(|destination| {
                            !groups.iter().any(|group| &group.group.id == destination)
                        }) {
                            store.set_notice("ui.operation_failed", cx);
                            return;
                        }
                        let caption = {
                            let catalog = store.catalog.read(cx);
                            let Some(database) = catalog.database(&connection.database) else {
                                return;
                            };
                            let Some(value) = catalog.entry(&connection.database, &entry) else {
                                return;
                            };
                            format!(
                                "{} · {} / {}",
                                value.content.title,
                                database.name,
                                catalog.group_path(&connection.database, Some(&value.group))
                            )
                        };
                        super::super::forms::move_entry(
                            cx.entity(),
                            super::super::forms::EntryMoveSource {
                                connection,
                                epoch,
                                entry,
                                caption,
                            },
                            groups,
                            destination,
                            window,
                            cx,
                        );
                    }
                    Err(error) => store.set_notice(error_key(&error), cx),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub(in crate::ui) fn move_entry_to(
        &mut self,
        connection: Connection,
        epoch: u64,
        request: super::super::forms::EntryMove,
        done: super::super::forms::Done,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let super::super::forms::EntryMove {
            entry,
            group,
            operation,
        } = request;
        if !self.entry_move_is_current(&connection, epoch, &entry, cx) {
            done(Err(FormError::Runtime(RuntimeError::Closed)), window, cx);
            return;
        }
        self.saving = true;
        self.watch_operation(
            connection.command::<Vec<taypeer_services::ObjectId>>(Command::MoveEntry {
                entry: entry.clone(),
                group: group.clone(),
                review: None,
                operation,
            }),
            move |store, result, window, cx| {
                store.saving = false;
                if !store.entry_move_is_current(&connection, epoch, &entry, cx) {
                    done(Err(FormError::Runtime(RuntimeError::Closed)), window, cx);
                    return;
                }
                match result {
                    Ok(_) => {
                        store.state.route = Route::Workspace;
                        store.state.group = Some(group);
                        store.state.selected = Some(entry);
                        store.state.query.clear();
                        store.state.bookmark = None;
                        store.refresh(cx);
                        done(Ok(()), window, cx);
                    }
                    Err(error) => done(Err(FormError::Runtime(error)), window, cx),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub(super) fn start_editor(&mut self, command: Command, cx: &mut Context<Self>) {
        let preserve_tab = matches!(&command, Command::BeginEdit(_));
        let Some(connection) = self.connection().cloned() else {
            return;
        };
        let view_connection = connection.clone();
        self.saving = true;
        self.operation += 1;
        self.watch_operation(
            connection.command::<serde_json::Value>(command),
            move |this, result, _, cx| {
                if let Err(error) = result {
                    this.saving = false;
                    this.set_notice(error_key(&error), cx);
                    return;
                }
                let connection = view_connection.clone();
                this.watch_operation(
                    connection.command::<taypeer_services::EditorView>(Command::EditorView),
                    move |this, result, _, cx| {
                        this.saving = false;
                        match result {
                            Ok(view) => {
                                this.state.group = Some(view.group.clone());
                                this.state.selected = view.entry.clone();
                                this.editor =
                                    Some(cx.new(|_| EditorStore::from_view(connection, view)));
                                if !preserve_tab {
                                    this.state.tab = EntryTab::Overview;
                                }
                            }
                            Err(error) => this.notice = Some(error_key(&error)),
                        }
                        cx.notify();
                    },
                );
            },
        );
        cx.notify();
    }
    pub(in crate::ui) fn open_metadata(&mut self, command: Command, cx: &mut Context<Self>) {
        let Some(connection) = self.connection().cloned().filter(|_| self.writable(cx)) else {
            return;
        };
        let ticket = connection.command::<taypeer_services::MetadataDraftView>(command);
        self.saving = true;
        self.operation += 1;
        self.watch_operation(ticket, move |store, result, window, cx| {
            store.saving = false;
            match result {
                Ok(view) => {
                    store.metadata = Some(super::super::forms::metadata::show(
                        connection, view, window, cx,
                    ))
                }
                Err(error) => store.set_notice(error_key(&error), cx),
            }
            cx.notify();
        });
    }
    pub(super) fn poll_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.metadata.clone() else {
            return;
        };
        form.update(cx, |form, cx| {
            if form.poll(window, cx) {
                cx.notify();
            }
        });
        if form.update(cx, |form, _| form.take_confirmed()) {
            self.refresh(cx);
            if form.read(cx).closing() && form.read(cx).settled() {
                if let taypeer_services::DraftTarget::Group(group) = form.read(cx).target() {
                    self.state.group = Some(group.clone());
                }
                self.discard_requested = true;
            } else {
                form.update(cx, |form, _| form.stay());
                if self.navigation_waiting_for_save
                    && self.state.pending.is_some()
                    && !self.discard_requested
                {
                    self.confirm_navigation(window, cx);
                } else if !self.discard_requested {
                    self.state.pending = None;
                }
            }
            self.navigation_waiting_for_save = false;
        }
        if form.update(cx, |form, _| form.take_failed()) && !self.discard_requested {
            self.state.pending = None;
            self.navigation_waiting_for_save = false;
        }
        if form.update(cx, |form, _| form.take_discard()) {
            self.cancel_edit(cx);
        } else if form.update(cx, |form, _| form.take_leave()) {
            self.navigate(Destination::CancelEdit, window, cx);
        }
    }
    pub(super) fn resume_active_draft(&mut self, _cx: &mut Context<Self>) {
        let Some(connection) = self.connection().cloned() else {
            return;
        };
        self.watch(
            connection.command::<Option<taypeer_services::DraftIdentity>>(Command::ActiveDraft),
            |store, result, _, cx| {
                if let Ok(Some(draft)) = result {
                    store.resume_draft(draft.draft, cx);
                }
            },
        );
    }
    pub(super) fn resume_draft(&mut self, draft: taypeer_core::DraftId, _cx: &mut Context<Self>) {
        let Some(connection) = self.connection().cloned() else {
            return;
        };
        self.saving = true;
        self.operation += 1;
        self.watch_operation(
            connection.command::<taypeer_services::DraftIdentity>(Command::ResumeDraft(draft)),
            move |store, result, _, cx| {
                store.saving = false;
                match result {
                    Ok(identity)
                        if matches!(
                            identity.target,
                            taypeer_services::DraftTarget::Entry(_)
                                | taypeer_services::DraftTarget::NewEntry { .. }
                        ) =>
                    {
                        store.start_editor(Command::ResumeDraft(identity.draft), cx)
                    }
                    Ok(identity) => store.open_metadata(Command::MetadataDraft(identity.draft), cx),
                    Err(error) => store.set_notice(error_key(&error), cx),
                }
            },
        );
    }
    pub(in crate::ui) fn metadata_history(
        &mut self,
        group: Option<GroupId>,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = super::super::metadata_history::Target::capture(self, group.clone())
        else {
            return;
        };
        let connection = target.connection().clone();
        let store = cx.entity().downgrade();
        if let Some(group) = group {
            self.watch(
                connection.command::<Vec<taypeer_core::SavedGroupRevision>>(Command::GroupHistory(
                    group.clone(),
                )),
                move |this, result, window, cx| {
                    if !target.is_current(this) {
                        return;
                    }
                    match result {
                        Ok(rows) => super::super::metadata_history::show(
                            store,
                            target,
                            rows.into_iter()
                                .map(|revision| super::super::metadata_history::Row {
                                    id: revision.id,
                                    saved: revision.saved_at,
                                    name: revision.snapshot.group.name,
                                    description: revision.snapshot.description,
                                })
                                .collect(),
                            window,
                            cx,
                        ),
                        Err(error) => this.set_notice(error_key(&error), cx),
                    }
                },
            );
        } else {
            self.watch(
                connection
                    .command::<Vec<taypeer_core::SavedDatabaseRevision>>(Command::DatabaseHistory),
                move |this, result, window, cx| {
                    if !target.is_current(this) {
                        return;
                    }
                    match result {
                        Ok(rows) => super::super::metadata_history::show(
                            store,
                            target,
                            rows.into_iter()
                                .map(|revision| super::super::metadata_history::Row {
                                    id: revision.id,
                                    saved: revision.saved_at,
                                    name: revision.snapshot.name,
                                    description: revision.snapshot.description,
                                })
                                .collect(),
                            window,
                            cx,
                        ),
                        Err(error) => this.set_notice(error_key(&error), cx),
                    }
                },
            );
        }
    }
    /// Begin editing the selected entry when the session permits it.
    pub fn begin_edit(&mut self, cx: &mut Context<Self>) {
        if !self.writable(cx) || self.editor.is_some() || self.busy() {
            return;
        }
        if let Some(id) = self.state.selected.clone() {
            self.start_editor(Command::BeginEdit(id), cx);
        }
    }
    /// Save exactly the current queued input; close only after durable confirmation without new input.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving || self.opening || self.discard_requested {
            return;
        }
        if let Some(form) = &self.metadata {
            form.update(cx, |form, cx| {
                form.request_save(cx);
                cx.notify();
            });
            if !form.read(cx).closing() {
                self.state.pending = None;
            }
        } else if let Some(editor) = &self.editor
            && !editor.update(cx, |editor, cx| {
                let started = editor.start_snapshot();
                if started {
                    cx.notify();
                }
                started
            })
            && !editor.read(cx).saving()
        {
            self.state.pending = None;
        }
        cx.notify();
    }
}
