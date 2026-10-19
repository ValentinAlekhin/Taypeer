//! One immutable password-rotation attempt, retained until acknowledgement or revocation.
use super::*;
use crate::backend::{Connection, Ticket};
use gpui_kit::component::{
    button::*,
    form::{Field, Form},
    input::{Copy, Cut, Input, InputEvent, InputState},
    *,
};
use gpui_kit::prelude::FluentBuilder;
use taypeer_runtime::{Command, RuntimeError};
use taypeer_trust::Digest;
use zeroize::{Zeroize, Zeroizing};

struct Attempt {
    operation: Digest,
    password: Zeroizing<Vec<u8>>,
}
enum Phase {
    Editing,
    Sending {
        attempt: Attempt,
        ticket: Ticket<()>,
    },
    RetryExact(Attempt),
    Finished,
}
#[derive(Clone, Copy)]
pub(in crate::ui) enum RotationAction {
    Changed,
    PasswordChanged,
    Focus,
    Submit,
    Retry,
    Cancel,
    RevealPassword,
    RevealConfirmation,
}
pub(in crate::ui) enum RotationUpdate {
    Unchanged,
    Changed,
    Confirmed,
}
/// Secret input and exact request state; the workspace owns session validation and lifetime.
pub(in crate::ui) struct PasswordRotation {
    store: WeakEntity<WorkspaceStore>,
    connection: Connection,
    epoch: u64,
    generation: u64,
    database_name: String,
    password: Entity<InputState>,
    confirmation: Entity<InputState>,
    quality: Entity<taypeer_ui::password_quality::PasswordQuality>,
    phase: Phase,
    error: Option<FormError>,
    subscriptions: Vec<Subscription>,
}
impl PasswordRotation {
    pub(in crate::ui) fn new(
        store: WeakEntity<WorkspaceStore>,
        connection: Connection,
        epoch: u64,
        database_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let password = input("", true, window, cx);
        let confirmation = input("", true, window, cx);
        let quality = cx.new(|_| taypeer_ui::password_quality::PasswordQuality::default());
        let subscriptions = [&password, &confirmation]
            .into_iter()
            .map(|input| {
                let assess = input == &password;
                cx.subscribe_in(
                    input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        let action = match event {
                            InputEvent::Change if assess => RotationAction::PasswordChanged,
                            InputEvent::Change => RotationAction::Changed,
                            InputEvent::PressEnter { .. } => RotationAction::Submit,
                            InputEvent::Focus | InputEvent::Blur => return,
                        };
                        this.dispatch(action, window, cx);
                    },
                )
            })
            .collect();
        let generation = connection.control.status().generation;
        Self {
            store,
            connection,
            epoch,
            generation,
            database_name,
            password,
            confirmation,
            quality,
            phase: Phase::Editing,
            error: None,
            subscriptions,
        }
    }
    pub(in crate::ui) fn connection(&self) -> &Connection {
        &self.connection
    }
    pub(in crate::ui) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(in crate::ui) fn generation(&self) -> u64 {
        self.generation
    }
    pub(in crate::ui) fn editing(&self) -> bool {
        matches!(self.phase, Phase::Editing)
    }
    #[cfg(feature = "ui-test-support")]
    pub(in crate::ui) fn pending(&self) -> bool {
        matches!(self.phase, Phase::Sending { .. })
    }
    fn dispatch(&self, action: RotationAction, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let owner = cx.entity().downgrade();
        // Return the form borrow before the workspace validates and updates this owner.
        window.defer(cx, move |window, cx| {
            if let Some(owner) = owner.upgrade() {
                let _ = store.update(cx, |store, cx| {
                    store.password_rotation_action(&owner, action, window, cx)
                });
            }
        });
    }
    fn freeze_inputs(&self, frozen: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.quality.update(cx, |quality, cx| {
            if frozen {
                quality.clear(cx);
            } else {
                quality.request(&self.password, cx);
            }
        });
        for input in [&self.password, &self.confirmation] {
            input.update(cx, |input, cx| {
                input.set_masked(true, window, cx);
                input.set_disabled(frozen, cx);
            });
        }
    }
    fn send(&mut self, attempt: Attempt) {
        let ticket = self.connection.command(Command::RotatePassword {
            operation: attempt.operation,
            password: attempt.password.clone(),
            revoke: None,
        });
        self.phase = Phase::Sending { attempt, ticket };
        self.error = None;
    }
    /// Called only after the workspace validates the current session and this exact owner.
    pub(in crate::ui) fn apply(
        &mut self,
        action: RotationAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            RotationAction::Submit if self.editing() => {
                let password = self.password.read(cx).value();
                let confirmation = self.confirmation.read(cx).value();
                if password.is_empty() || password != confirmation {
                    self.error = Some(FormError::PasswordConfirmation);
                    cx.notify();
                    return;
                }
                let Ok(operation) = taypeer_services::new_operation_id() else {
                    self.error = Some(FormError::Backend);
                    cx.notify();
                    return;
                };
                let attempt = Attempt {
                    operation: Digest::of(operation.as_str().as_bytes()),
                    password: Zeroizing::new(password.as_bytes().to_vec()),
                };
                self.freeze_inputs(true, window, cx);
                self.send(attempt);
            }
            RotationAction::Retry if matches!(self.phase, Phase::RetryExact(_)) => {
                if let Phase::RetryExact(attempt) =
                    std::mem::replace(&mut self.phase, Phase::Finished)
                {
                    self.send(attempt);
                }
            }
            RotationAction::Changed if self.editing() => self.error = None,
            RotationAction::PasswordChanged if self.editing() => {
                self.error = None;
                self.quality
                    .update(cx, |quality, cx| quality.request(&self.password, cx));
            }
            RotationAction::Focus if self.editing() => {
                self.password
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            RotationAction::RevealPassword | RotationAction::RevealConfirmation
                if self.editing() =>
            {
                let input = match action {
                    RotationAction::RevealPassword => &self.password,
                    _ => &self.confirmation,
                };
                input.update(cx, |input, cx| input.toggle_masked(window, cx));
            }
            _ => return,
        }
        cx.notify();
    }
    /// Erase input, undo history, subscriptions, ticket and the frozen password before dismissal.
    pub(in crate::ui) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.phase = Phase::Finished;
        self.database_name.zeroize();
        self.quality.update(cx, |quality, cx| quality.clear(cx));
        self.error = None;
        self.subscriptions.clear();
        for input in [&self.password, &self.confirmation] {
            input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.set_masked(true, window, cx);
                input.set_disabled(true, cx);
            });
        }
        cx.notify();
    }
    /// Poll only while the workspace still accepts results from this owner and control generation.
    pub(in crate::ui) fn poll(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> RotationUpdate {
        let result = match &self.phase {
            Phase::Sending { ticket, .. } => ticket.try_take(),
            _ => None,
        };
        let Some(result) = result else {
            return RotationUpdate::Unchanged;
        };
        let Phase::Sending { attempt, .. } = std::mem::replace(&mut self.phase, Phase::Finished)
        else {
            return RotationUpdate::Unchanged;
        };
        match result {
            Ok(()) => {
                self.clear(window, cx);
                RotationUpdate::Confirmed
            }
            Err(error) => {
                self.error = Some(FormError::Runtime(error));
                if matches!(
                    error,
                    RuntimeError::Service(taypeer_services::ServiceError::InvalidInput)
                ) {
                    self.phase = Phase::Editing;
                    self.freeze_inputs(false, window, cx);
                } else {
                    self.phase = Phase::RetryExact(attempt);
                }
                cx.notify();
                RotationUpdate::Changed
            }
        }
    }
    fn field(
        &self,
        state: &Entity<InputState>,
        id: &'static str,
        label: &'static str,
        reveal_id: &'static str,
        reveal: RotationAction,
        cx: &Context<Self>,
    ) -> Field {
        let frozen = !self.editing();
        Field::new()
            .label(tr(label))
            .child(taypeer_ui::clipboard::secret_field(
                Input::new(state)
                    .id(id)
                    .aria_label(tr(label))
                    .disabled(frozen)
                    .suffix(
                        Button::new(reveal_id)
                            .ghost()
                            .xsmall()
                            .icon(if state.read(cx).presentation().is_masked() {
                                IconName::Eye
                            } else {
                                IconName::EyeOff
                            })
                            .accessibility_label(tr("show"))
                            .disabled(frozen)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dispatch(reveal, window, cx)
                            })),
                    ),
                state,
                true,
            ))
    }
}
impl Render for PasswordRotation {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.phase, Phase::Finished) || !self.connection.control.is_open() {
            return div().into_any_element();
        }
        v_flex()
            .id("password-rotation")
            .test_support()
            // A disabled input can retain selection; the shared clipboard wrapper still sees Copy.
            .capture_action(cx.listener(|this, _: &Copy, _, cx| {
                if !this.editing() {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Cut, _, cx| {
                if !this.editing() {
                    cx.stop_propagation();
                }
            }))
            .gap_4()
            .min_h(rems(20.75))
            .child(
                div()
                    .id("rotation-context")
                    .test_support()
                    .aria_label(SharedString::from(format!(
                        "{} · {}",
                        self.database_name,
                        tr("ui.password_rotation_context")
                    )))
                    .min_h(rems(2.5))
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{} · {}",
                        self.database_name,
                        tr("ui.password_rotation_context")
                    )),
            )
            .child(
                Form::horizontal()
                    .label_width(window.rem_size() * 9.75)
                    .child(
                        self.field(
                            &self.password,
                            "rotation-password",
                            "ui.new_master_password",
                            "rotation-reveal-password",
                            RotationAction::RevealPassword,
                            cx,
                        )
                        .min_h(rems(5.))
                        .description(AnyView::from(self.quality.clone())),
                    )
                    .child(self.field(
                        &self.confirmation,
                        "rotation-confirmation",
                        "ui.repeat_master_password",
                        "rotation-reveal-confirmation",
                        RotationAction::RevealConfirmation,
                        cx,
                    )),
            )
            .child(
                div()
                    .id("rotation-warning")
                    .test_support()
                    .aria_label(tr("ui.password_rotation_warning"))
                    .min_h(rems(4.5))
                    .child(tr("ui.password_rotation_warning")),
            )
            .when_some(self.error, |body, error| {
                body.child(
                    div()
                        .id("rotation-error")
                        .test_support()
                        .aria_label(tr(error.key()))
                        .text_color(cx.theme().danger)
                        .child(tr(error.key())),
                )
            })
            .when(matches!(self.phase, Phase::RetryExact(_)), |body| {
                body.child(
                    div()
                        .id("rotation-retry-notice")
                        .test_support()
                        .aria_label(tr("ui.password_rotation_retry"))
                        .child(tr("ui.password_rotation_retry")),
                )
            })
            .into_any_element()
    }
}
pub(in crate::ui) fn show(form: Entity<PasswordRotation>, window: &mut Window, cx: &mut App) {
    let focus = form.downgrade();
    window.open_dialog(cx, move |dialog, window, cx| {
        let editing = form.read(cx).editing();
        let cancel = form.downgrade();
        let submit = form.downgrade();
        dialog
            .title(tr("ui.change_master_password"))
            .width(window.rem_size() * 46.5)
            .overlay_closable(false)
            .close_button(false)
            .keyboard(editing)
            .child(form.clone())
            .footer(actions(&form, cx))
            .on_cancel(move |_, window, cx| {
                let _ = cancel.update(cx, |form, cx| {
                    form.dispatch(RotationAction::Cancel, window, cx)
                });
                false
            })
            .on_ok(move |_, window, cx| {
                let _ = submit.update(cx, |form, cx| {
                    form.dispatch(RotationAction::Submit, window, cx)
                });
                false
            })
    });
    let _ = focus.update(cx, |form, cx| {
        form.dispatch(RotationAction::Focus, window, cx)
    });
}

fn actions(form: &Entity<PasswordRotation>, cx: &App) -> AnyElement {
    let editing = form.read(cx).editing();
    let retry = matches!(form.read(cx).phase, Phase::RetryExact(_));
    let button = |id, label, action| {
        let form = form.downgrade();
        Button::new(id)
            .label(tr(label))
            .on_click(move |_, window, cx| {
                let _ = form.update(cx, |form, cx| form.dispatch(action, window, cx));
            })
    };
    h_flex()
        .justify_end()
        .gap_2()
        .child(button("rotation-cancel", "cancel", RotationAction::Cancel).disabled(!editing))
        .when(retry, |footer| {
            footer.child(button("rotation-retry", "ui.retry", RotationAction::Retry).primary())
        })
        .child(
            button(
                "rotation-submit",
                "ui.change_password",
                RotationAction::Submit,
            )
            .primary()
            .min_w(rems(13.5))
            .disabled(!editing),
        )
        .into_any_element()
}
