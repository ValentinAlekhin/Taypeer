//! Session-scoped ownership and guards for the retained password rotation.
use super::super::forms::password_rotation::{
    self, PasswordRotation, RotationAction, RotationUpdate,
};
use super::*;

impl WorkspaceStore {
    /// Open the managing device's password form without changing or normalizing any password.
    pub(in crate::ui) fn open_password_rotation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy()
            // A pending modal response must settle before this owner acquires the dialog surface.
            || !self.pending.is_empty()
            || self.state.pending.is_some()
            || self.editor.is_some()
            || self.metadata.is_some()
            || self.password_rotation.is_some()
            || window.has_active_dialog(cx)
            || !self.state.is_unlocked()
        {
            return;
        }
        let Some(connection) = self.connection().cloned().filter(|connection| {
            connection.control.is_open()
                && self
                    .catalog
                    .read(cx)
                    .database(&connection.database)
                    .is_some_and(|database| database.managing)
        }) else {
            return;
        };
        let store = cx.entity().downgrade();
        let epoch = self.secret_epoch;
        let database_name = self
            .catalog
            .read(cx)
            .database(&connection.database)
            .map(|database| database.name.clone())
            .unwrap_or_default();
        let form =
            cx.new(|cx| PasswordRotation::new(store, connection, epoch, database_name, window, cx));
        self.password_rotation = Some(form.clone());
        password_rotation::show(form, window, cx);
        cx.notify();
    }
    /// Whether a secret rotation owner still exists, including an unacknowledged attempt.
    pub fn has_password_rotation(&self) -> bool {
        self.password_rotation.is_some()
    }
    fn current_password_rotation(&self, owner: &Entity<PasswordRotation>, cx: &App) -> bool {
        if self.password_rotation.as_ref() != Some(owner) || !self.state.is_unlocked() {
            return false;
        }
        let form = owner.read(cx);
        let connection = form.connection();
        self.state.database.as_ref() == Some(&connection.database)
            && self.secret_epoch == form.epoch()
            && connection.control.is_open()
            && connection.control.status().generation == form.generation()
            && self.connection().is_some_and(|current| {
                current.control.is_open()
                    && current.control.status().generation == form.generation()
            })
            && self
                .catalog
                .read(cx)
                .database(&connection.database)
                .is_some_and(|database| database.managing)
    }
    /// Remove secret state explicitly; Root dialog dismissal does not run lifecycle callbacks.
    pub(super) fn clear_password_rotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = self.password_rotation.take() {
            form.update(cx, |form, cx| form.clear(window, cx));
        }
    }
    pub(in crate::ui) fn password_rotation_action(
        &mut self,
        owner: &Entity<PasswordRotation>,
        action: RotationAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.password_rotation.as_ref() != Some(owner) {
            return;
        }
        if !self.current_password_rotation(owner, cx) {
            self.clear_password_rotation(window, cx);
            window.close_dialog(cx);
        } else if matches!(action, RotationAction::Cancel) {
            if owner.read(cx).editing() {
                self.clear_password_rotation(window, cx);
                window.close_dialog(cx);
            }
        } else {
            owner.update(cx, |form, cx| form.apply(action, window, cx));
        }
        cx.notify();
    }
    pub(super) fn poll_password_rotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.password_rotation.clone() else {
            return;
        };
        if !self.current_password_rotation(&form, cx) {
            self.clear_password_rotation(window, cx);
            window.close_dialog(cx);
            cx.notify();
            return;
        }
        match form.update(cx, |form, cx| form.poll(window, cx)) {
            RotationUpdate::Unchanged => {}
            RotationUpdate::Changed => cx.notify(),
            RotationUpdate::Confirmed => {
                // The owner is already terminal; projection failure cannot replay a confirmed write.
                self.password_rotation = None;
                window.close_dialog(cx);
                self.notice = Some("ui.password_rotation_success");
                self.refresh(cx);
            }
        }
    }
}
