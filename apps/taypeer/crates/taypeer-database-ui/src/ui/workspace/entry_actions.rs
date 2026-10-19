//! Stable row targets for menu commands and entry placement gestures.
use super::super::entry_actions::CopyOrigin;
use super::*;

impl WorkspaceStore {
    pub(in crate::ui) fn entry_target(
        &self,
        database: &DatabaseId,
        entry: &EntryId,
        cx: &App,
    ) -> Option<EntryTarget> {
        let connection = self.connections.get(database)?;
        let target = EntryTarget {
            database: database.clone(),
            entry: entry.clone(),
            epoch: self.secret_epoch,
            generation: connection.control.status().generation,
        };
        self.entry_target_current(&target, cx).then_some(target)
    }

    pub(in crate::ui) fn entry_target_current(&self, target: &EntryTarget, cx: &App) -> bool {
        self.state.route == Route::Workspace
            && self.secret_epoch == target.epoch
            && self.state.unlocked.contains(&target.database)
            && self
                .connections
                .get(&target.database)
                .is_some_and(|connection| {
                    connection.control.is_open()
                        && connection.control.status().generation == target.generation
                })
            && self
                .catalog
                .read(cx)
                .entry(&target.database, &target.entry)
                .is_some()
    }

    pub(in crate::ui) fn entry_target_writable(&self, target: &EntryTarget, cx: &App) -> bool {
        self.entry_target_current(target, cx)
            && self
                .catalog
                .read(cx)
                .database(&target.database)
                .is_some_and(|database| database.writable)
    }

    pub(in crate::ui) fn request_entry_action(
        &mut self,
        target: EntryTarget,
        action: EntryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.entry_target_writable(&target, cx) || self.busy() {
            return;
        }
        self.navigate(Destination::EntryAction { target, action }, window, cx);
    }

    pub(super) fn perform_entry_action(
        &mut self,
        target: EntryTarget,
        action: EntryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.entry_target_writable(&target, cx) || self.busy() {
            return;
        }
        if let EntryAction::MoveTo(group) = &action {
            let catalog = self.catalog.read(cx);
            let Some(database) = catalog.database(&target.database) else {
                return;
            };
            if !database
                .groups
                .iter()
                .any(|candidate| &candidate.id == group)
                || catalog
                    .entry(&target.database, &target.entry)
                    .is_none_or(|entry| &entry.group == group)
            {
                return;
            }
        }
        self.state.select_entry(
            target.database.clone(),
            target.entry.clone(),
            self.catalog.read(cx),
        );
        match action {
            EntryAction::Edit => self.begin_edit(cx),
            EntryAction::Move => {
                self.open_move_entry(target.database, target.epoch, target.entry, window, cx)
            }
            EntryAction::Trash => {
                self.trash_target(taypeer_services::ObjectId::Entry(target.entry), cx)
            }
            EntryAction::MoveTo(group) => self.open_move_entry_to(
                target.database,
                target.epoch,
                target.entry,
                group,
                window,
                cx,
            ),
        }
        cx.notify();
    }

    pub(in crate::ui) fn copy_entry_username(
        &mut self,
        target: &EntryTarget,
        origin: &CopyOrigin,
        cx: &mut Context<Self>,
    ) {
        if !origin.is_current(self) || !self.entry_target_current(target, cx) || self.busy() {
            return;
        }
        let value = self
            .catalog
            .read(cx)
            .entry(&target.database, &target.entry)
            .map(|entry| entry.content.username.clone());
        if let Some(value) = value {
            super::super::clipboard::copy(value, false, cx);
        }
    }

    pub(in crate::ui) fn copy_entry_password(
        &mut self,
        target: &EntryTarget,
        origin: &CopyOrigin,
        cx: &mut Context<Self>,
    ) {
        if !origin.is_current(self) || !self.entry_target_current(target, cx) || self.busy() {
            return;
        }
        let Some(connection) = self.connections.get(&target.database).cloned() else {
            return;
        };
        let target = target.clone();
        let origin = origin.clone();
        self.watch(
            connection.command::<zeroize::Zeroizing<String>>(Command::RevealPassword(
                target.entry.clone(),
            )),
            move |store, result, _, cx| {
                if !origin.is_current(store)
                    || !store.entry_target_current(&target, cx)
                    || !connection.control.is_open()
                {
                    return;
                }
                match result {
                    Ok(value) => super::super::clipboard::copy(value.to_string(), true, cx),
                    Err(error) => store.set_notice(error_key(&error), cx),
                }
            },
        );
    }
}
