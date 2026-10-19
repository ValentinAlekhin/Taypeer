//! Explicit image acquisition stays scoped to one retained causal metadata form.
use super::*;
use crate::backend::{Connection, Ticket};
use taypeer_runtime::{Command, RuntimeError};
use taypeer_services::{
    BinaryEdit, BinaryRequest, BinaryTarget, IconInput, IconPreview, MetadataDraftView,
};

enum Phase {
    Stage(Ticket<()>),
    Metadata(Ticket<MetadataDraftView>),
    Preview(Box<MetadataDraftView>, Ticket<Option<IconPreview>>),
}

pub(super) struct IconImport {
    phase: Phase,
    done: Option<Done>,
}

impl IconImport {
    pub(super) fn new(
        connection: &Connection,
        draft: taypeer_core::DraftId,
        source: IconInput,
        operation: taypeer_core::OperationId,
        done: Option<Done>,
    ) -> Self {
        Self {
            phase: Phase::Stage(connection.command(Command::EditBinary {
                request: BinaryRequest {
                    target: BinaryTarget::Form(draft),
                    edit: BinaryEdit::Icon(source),
                    review: None,
                },
                operation,
            })),
            done,
        }
    }

    pub(super) fn poll(
        &mut self,
        connection: &Connection,
        draft: &taypeer_core::DraftId,
    ) -> Option<Result<(MetadataDraftView, Option<IconPreview>), RuntimeError>> {
        if !connection.control.is_open() {
            return Some(Err(RuntimeError::Closed));
        }
        match &mut self.phase {
            Phase::Stage(ticket) => match ticket.try_take()? {
                Ok(()) => {
                    self.phase =
                        Phase::Metadata(connection.command(Command::MetadataDraft(draft.clone())));
                    None
                }
                Err(error) => Some(Err(error)),
            },
            Phase::Metadata(ticket) => match ticket.try_take()? {
                Ok(view) => {
                    let preview =
                        connection.command(Command::IconPreview(BinaryTarget::Form(draft.clone())));
                    self.phase = Phase::Preview(Box::new(view), preview);
                    None
                }
                Err(error) => Some(Err(error)),
            },
            Phase::Preview(view, ticket) => Some(
                ticket
                    .try_take()?
                    .map(|preview| (view.as_ref().clone(), preview)),
            ),
        }
    }

    pub(super) fn finish(
        mut self,
        result: Result<(), FormError>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(done) = self.done.take() {
            done(result, window, cx);
        }
    }
}

pub(super) fn file(form: WeakEntity<metadata::MetadataForm>, window: &mut Window, cx: &mut App) {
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
    cx.spawn(async move |cx| {
        let selected = prompt.await;
        let _ = handle.update(cx, |_, window, cx| match selected {
            Ok(Some(paths)) => {
                if let Some(path) = paths.into_iter().next() {
                    let _ =
                        form.update(cx, |form, cx| match taypeer_services::new_operation_id() {
                            Ok(operation) => {
                                form.import_icon(IconInput::File(path), operation, None, window, cx)
                            }
                            Err(_) => form.icon_error(FormError::Backend, cx),
                        });
                }
            }
            Ok(None) => {}
            Err(_) => {
                let _ = form.update(cx, |form, cx| {
                    if form.can_import_icon() {
                        form.icon_error(FormError::Backend, cx);
                    }
                });
            }
        });
    })
    .detach();
}

pub(super) fn url(form: WeakEntity<metadata::MetadataForm>, window: &mut Window, cx: &mut App) {
    let attempt = std::rc::Rc::new(FormAttempt::default());
    text_form(
        "ui.image_url",
        vec![("ui.image_url_label", String::new(), false)],
        Box::new(move |values, _, _| {
            let operation = attempt.operation(values)?;
            let source = IconInput::Url(values[0].clone());
            let form = form.clone();
            Ok(Some(Box::new(move |done, window, cx| {
                let mut done = Some(done);
                let alive = form.update(cx, |form, cx| {
                    form.import_icon(source, operation, done.take(), window, cx)
                });
                if alive.is_err()
                    && let Some(done) = done.take()
                {
                    done(Err(FormError::Canceled), window, cx);
                }
            })))
        }),
        window,
        cx,
    );
}
