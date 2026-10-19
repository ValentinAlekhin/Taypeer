//! Attachment, appearance and explicit icon input forms.
use super::entry::submit_editor;
use super::*;
use taypeer_runtime::RuntimeError;

fn binary_command(
    edit: taypeer_services::BinaryEdit,
    operation: taypeer_core::OperationId,
) -> taypeer_runtime::Command {
    taypeer_runtime::Command::EditBinary {
        request: taypeer_services::BinaryRequest {
            target: taypeer_services::BinaryTarget::Draft,
            edit,
            review: None,
        },
        operation,
    }
}

pub(in crate::ui) fn attachment(
    store: Entity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    id: Option<taypeer_core::AttachmentId>,
    window: &mut Window,
    cx: &mut App,
) {
    if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
        return;
    }
    let operation = taypeer_services::new_operation_id().ok();
    if let Some(attachment) = id
        .as_ref()
        .and_then(|id| {
            editor
                .read(cx)
                .content()
                .attachments
                .iter()
                .find(|attachment| &attachment.id == id)
        })
        .cloned()
    {
        let store = store.downgrade();
        text_form(
            "ui.attachment",
            vec![("name", attachment.name, false)],
            Box::new(move |values, _, cx| {
                let store = store
                    .upgrade()
                    .ok_or(FormError::Runtime(RuntimeError::Closed))?;
                if !current_editor(&store, &editor, cx) {
                    return Err(FormError::Runtime(RuntimeError::Closed));
                }
                require_name(&values[0])?;
                submit_editor(
                    &editor,
                    binary_command(
                        taypeer_services::BinaryEdit::Attachment(
                            taypeer_services::AttachmentEdit::Rename {
                                attachment: attachment.id.clone(),
                                name: values[0].clone(),
                            },
                        ),
                        operation.clone().ok_or(FormError::Backend)?,
                    ),
                    cx,
                )
                .map(Some)
            }),
            window,
            cx,
        );
    } else {
        pick_attachment(store, editor, None, window, cx);
    }
}

pub(in crate::ui) fn replace_attachment(
    store: Entity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    attachment: taypeer_core::AttachmentId,
    window: &mut Window,
    cx: &mut App,
) {
    pick_attachment(store, editor, Some(attachment), window, cx);
}

fn current_editor(store: &Entity<WorkspaceStore>, editor: &Entity<EditorStore>, cx: &App) -> bool {
    let store = store.read(cx);
    !store.busy() && store.editor() == Some(editor) && editor.read(cx).editable()
}

fn pick_attachment(
    store: Entity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    replacing: Option<taypeer_core::AttachmentId>,
    window: &mut Window,
    cx: &mut App,
) {
    if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
        return;
    }
    let prompt = taypeer_ui::file_picker::open(
        cx,
        PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        },
    );
    let handle = window.window_handle();
    let store = store.downgrade();
    let editor = editor.downgrade();
    cx.spawn(async move |cx| {
        let selected = prompt.await;
        let _ = handle.update(cx, |_, _, cx| {
            let (Some(store), Some(editor)) = (store.upgrade(), editor.upgrade()) else {
                return;
            };
            if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
                return;
            }
            editor.update(cx, |editor, cx| {
                match selected {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            let edit = match replacing {
                                Some(attachment) => {
                                    taypeer_services::AttachmentEdit::Replace { attachment, path }
                                }
                                None => taypeer_services::AttachmentEdit::Add { path, name: None },
                            };
                            editor.binary(taypeer_services::BinaryEdit::Attachment(edit));
                        }
                    }
                    Ok(None) => {}
                    Err(_) => editor.file_selection_failed(),
                }
                cx.notify();
            });
        });
    })
    .detach();
}

pub(in crate::ui) fn image_url(
    store: Entity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    window: &mut Window,
    cx: &mut App,
) {
    if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
        return;
    }
    let store = store.downgrade();
    let attempt = std::rc::Rc::new(FormAttempt::default());
    text_form(
        "ui.image_url",
        vec![("ui.image_url_label", String::new(), false)],
        Box::new(move |values, _, cx| {
            let store = store.upgrade().ok_or(FormError::Canceled)?;
            if !current_editor(&store, &editor, cx) {
                return Err(FormError::Canceled);
            }
            submit_editor(
                &editor,
                binary_command(
                    taypeer_services::BinaryEdit::Icon(taypeer_services::IconInput::Url(
                        values[0].clone(),
                    )),
                    attempt.operation(values)?,
                ),
                cx,
            )
            .map(Some)
        }),
        window,
        cx,
    );
}

pub(in crate::ui) fn export_attachment(
    store: Entity<WorkspaceStore>,
    attachment: taypeer_core::AttachmentId,
    revision: Option<RevisionId>,
    window: &mut Window,
    cx: &mut App,
) {
    let state = store.read(cx);
    let (Some(connection), Some(entry)) =
        (state.connection().cloned(), state.state().selected.clone())
    else {
        return;
    };
    let selected = state
        .catalog()
        .read(cx)
        .entry(&connection.database, &entry)
        .and_then(|entry| {
            let content = match &revision {
                Some(id) => entry
                    .revisions
                    .iter()
                    .find(|version| &version.sequence == id)?
                    .content
                    .as_ref()?,
                None => &entry.content,
            };
            content
                .attachments
                .iter()
                .find(|row| row.id == attachment)
                .map(|row| (row.blob.clone(), row.name.clone()))
        });
    let Some((selected_blob, selected_name)) = selected else {
        return;
    };
    let target = revision.map_or_else(
        || taypeer_services::BinaryTarget::Entry(entry.clone()),
        |revision| taypeer_services::BinaryTarget::Revision {
            entry: entry.clone(),
            revision,
        },
    );
    let ticket = connection.command::<taypeer_services::BinaryView>(
        taypeer_runtime::Command::BinaryView(target.clone()),
    );
    let weak = store.downgrade();
    store.update(cx, |store, _| {
        store.watch(ticket, move |store, result, window, cx| {
            let row = result.ok().and_then(|view| {
                view.attachments
                    .into_iter()
                    .find(|row| row.id == attachment)
            });
            let Some(row) = row.filter(|row| {
                row.contents
                    .iter()
                    .any(|content| content.id == selected_blob && content.bytes.is_some())
            }) else {
                store.set_notice("ui.attachment_unavailable", cx);
                return;
            };
            let _ = row;
            let blob = selected_blob;
            let prompt =
                taypeer_ui::file_picker::save(cx, &std::env::temp_dir(), Some(&selected_name));
            let handle = window.window_handle();
            let connection = connection.clone();
            let target = target.clone();
            let weak = weak.clone();
            cx.spawn(async move |_, cx| {
                let selected = prompt.await;
                let _ = handle.update(cx, |_, _, cx| {
                    if let Ok(Some(path)) = selected {
                        let _ = weak.update(cx, |store, _| {
                            if !connection.control.is_open() {
                                return;
                            }
                            let ticket =
                                connection.command::<()>(taypeer_runtime::Command::ExportBinary {
                                    target,
                                    blob,
                                    path,
                                    overwrite: false,
                                });
                            store.watch(ticket, |store, result, _, cx| {
                                store.set_notice(
                                    if result.is_ok() {
                                        "ui.exported"
                                    } else {
                                        "ui.export_failed"
                                    },
                                    cx,
                                )
                            });
                        });
                    }
                });
            })
            .detach();
        })
    });
    let _ = window;
}

pub(in crate::ui) fn image_file(
    store: Entity<WorkspaceStore>,
    editor: Entity<EditorStore>,
    window: &mut Window,
    cx: &mut App,
) {
    if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
        return;
    }
    let prompt = taypeer_ui::file_picker::open(
        cx,
        PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        },
    );
    let handle = window.window_handle();
    let store = store.downgrade();
    let editor = editor.downgrade();
    cx.spawn(async move |cx| {
        let selected = prompt.await;
        let _ = handle.update(cx, |_, window, cx| {
            let (Some(store), Some(editor)) = (store.upgrade(), editor.upgrade()) else {
                return;
            };
            if !current_editor(&store, &editor, cx) || editor.read(cx).busy() {
                return;
            }
            match selected {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        editor.update(cx, |editor, cx| {
                            editor.binary(taypeer_services::BinaryEdit::Icon(
                                taypeer_services::IconInput::File(path),
                            ));
                            cx.notify();
                        });
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    editor.update(cx, |editor, cx| {
                        editor.file_selection_failed();
                        cx.notify();
                    });
                    super::super::image_feedback::show(Err(FormError::Backend), window, cx);
                }
            }
        });
    })
    .detach();
}
