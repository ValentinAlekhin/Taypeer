//! Small reusable text forms; each caller supplies its scenario-specific command.

use crate::FormError;
use crate::style::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        button::*,
        checkbox::Checkbox,
        input::{
            Copy, Cut, Input, InputEvent, InputGroup, InputGroupAddon, InputGroupAddonAlignment,
            InputState, Textarea, TextareaState,
        },
        *,
    },
    *,
};

type QuitContinuation = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;
#[derive(Default)]
struct OpenForms(Vec<WeakEntity<TextForm>>);
impl Global for OpenForms {}

struct FormField {
    label: &'static str,
    control: FormControl,
    secret: bool,
    revealed: bool,
}
enum FormControl {
    Input(Entity<InputState>),
    Multiline {
        input: Entity<TextareaState>,
        hidden: Option<Entity<TextareaState>>,
    },
}
impl FormControl {
    fn value(&self, cx: &App) -> String {
        match self {
            Self::Input(input) => input.read(cx).value().to_string(),
            Self::Multiline { input, .. } => input.read(cx).value().to_string(),
        }
    }
    fn focus(&self, revealed: bool, cx: &App) -> FocusHandle {
        match self {
            Self::Input(input) => input.focus_handle(cx),
            Self::Multiline { input, hidden } => hidden
                .as_ref()
                .filter(|_| !revealed)
                .unwrap_or(input)
                .focus_handle(cx),
        }
    }
    fn clear(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Input(input) => input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.set_masked(true, window, cx);
                input.set_disabled(true, cx);
            }),
            Self::Multiline { input, hidden } => {
                for input in std::iter::once(input).chain(hidden) {
                    input.update(cx, |input, cx| {
                        // set_value also clears the retained undo history; clean() does not.
                        input.set_value("", window, cx);
                        input.set_disabled(true, cx);
                    });
                }
            }
        }
    }
    fn enable(&self, secret: bool, revealed: bool, window: &mut Window, cx: &mut App) {
        match self {
            Self::Input(input) => input.update(cx, |input, cx| {
                input.set_masked(secret, window, cx);
                input.set_disabled(false, cx);
            }),
            Self::Multiline { input, hidden } => {
                input.update(cx, |input, cx| {
                    input.set_disabled(hidden.is_some() && !revealed, cx)
                });
                if let Some(hidden) = hidden {
                    hidden.update(cx, |input, cx| input.set_disabled(false, cx));
                }
            }
        }
    }
    fn freeze(&self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Input(input) => input.update(cx, |input, cx| {
                input.set_masked(true, window, cx);
                input.set_disabled(true, cx);
            }),
            Self::Multiline { input, hidden } => {
                for input in std::iter::once(input).chain(hidden) {
                    input.update(cx, |input, cx| input.set_disabled(true, cx));
                }
            }
        }
    }
    fn reveal(&self, revealed: bool, window: &mut Window, cx: &mut App) {
        if let Self::Multiline {
            input,
            hidden: Some(hidden),
        } = self
        {
            input.update(cx, |input, cx| input.set_disabled(!revealed, cx));
            let target = if revealed { input } else { hidden };
            target.update(cx, |input, cx| input.focus(window, cx));
        }
    }
    fn install_revealed_value(&self, value: &str, window: &mut Window, cx: &mut App) {
        if let Self::Multiline { input, .. } = self {
            // Native set_value clears undo and does not emit a user InputEvent::Change.
            input.update(cx, |input, cx| {
                input.set_value(value.to_owned(), window, cx)
            });
        }
    }
}
impl FormField {
    fn render(&self, busy: bool, error: bool, reveal: Option<Button>, cx: &App) -> AnyElement {
        let (label, secret, revealed) = (self.label, self.secret, self.revealed);
        match &self.control {
            FormControl::Input(input) => super::clipboard::secret_field(
                InputGroup::new(SharedString::from(format!("form-input-{label}")))
                    .disabled(busy)
                    .invalid(error)
                    .input(
                        Input::new(input)
                            .id(SharedString::from(format!("field-{label}")))
                            .aria_label(tr(label))
                            .disabled(busy)
                            .when(secret, |field| {
                                let state = input.clone();
                                field.suffix(
                                    icon_button(
                                        SharedString::from(format!("form-reveal-{label}")),
                                        if input.read(cx).presentation().is_masked() {
                                            "eye"
                                        } else {
                                            "eye-off"
                                        },
                                        "show",
                                    )
                                    .disabled(busy)
                                    .on_click(
                                        move |_, window, cx| {
                                            state.update(cx, |input, cx| {
                                                if input.is_editable() {
                                                    input.toggle_masked(window, cx);
                                                }
                                            });
                                        },
                                    ),
                                )
                            }),
                    ),
                input,
                secret,
            ),
            FormControl::Multiline { input, hidden } => {
                // Kit's masked layout supports single-line Input only. Keep the real multiline
                // state unmounted while hidden; this readonly native facade contains public dots.
                let shown = hidden
                    .as_ref()
                    .filter(|_| !revealed || busy)
                    .unwrap_or(input);
                let group = InputGroup::new(SharedString::from(format!("form-input-{label}")))
                    .disabled(busy)
                    .readonly(shown != input)
                    .invalid(error)
                    .input(
                        Textarea::new(shown)
                            .aria_label(tr(label))
                            .readonly(shown != input)
                            .disabled(busy)
                            .h(rems(4.)),
                    )
                    .when_some(reveal, |group, button| {
                        group.addon(
                            InputGroupAddon::new("attribute-reveal-addon")
                                .align(InputGroupAddonAlignment::InlineEnd)
                                .child(button),
                        )
                    });
                super::clipboard::secret_textarea(
                    div()
                        .id(SharedString::from(format!("field-{label}")))
                        .test_support()
                        .w_full()
                        .child(group),
                    shown,
                    secret && shown == input,
                )
            }
        }
    }
}
/// One-shot form completion; invoke on the UI context after the operation resolves.
pub type Done = Box<dyn FnOnce(Result<(), FormError>, &mut Window, &mut App)>;
/// A validated operation started after the form captures its pending state.
pub type Deferred = Box<dyn FnOnce(Done, &mut Window, &mut App)>;
type Submit = Box<dyn Fn(&[String], &mut Window, &mut App) -> Result<Option<Deferred>, FormError>>;

/// Typed attribute draft; only the retained native textarea owns its editable copy.
pub struct AttributeDraft {
    /// Existing attribute name, or an empty name for creation.
    pub name: String,
    /// Initial value; a protected, unrevealed existing value may be empty.
    pub value: AttributeInitialValue,
    /// Existing protection state; new attributes default to protected at the caller.
    pub protected: bool,
    /// Select the edit title and action without exposing a persistent object identifier.
    pub editing: bool,
}
/// A masked projection must not be confused with a known empty value.
pub enum AttributeInitialValue {
    /// A new value or an already explicitly revealed value.
    Known(zeroize::Zeroizing<String>),
    /// Existing value available only through an explicit guarded reveal action.
    Concealed,
}
/// A value edit is independent of metadata edits and programmatic revelation.
pub enum AttributeValueEdit<'a> {
    /// Preserve the service-owned value, including an unknown protected original.
    Unchanged,
    /// Exact user replacement; an empty string deliberately clears the value.
    Replace(&'a str),
}
/// Complete an explicit attribute reveal on the owning UI context.
pub type AttributeRevealDone =
    Box<dyn FnOnce(Result<zeroize::Zeroizing<String>, FormError>, &mut Window, &mut App)>;
/// Read the current value only after a user action; the caller guards its session and editor.
pub type AttributeReveal = Box<dyn Fn(AttributeRevealDone, &mut Window, &mut App)>;
/// Borrowed exact field values, valid only during submission.
pub struct AttributeValues<'a> {
    /// Attribute name; domain validation remains at the caller.
    pub name: &'a str,
    /// Full multiline value without normalization.
    pub value: AttributeValueEdit<'a>,
    /// Requested protection state.
    pub protected: bool,
}
type AttributeSubmit =
    Box<dyn Fn(AttributeValues<'_>, &mut Window, &mut App) -> Result<Option<Deferred>, FormError>>;
enum Submission {
    Text(Submit),
    Attribute(AttributeSubmit),
}
#[derive(Clone, Copy)]
enum AttributeValueState {
    Concealed,
    Loading { request: u64, unprotect: bool },
    Known { changed: bool },
}
struct AttributeState {
    protected: bool,
    value: AttributeValueState,
    next_reveal: u64,
    reveal: Option<AttributeReveal>,
}

/// A modal field row; the dialog owns its outer inset, and the label focuses the retained control.
pub fn form_row(label: &str, focus: Option<FocusHandle>, value: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .min_h(rems(2.75))
        .gap_4()
        .items_start()
        .font_weight(FontWeight::NORMAL)
        .child(
            div()
                .id(SharedString::from(format!("form-label-{label}")))
                .test_support()
                .w(rems(9.))
                .flex_shrink_0()
                .pt(rems(0.375))
                .text_size(rems(13. / 16.))
                .line_height(rems(1.25))
                .text_color(cx.theme().muted_foreground)
                .child(tr(label))
                .when_some(focus, |label, focus| {
                    label.on_click(move |_, window, cx| focus.focus(window, cx))
                }),
        )
        .child(div().flex_1().min_w_0().child(value))
}
struct TextForm {
    title: &'static str,
    after_save: Option<QuitContinuation>,
    fields: Vec<FormField>,
    submit: Option<Submission>,
    error: Option<FormError>,
    busy: bool,
    closed: bool,
    icon: Option<String>,
    attribute: Option<AttributeState>,
    quality: Option<Entity<crate::password_quality::PasswordQuality>>,
    _subscriptions: Vec<Subscription>,
    _release: Subscription,
}
impl TextForm {
    fn loading(&self) -> bool {
        self.attribute
            .as_ref()
            .is_some_and(|attribute| matches!(attribute.value, AttributeValueState::Loading { .. }))
    }
    fn blocked(&self) -> bool {
        self.busy || self.loading()
    }
    fn reveal_attribute(&mut self, unprotect: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || self.blocked() {
            return;
        }
        let Some(attribute) = &mut self.attribute else {
            return;
        };
        if matches!(attribute.value, AttributeValueState::Known { .. }) {
            if unprotect {
                attribute.protected = false;
            }
            if let Some(field) = self.fields.iter_mut().find(|field| field.label == "value") {
                field.secret = attribute.protected;
                field.revealed = unprotect || !field.revealed;
                field.control.reveal(field.revealed, window, cx);
            }
            cx.notify();
            return;
        }
        let Some(reveal) = &attribute.reveal else {
            self.error = Some(FormError::MissingObject);
            cx.notify();
            return;
        };
        attribute.next_reveal += 1;
        let request = attribute.next_reveal;
        attribute.value = AttributeValueState::Loading { request, unprotect };
        self.error = None;
        let owner = cx.entity().downgrade();
        reveal(
            Box::new(move |result, window, cx| {
                // Read callbacks may complete immediately; return the original form lease first.
                window.defer(cx, move |window, cx| {
                    let _ = owner.update(cx, |owner, cx| {
                        owner.accept_attribute_reveal(request, result, window, cx)
                    });
                });
            }),
            window,
            cx,
        );
        cx.notify();
    }
    fn accept_attribute_reveal(
        &mut self,
        request: u64,
        result: Result<zeroize::Zeroizing<String>, FormError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed {
            return;
        }
        let Some(attribute) = &mut self.attribute else {
            return;
        };
        let AttributeValueState::Loading {
            request: pending,
            unprotect,
        } = attribute.value
        else {
            return;
        };
        if pending != request {
            return;
        }
        attribute.value = AttributeValueState::Concealed;
        match result {
            Ok(value) => {
                if let Some(field) = self.fields.iter_mut().find(|field| field.label == "value") {
                    field.control.install_revealed_value(&value, window, cx);
                    attribute.value = AttributeValueState::Known { changed: false };
                    if unprotect {
                        attribute.protected = false;
                    }
                    field.secret = attribute.protected;
                    field.revealed = true;
                    field.control.reveal(true, window, cx);
                    self.error = None;
                } else {
                    self.error = Some(FormError::MissingObject);
                }
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }
    fn error_field(&self) -> Option<&'static str> {
        let labels = self.fields.iter().map(|field| field.label);
        match self.error? {
            FormError::RequiredName | FormError::DuplicateAttribute => labels
                .clone()
                .find(|label| matches!(*label, "name" | "ui.device_name" | "ui.key")),
            FormError::PasswordConfirmation => labels
                .clone()
                .find(|label| matches!(*label, "confirm_password" | "ui.new_password_confirm")),
            FormError::InvalidNumber => {
                let mut numbers = labels.filter(|label| {
                    matches!(
                        *label,
                        "ui.seconds"
                            | "ui.kdf_seconds"
                            | "ui.attachment_limit"
                            | "ui.total_attachment_limit"
                    )
                });
                let first = numbers.next();
                // Aggregate validation does not identify which numeric control failed.
                numbers.next().is_none().then_some(first).flatten()
            }
            _ => None,
        }
    }
    fn new(
        title: &'static str,
        fields: Vec<(&'static str, String, bool)>,
        submit: Submission,
        icon: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields: Vec<_> = fields
            .into_iter()
            .map(|(label, value, secret)| {
                let attribute_value =
                    label == "value" && matches!(title, "ui.add_attribute" | "ui.edit_attribute");
                let control = if label == "ui.description" && !secret || attribute_value {
                    let input = cx.new(|cx| {
                        let mut state = TextareaState::new(window, cx);
                        state.set_value(value, window, cx);
                        state.set_disabled(attribute_value && secret, cx);
                        state
                    });
                    let hidden = attribute_value.then(|| {
                        cx.new(|cx| {
                            let mut state = TextareaState::new(window, cx);
                            state.set_value("••••••••••••", window, cx);
                            state.set_readonly(true, cx);
                            state
                        })
                    });
                    FormControl::Multiline { input, hidden }
                } else {
                    FormControl::Input(input(&value, secret, window, cx))
                };
                FormField {
                    label,
                    control,
                    secret,
                    revealed: !attribute_value || !secret,
                }
            })
            .collect();
        let quality = (title == "create_db")
            .then(|| cx.new(|_| crate::password_quality::PasswordQuality::default()));
        let subscriptions = fields
            .iter()
            .map(|field| match &field.control {
                FormControl::Input(input) => {
                    let assess = field.label == "password";
                    cx.subscribe(input, move |this, input, event: &InputEvent, cx| {
                        if this.closed {
                            return;
                        }
                        this.error = None;
                        if assess
                            && matches!(event, InputEvent::Change)
                            && let Some(quality) = &this.quality
                        {
                            quality.update(cx, |quality, cx| quality.request(&input, cx));
                        }
                        cx.notify();
                    })
                }
                FormControl::Multiline { input, .. } => {
                    let attribute_value = field.label == "value";
                    cx.subscribe(input, move |this, _, event: &InputEvent, cx| {
                        if this.closed {
                            return;
                        }
                        this.error = None;
                        if attribute_value
                            && matches!(event, InputEvent::Change)
                            && let Some(attribute) = &mut this.attribute
                            && let AttributeValueState::Known { changed } = &mut attribute.value
                        {
                            *changed = true;
                        }
                        cx.notify();
                    })
                }
            })
            .collect();
        Self {
            title,
            after_save: None,
            fields,
            submit: Some(submit),
            error: None,
            busy: false,
            closed: false,
            icon,
            attribute: None,
            quality,
            _subscriptions: subscriptions,
            _release: cx.on_release_in(window, |this, window, cx| this.clear(window, cx)),
        }
    }
    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        self.closed = true;
        self.busy = false;
        self.submit = None;
        self.after_save = None;
        self.error = None;
        self.attribute = None;
        self._subscriptions.clear();
        if let Some(quality) = &self.quality {
            quality.update(cx, |quality, cx| quality.clear(cx));
        }
        for field in &self.fields {
            field.control.clear(window, cx);
        }
    }
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.blocked() || self.closed {
            return false;
        }
        let unchanged = self.attribute.as_ref().is_some_and(|attribute| {
            !matches!(
                attribute.value,
                AttributeValueState::Known { changed: true }
            )
        });
        let values = zeroize::Zeroizing::new(
            self.fields
                .iter()
                .map(|field| {
                    if unchanged && field.label == "value" {
                        String::new()
                    } else {
                        field.control.value(cx)
                    }
                })
                .chain(self.icon.iter().cloned())
                .collect::<Vec<_>>(),
        );
        let result = match self.submit.as_ref() {
            Some(Submission::Text(submit)) => submit(&values, window, cx),
            Some(Submission::Attribute(submit)) => submit(
                AttributeValues {
                    name: &values[0],
                    value: if unchanged {
                        AttributeValueEdit::Unchanged
                    } else {
                        AttributeValueEdit::Replace(&values[1])
                    },
                    protected: self
                        .attribute
                        .as_ref()
                        .is_none_or(|attribute| attribute.protected),
                },
                window,
                cx,
            ),
            None => return false,
        };
        match result {
            Ok(None) => {
                self.clear(window, cx);
                true
            }
            Ok(Some(submit)) => {
                self.busy = true;
                if let Some(quality) = &self.quality {
                    quality.update(cx, |quality, cx| quality.clear(cx));
                }
                // Keep exact input for correction after an error. Erase it only on confirmed success
                // or dismissal; pending controls cannot edit or reveal their retained values.
                let attribute = self.attribute.is_some();
                for field in self
                    .fields
                    .iter_mut()
                    .filter(|field| field.secret || attribute && field.label == "value")
                {
                    if field.secret {
                        field.revealed = false;
                    }
                    field.control.freeze(window, cx);
                }
                let form = cx.entity().downgrade();
                submit(
                    Box::new(move |result, window, cx| {
                        // A validation refusal may complete synchronously inside commit.
                        window.defer(cx, move |window, cx| {
                            let completed = form.update(cx, |form, cx| {
                                if form.closed {
                                    return None;
                                }
                                form.busy = false;
                                form.error = result.err().filter(|e| *e != FormError::Canceled);
                                let continuation = form.after_save.take();
                                if result.is_ok() {
                                    form.clear(window, cx);
                                } else {
                                    for field in &form.fields {
                                        field.control.enable(
                                            field.secret,
                                            field.revealed,
                                            window,
                                            cx,
                                        );
                                    }
                                }
                                cx.notify();
                                Some(continuation)
                            });
                            if let Ok(Some(continuation)) = completed
                                && result.is_ok()
                            {
                                window.close_dialog(cx);
                                if let Some(continue_quit) = continuation {
                                    clear_sensitive(window, cx);
                                    window.close_all_dialogs(cx);
                                    continue_quit(window, cx);
                                }
                            }
                        });
                    }),
                    window,
                    cx,
                );
                cx.notify();
                false
            }
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                false
            }
        }
    }
}
impl Render for TextForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.closed {
            return div().into_any_element();
        }
        let blocked = self.blocked();
        v_flex()
            // Disabled controls can retain selection; the sensitive clipboard wrappers are outer
            // capture handlers, so veto Copy/Cut before they see a frozen editor.
            .capture_action(cx.listener(|this, _: &Copy, _, cx| {
                if this.blocked() || this.closed {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Cut, _, cx| {
                if this.blocked() || this.closed {
                    cx.stop_propagation();
                }
            }))
            .capture_key_down(|_, _, cx| taypeer_desktop_platform::activity(cx))
            .capture_any_mouse_down(|_, _, cx| taypeer_desktop_platform::activity(cx))
            .text_sm()
            .children(self.fields.iter().map(|item| {
                let error = self
                    .error
                    .filter(|_| self.error_field() == Some(item.label));
                let height = if self.title == "create_db" {
                    match item.label {
                        "name" => 3.,
                        "ui.description" => 5.,
                        "password" => 4.625,
                        "confirm_password" => 3.125,
                        "ui.kdf_seconds" => 13.75,
                        _ => 2.75,
                    }
                } else if self.attribute.is_some() && item.label == "value" {
                    5.
                } else {
                    2.75
                };
                let reveal = (self.attribute.is_some() && item.label == "value" && item.secret)
                    .then(|| {
                        Button::new("attribute-reveal")
                            .ghost()
                            .small()
                            .icon(if item.revealed {
                                IconName::EyeOff
                            } else {
                                IconName::Eye
                            })
                            .accessibility_label(tr(if item.revealed { "hide" } else { "show" }))
                            .loading(self.loading())
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.reveal_attribute(false, window, cx);
                            }))
                    });
                div().min_h(rems(height)).child(form_row(
                    item.label,
                    Some(item.control.focus(item.revealed && !blocked, cx)),
                    v_flex()
                        .gap_1()
                        .child(item.render(blocked, error.is_some(), reveal, cx))
                        .when(
                            self.title == "create_db" && item.label == "password",
                            |column| column.children(self.quality.clone()),
                        )
                        .when(
                            self.title == "create_db" && item.label == "ui.kdf_seconds",
                            |column| {
                                column
                                    .child(
                                        div()
                                            .mt_3()
                                            .min_h(rems(3.))
                                            .text_size(rems(13. / 16.))
                                            .line_height(rems(1.25))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(tr("ui.kdf_calibration_hint")),
                                    )
                                    .child(
                                        div()
                                            .mt_6()
                                            .min_h(rems(1.5))
                                            .text_size(rems(13. / 16.))
                                            .line_height(rems(1.25))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(tr("ui.internal_working_copy")),
                                    )
                                    .child(
                                        div()
                                            .mt_8()
                                            .min_h(rems(3.))
                                            .text_size(rems(13. / 16.))
                                            .line_height(rems(1.25))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(tr("ui.password_recovery_hint")),
                                    )
                            },
                        )
                        .when_some(error, |el, error| {
                            el.child(
                                div()
                                    .id(SharedString::from(format!("form-error-{}", item.label)))
                                    .test_support()
                                    .aria_label(tr(error.key()))
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(tr(error.key())),
                            )
                        }),
                    cx,
                ))
            }))
            .when_some(
                self.attribute.as_ref().map(|attribute| attribute.protected),
                |body, protected| {
                    body.child(form_row(
                        "",
                        None,
                        v_flex()
                            .gap_3()
                            .child(
                                Checkbox::new("attribute-protected")
                                    .checked(protected)
                                    .label(tr("ui.protected_value"))
                                    .disabled(blocked)
                                    .on_click(cx.listener(|this, protected: &bool, window, cx| {
                                        if this.blocked() || this.closed {
                                            return;
                                        }
                                        if !*protected {
                                            this.reveal_attribute(true, window, cx);
                                            return;
                                        }
                                        if let Some(attribute) = &mut this.attribute {
                                            attribute.protected = true;
                                        }
                                        this.error = None;
                                        if let Some(field) = this
                                            .fields
                                            .iter_mut()
                                            .find(|field| field.label == "value")
                                        {
                                            field.secret = true;
                                            field.revealed = false;
                                            field.control.reveal(false, window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr("ui.protected_value_hint")),
                            ),
                        cx,
                    ))
                },
            )
            .when(self.title == "ui.image_url", |body| {
                body.min_h(rems(13.5)).child(
                    div()
                        .mt_4()
                        .id("image-url-hint")
                        .test_support()
                        .aria_label(tr("ui.image_url_hint"))
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("ui.image_url_hint")),
                )
            })
            .when_some(self.icon.clone(), |el, selected| {
                el.child(form_row(
                    "ui.icon",
                    None,
                    default_button("group-icon")
                        .icon(icon(&selected))
                        .disabled(blocked)
                        .label(tr("ui.choose_icon"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let form = cx.entity().downgrade();
                            super::icons::choose(
                                this.icon.clone().unwrap_or_default(),
                                move |name, cx| {
                                    // The picker may outlive its form when the workspace locks.
                                    let _ = form.update(cx, |form, cx| {
                                        if form.closed {
                                            return;
                                        }
                                        form.icon = Some(name.into());
                                        cx.notify();
                                    });
                                },
                                window,
                                cx,
                            )
                        })),
                    cx,
                ))
            })
            .when_some(
                self.error.filter(|_| self.error_field().is_none()),
                |el, error| {
                    el.child(
                        div()
                            .id("form-error")
                            .test_support()
                            .aria_label(tr(error.key()))
                            .text_color(cx.theme().danger)
                            .child(tr(error.key())),
                    )
                },
            )
            .into_any_element()
    }
}

/// Open a retained text form; submission owns validation and asynchronous completion.
pub fn text_form(
    title: &'static str,
    fields: Vec<(&'static str, String, bool)>,
    submit: Submit,
    window: &mut Window,
    cx: &mut App,
) {
    text_form_with_icon(title, fields, submit, None, window, cx);
}

/// Open a text form with an explicit icon slot and the same completion contract.
pub fn text_form_with_icon(
    title: &'static str,
    fields: Vec<(&'static str, String, bool)>,
    submit: Submit,
    icon: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let form =
        cx.new(|cx| TextForm::new(title, fields, Submission::Text(submit), icon, window, cx));
    open_form(form, title, window, cx);
}

/// Open the attribute-specific native textarea and protection toggle using the shared form lifetime.
pub fn attribute_form(
    draft: AttributeDraft,
    reveal: Option<AttributeReveal>,
    submit: AttributeSubmit,
    window: &mut Window,
    cx: &mut App,
) {
    let title = if draft.editing {
        "ui.edit_attribute"
    } else {
        "ui.add_attribute"
    };
    let (value, state) = match draft.value {
        AttributeInitialValue::Known(value) => (
            value.to_string(),
            AttributeValueState::Known { changed: false },
        ),
        AttributeInitialValue::Concealed => (String::new(), AttributeValueState::Concealed),
    };
    let form = cx.new(|cx| {
        let mut form = TextForm::new(
            title,
            vec![
                ("ui.key", draft.name, false),
                ("value", value, draft.protected),
            ],
            Submission::Attribute(submit),
            None,
            window,
            cx,
        );
        form.attribute = Some(AttributeState {
            protected: draft.protected,
            value: state,
            next_reveal: 0,
            reveal,
        });
        form
    });
    open_form(form, title, window, cx);
}

fn open_form(form: Entity<TextForm>, title: &'static str, window: &mut Window, cx: &mut App) {
    if !cx.has_global::<OpenForms>() {
        cx.set_global(OpenForms::default());
    }
    cx.global_mut::<OpenForms>().0.push(form.downgrade());
    let first_input = form
        .read(cx)
        .fields
        .first()
        .map(|field| field.control.focus(field.revealed, cx));
    open_modal(window, cx, move |dialog, window, _| {
        let save = form.clone();
        let cancel = form.clone();
        dialog
            .title(tr(title))
            .width(
                window.rem_size()
                    * match title {
                        "create_db" => 45.,
                        "ui.add_attribute" | "ui.edit_attribute" | "ui.image_url" => 42.5,
                        _ => 38.75,
                    },
            )
            .p_6()
            .overlay_closable(false)
            .close_button(false)
            .child(form.clone())
            .footer(form_actions(title))
            .on_ok(move |_, window, cx| save.update(cx, |form, cx| form.commit(window, cx)))
            .on_cancel(move |_, window, cx| cancel_form(cancel.clone(), window, cx))
    });
    // Capture the previous window focus before focusing a newly created form.
    if let Some(focus) = first_input {
        window.defer(cx, move |window, cx| {
            focus.focus(window, cx);
        });
    }
}

fn form_actions(title: &str) -> AnyElement {
    let label = match title {
        "create_db" => "create_db",
        "ui.clone_group" => "ui.clone_group",
        "ui.add_attribute" => "ui.add_attribute",
        "ui.edit_attribute" => "save",
        "ui.image_url" => "ui.load_image",
        "ui.device_name" | "ui.auto_lock" | "ui.clipboard_timeout" | "sync.relay_custom" => "save",
        _ => "ui.confirm",
    };
    h_flex()
        .justify_end()
        .gap_2()
        .child(
            default_button("dialog-cancel")
                .label(tr("cancel"))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(dialog::Cancel), cx)),
        )
        .child(
            Button::new("dialog-confirm")
                .primary()
                .label(tr(label))
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(dialog::Confirm { secondary: false }), cx)
                }),
        )
        .into_any_element()
}

#[cfg(feature = "component-rendering")]
#[derive(Clone, Copy)]
/// Public synthetic retained form layouts, independent of runtime stores.
pub enum FormPreviewCase {
    /// Initial creation controls; both password inputs are empty.
    Database,
    /// Validation error remains beside the required name.
    DatabaseError,
}

#[cfg(feature = "component-rendering")]
/// Mount the real form content and action builder with inert synthetic submission.
pub fn form_preview(case: FormPreviewCase, window: &mut Window, cx: &mut App) -> AnyView {
    struct Preview {
        form: Entity<TextForm>,
    }
    impl Render for Preview {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().px_6().child(self.form.clone())
        }
    }
    let (title, fields, icon) = match case {
        FormPreviewCase::Database | FormPreviewCase::DatabaseError => (
            "create_db",
            vec![
                (
                    "name",
                    if matches!(case, FormPreviewCase::DatabaseError) {
                        String::new()
                    } else {
                        "Рабочая".into()
                    },
                    false,
                ),
                (
                    "ui.description",
                    "Личные проекты и рабочие сервисы".into(),
                    false,
                ),
                ("password", String::new(), true),
                ("confirm_password", String::new(), true),
                ("ui.kdf_seconds", "1.0".into(), false),
            ],
            None,
        ),
    };
    let form = cx.new(|cx| {
        let mut form = TextForm::new(
            title,
            fields,
            Submission::Text(Box::new(|_, _, _| Ok(None))),
            icon,
            window,
            cx,
        );
        if matches!(case, FormPreviewCase::DatabaseError) {
            form.error = Some(FormError::RequiredName);
        }
        form
    });
    cx.new(|_| Preview { form }).into()
}

fn cancel_form(form: Entity<TextForm>, window: &mut Window, cx: &mut App) -> bool {
    form.update(cx, |form, cx| {
        if form.busy {
            return false;
        }
        form.clear(window, cx);
        true
    })
}

/// Revoke retained form editors before the host dismisses dialogs for lock, hide or shutdown.
pub fn clear_sensitive(window: &mut Window, cx: &mut App) {
    let forms: Vec<_> = cx
        .try_global::<OpenForms>()
        .map(|forms| forms.0.iter().filter_map(WeakEntity::upgrade).collect())
        .unwrap_or_default();
    for form in forms {
        form.update(cx, |form, cx| form.clear(window, cx));
    }
    if cx.has_global::<OpenForms>() {
        cx.global_mut::<OpenForms>().0.clear();
    }
}

/// Finish an already submitted security command, then delegate encrypted form flushing.
pub fn request_quit(continue_quit: QuitContinuation, window: &mut Window, cx: &mut App) {
    let form = cx
        .try_global::<OpenForms>()
        .and_then(|forms| forms.0.iter().rev().find_map(WeakEntity::upgrade));
    if let Some(form) = form.filter(|form| window.has_active_dialog(cx) && form.read(cx).busy) {
        form.update(cx, |form, _| form.after_save = Some(continue_quit));
        return;
    }
    clear_sensitive(window, cx);
    window.close_all_dialogs(cx);
    continue_quit(window, cx);
}
