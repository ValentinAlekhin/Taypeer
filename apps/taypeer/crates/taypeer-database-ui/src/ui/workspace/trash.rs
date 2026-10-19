//! Session and route guards around the independently owned trash workflow.
use super::super::trash::{TrashAction, TrashUpdate, TrashView};
use super::*;

impl WorkspaceStore {
    /// Current trash screen, owned by this workspace's active route.
    pub fn trash_view(&self) -> Option<Entity<TrashView>> {
        self.trash.clone()
    }
    /// A submitted lifecycle request is resolved by exact retry or revocation.
    pub fn trash_blocks_navigation(&self, cx: &App) -> bool {
        self.trash
            .as_ref()
            .is_some_and(|view| view.read(cx).blocks_navigation())
    }
    /// Whether quitting must consult the retained trash confirmation.
    pub fn has_trash_dialog(&self, cx: &App) -> bool {
        self.trash
            .as_ref()
            .is_some_and(|view| view.read(cx).has_dialog())
    }
    /// Whether the trash owner is still awaiting real worker I/O.
    pub fn trash_pending(&self, cx: &App) -> bool {
        self.trash.as_ref().is_some_and(|view| {
            let view = view.read(cx);
            // A catalog reply can arrive after poll_trash in the same workspace tick.
            view.pending() || view.needs_reload(self.catalog.read(cx).version())
        })
    }
    pub(super) fn open_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy()
            || self.editor.is_some()
            || self.metadata.is_some()
            || window.has_active_dialog(cx)
            || !self.is_unlocked()
        {
            return;
        }
        let Some(connection) = self
            .connection()
            .cloned()
            .filter(|connection| connection.control.is_open())
        else {
            return;
        };
        let Some(database_name) = self
            .catalog
            .read(cx)
            .database(&connection.database)
            .map(|database| database.name.clone())
        else {
            return;
        };
        self.clear_trash(window, cx);
        self.state.route = Route::Trash;
        let store = cx.entity().downgrade();
        let epoch = self.secret_epoch;
        let version = self.catalog.read(cx).version();
        self.trash = Some(cx.new(|cx| {
            TrashView::new(store, connection, epoch, database_name, version, window, cx)
        }));
        cx.notify();
    }
    pub(super) fn clear_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.trash.take() {
            let close = view.read(cx).has_dialog();
            view.update(cx, |view, cx| view.clear(cx));
            if close {
                window.close_dialog(cx);
            }
        }
    }
    pub(in crate::ui) fn trash_action(
        &mut self,
        owner: &Entity<TrashView>,
        action: TrashAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.trash.as_ref() != Some(owner) {
            return;
        }
        if !owner.read(cx).is_current(self) {
            self.clear_trash(window, cx);
            cx.notify();
            return;
        }
        let mutating = matches!(
            action,
            TrashAction::Restore
                | TrashAction::PrepareRestore
                | TrashAction::Purge
                | TrashAction::Empty
                | TrashAction::Confirm
                | TrashAction::CreateGroup
        );
        if mutating && !self.writable(cx) {
            return;
        }
        let create_group = matches!(action, TrashAction::CreateGroup);
        let may_create =
            create_group && owner.read(cx).has_dialog() && !owner.read(cx).blocks_navigation();
        owner.update(cx, |view, cx| view.apply(action, window, cx));
        if may_create {
            let store = cx.entity().downgrade();
            let owner = owner.downgrade();
            // The form reads and updates WorkspaceStore; release this entity's lease first.
            window.defer(cx, move |window, cx| {
                let (Some(store), Some(owner)) = (store.upgrade(), owner.upgrade()) else {
                    return;
                };
                let current = {
                    let state = store.read(cx);
                    state.trash.as_ref() == Some(&owner)
                        && owner.read(cx).is_current(state)
                        && !owner.read(cx).has_dialog()
                        && !owner.read(cx).pending()
                        && !state.busy()
                        && state.editor.is_none()
                        && state.metadata.is_none()
                        && state.writable(cx)
                };
                if current && !window.has_active_dialog(cx) {
                    super::super::forms::group(store, None, None, window, cx);
                }
            });
        }
        cx.notify();
    }
    pub(super) fn poll_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.trash.clone() else {
            return;
        };
        if !owner.read(cx).is_current(self) {
            self.clear_trash(window, cx);
            cx.notify();
            return;
        }
        let version = self.catalog.read(cx).version();
        match owner.update(cx, |view, cx| view.poll(version, window, cx)) {
            TrashUpdate::Unchanged => {}
            TrashUpdate::Changed => cx.notify(),
            TrashUpdate::Committed => self.refresh(cx),
        }
    }
}
