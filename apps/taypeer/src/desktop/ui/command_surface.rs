//! Window commands and activity cover application content and Root-owned overlays.
use super::*;
use gpui_kit::base::RootPlugin;

struct CommandSurface;

pub(super) fn register(cx: &mut App) {
    Root::register_plugin::<CommandSurface>(cx, |_, _| CommandSurface);
}

impl Render for CommandSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl RootPlugin for CommandSurface {
    fn decorate(
        &self,
        surface: AnyElement,
        root: &Root,
        _: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        match root.view().clone().downcast::<AppView>() {
            Ok(view) => view.update(cx, |view, cx| view.command_surface(surface, cx)),
            Err(_) => surface,
        }
    }
}

impl AppView {
    fn command_surface(&mut self, surface: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .size_full()
            .key_context("Taypeer")
            .capture_key_down(cx.listener(|this, _, _, cx| this.store.read(cx).activity()))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.store.read(cx).activity()))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                if this.store.read(cx).is_unlocked() {
                    this.entries
                        .update(cx, |entry, cx| entry.focus_search(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SaveEntry, window, cx| {
                if window.has_active_dialog(cx) && !this.store.read(cx).is_metadata_editing() {
                    return;
                }
                this.store.update(cx, |store, cx| {
                    store.save(cx);
                });
            }))
            .on_action(cx.listener(|this, _: &EditEntry, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| store.begin_edit(cx))
            }))
            .on_action(cx.listener(|this, _: &NewEntry, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| {
                    store.navigate(Destination::NewEntry, window, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &LockDatabase, window, cx| {
                this.store.update(cx, |store, cx| store.lock(window, cx))
            }))
            .on_action(cx.listener(|this, _: &CancelEditing, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| {
                    if store.route() == Route::Settings {
                        store.settings(cx);
                    } else {
                        store.navigate(Destination::CancelEdit, window, cx);
                    }
                });
            }))
            .on_action(cx.listener(|this, _: &ShowSettings, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| store.settings(cx))
            }))
            .on_action(cx.listener(|this, _: &OpenDatabase, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                database::choose_file(this.store.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &CreateDatabase, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| {
                    store.navigate(Destination::CreateDatabase, window, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if window.has_active_dialog(cx) {
                    return;
                }
                this.store.update(cx, |store, cx| {
                    store.navigate(Destination::Quit, window, cx)
                })
            }))
            .child(surface)
            .into_any_element()
    }
}
