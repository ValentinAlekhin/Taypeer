//! Attribute form and acknowledgment of auxiliary draft commands.
use super::*;
use crate::backend::Connection;
use taypeer_ui::forms::{AttributeInitialValue, AttributeValueEdit};

#[derive(Clone)]
struct AttributeSession {
    store: WeakEntity<WorkspaceStore>,
    editor: WeakEntity<EditorStore>,
    connection: Connection,
    epoch: u64,
    generation: u64,
}
impl AttributeSession {
    fn current(&self, cx: &App) -> Option<Entity<EditorStore>> {
        let store = self.store.upgrade()?;
        let editor = self.editor.upgrade()?;
        let store = store.read(cx);
        (store.state().is_unlocked()
            && store.selected_database() == Some(&self.connection.database)
            && store.secret_epoch() == self.epoch
            && store.editor() == Some(&editor)
            && self.connection.control.is_open()
            && self.connection.control.status().generation == self.generation
            && store.connection().is_some_and(|current| {
                current.control.is_open() && current.control.status().generation == self.generation
            }))
        .then_some(editor)
    }
    fn editable(&self, cx: &App) -> Option<Entity<EditorStore>> {
        let editor = self.current(cx)?;
        self.store
            .upgrade()?
            .read(cx)
            .writable(cx)
            .then_some(editor)
    }
}

pub(in crate::ui) fn attribute(
    store: WeakEntity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    id: Option<taypeer_core::AttributeId>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(workspace) = store.upgrade() else {
        return;
    };
    let connection = editor.read(cx).connection().clone();
    let session = AttributeSession {
        store,
        editor: editor.downgrade(),
        epoch: workspace.read(cx).secret_epoch(),
        generation: connection.control.status().generation,
        connection,
    };
    if session.editable(cx).is_none() || editor.read(cx).busy() {
        return;
    }
    let attribute = id
        .as_ref()
        .and_then(|id| {
            editor
                .read(cx)
                .content()
                .attributes
                .iter()
                .find(|attribute| attribute.id.as_ref() == Some(id))
        })
        .cloned();
    let id = attribute.as_ref().and_then(|a| a.id.clone());
    let protected = attribute.as_ref().is_none_or(|a| a.protected);
    taypeer_ui::forms::attribute_form(
        taypeer_ui::forms::AttributeDraft {
            name: attribute
                .as_ref()
                .map(|a| a.key.clone())
                .unwrap_or_default(),
            value: match attribute.as_ref() {
                Some(attribute) if attribute.protected && attribute.value.is_empty() => {
                    AttributeInitialValue::Concealed
                }
                _ => AttributeInitialValue::Known(zeroize::Zeroizing::new(
                    attribute
                        .as_ref()
                        .map(|a| a.value.clone())
                        .unwrap_or_default(),
                )),
            },
            protected,
            editing: id.is_some(),
        },
        id.clone().map(|id| reveal_attribute(session.clone(), id)),
        Box::new(move |values, _, _| {
            require_name(values.name)?;
            let replacement = match values.value {
                AttributeValueEdit::Unchanged if id.is_some() => None,
                AttributeValueEdit::Unchanged => Some(zeroize::Zeroizing::new(String::new())),
                AttributeValueEdit::Replace(value) => {
                    Some(zeroize::Zeroizing::new(value.to_owned()))
                }
            };
            let name = values.name.to_owned();
            let protected = values.protected;
            let session = session.clone();
            let id = id.clone();
            // Return the form lease before checking the workspace and starting its editor command.
            Ok(Some(Box::new(move |done, window, cx| {
                window.defer(cx, move |window, cx| {
                    let Some(editor) = session.editable(cx) else {
                        done(Err(FormError::MissingObject), window, cx);
                        return;
                    };
                    let patch = taypeer_services::AttributePatch {
                        id,
                        name,
                        protected,
                        value: replacement.map_or(taypeer_services::FieldUpdate::Keep, |value| {
                            taypeer_services::FieldUpdate::Set(value.to_string())
                        }),
                    };
                    let response_session = session.clone();
                    let guarded_done: Done =
                        Box::new(move |result, window: &mut Window, cx: &mut App| {
                            let result = if response_session.current(cx).is_some() {
                                result
                            } else {
                                Err(FormError::MissingObject)
                            };
                            done(result, window, cx);
                        });
                    match submit_editor(
                        &editor,
                        taypeer_runtime::Command::PatchAttribute {
                            patch,
                            remove: false,
                        },
                        cx,
                    ) {
                        Ok(submit) => submit(guarded_done, window, cx),
                        Err(error) => guarded_done(Err(error), window, cx),
                    }
                })
            })))
        }),
        window,
        cx,
    );
}

fn reveal_attribute(
    session: AttributeSession,
    id: taypeer_core::AttributeId,
) -> taypeer_ui::forms::AttributeReveal {
    Box::new(move |done, window, cx| {
        let session = session.clone();
        let id = id.clone();
        window.defer(cx, move |window, cx| {
            if session.current(cx).is_none() {
                done(Err(FormError::MissingObject), window, cx);
                return;
            }
            let ticket = session.connection.command::<zeroize::Zeroizing<String>>(
                taypeer_runtime::Command::RevealEditor(Some(id)),
            );
            let handle = window.window_handle();
            cx.spawn(async move |cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { ticket.wait() })
                    .await;
                let _ = handle.update(cx, |_, window, cx| {
                    let result = if session.current(cx).is_some() {
                        result.map_err(FormError::Runtime)
                    } else {
                        Err(FormError::MissingObject)
                    };
                    done(result, window, cx);
                });
            })
            .detach();
        });
    })
}

pub(super) fn submit_editor(
    editor: &Entity<EditorStore>,
    command: taypeer_runtime::Command,
    cx: &mut App,
) -> Result<Deferred, FormError> {
    if !editor.read(cx).editable() || editor.read(cx).busy() {
        return Err(FormError::MissingObject);
    }
    let control = editor.read(cx).connection().control.clone();
    let ticket = editor.update(cx, |editor, cx| {
        let ticket = editor.form_command(command);
        cx.notify();
        ticket
    });
    let editor = editor.downgrade();
    Ok(Box::new(move |done, window, cx| {
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ticket.wait() })
                .await;
            let _ = handle.update(cx, |_, window, cx| {
                let result = if control.is_open() {
                    result
                } else {
                    Err(taypeer_runtime::RuntimeError::Closed)
                };
                let _ = editor.update(cx, |editor, cx| {
                    editor.finish_form(&result);
                    cx.notify();
                });
                done(result.map_err(FormError::Runtime), window, cx);
            });
        })
        .detach();
    }))
}
