//! Authenticated database settings, separate from device preferences.
use super::{forms, style::*, workspace::WorkspaceStore};
use crate::ui_state::*;
use gpui_kit::{component::*, prelude::FluentBuilder, *};
/// Database-owned settings slot embedded by the device settings view.
pub struct DatabaseSettings {
    store: Entity<WorkspaceStore>,
    _subscription: Subscription,
}
impl DatabaseSettings {
    /// Observe database metadata and policy for this slot lifetime.
    pub fn new(store: Entity<WorkspaceStore>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            _subscription: subscription,
        }
    }
    fn database(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.store.read(cx);
        if !state.state().is_unlocked() {
            return empty("ui.settings_locked", cx);
        }
        let Some(id) = state.state().database.as_ref() else {
            return empty("ui.settings_locked", cx);
        };
        let Some(database) = state.catalog().read(cx).database(id) else {
            return empty("ui.settings_locked", cx);
        };
        let id = id.clone();
        let policy = database.policy;
        let actual_kdf = database
            .protection
            .as_ref()
            .and_then(|protection| protection.password_derivation_ms)
            .map_or_else(|| "—".into(), |ms| format!("{:.3}", ms as f64 / 1000.));
        let attachment_usage = database.usage.as_ref().map_or_else(
            || "—".into(),
            |usage| {
                format!(
                    "{} / {}",
                    file_size(usage.attachment_bytes),
                    file_size(usage.attachment_limit)
                )
            },
        );
        v_flex()
            .pt_4()
            .pb_4()
            .max_w(rems(58.))
            .text_size(rems(13. / 16.))
            .child(row(
                "name",
                div()
                    .id("database-name")
                    .test_support()
                    .aria_label(database.name.clone())
                    .child(database.name.clone()),
                cx,
            ))
            .child(row(
                "ui.description",
                div()
                    .id("database-description")
                    .test_support()
                    .aria_label(database.description.clone().unwrap_or_default())
                    .child(database.description.clone().unwrap_or_default()),
                cx,
            ))
            .when(database.metadata_conflict, |el| {
                el.child(
                    div()
                        .px_6()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("ui.history_alternatives")),
                )
            })
            .child(row(
                "ui.storage",
                database.path.to_string_lossy().into_owned(),
                cx,
            ))
            .child(row(
                "ui.managing_device",
                tr(if database.managing {
                    "ui.this_device"
                } else {
                    "ui.another_device"
                }),
                cx,
            ))
            .child(
                h_flex()
                    .px_6()
                    .py_4()
                    .gap_2()
                    .child(
                        default_button("database-info")
                            .label(tr("ui.database_info"))
                            .disabled(!database.writable)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                forms::database(this.store.clone(), Some(id.clone()), window, cx)
                            })),
                    )
                    .child(
                        default_button("database-history")
                            .label(tr("ui.database_history"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.store
                                    .update(cx, |store, cx| store.metadata_history(None, cx))
                            })),
                    )
                    .child(
                        default_button("protection")
                            .label(tr("ui.protection"))
                            .disabled(!database.managing)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.protection(window, cx)),
                            ),
                    ),
            )
            .child(row(
                "ui.kdf_seconds",
                format!("{:.3}", f64::from(policy.kdf_target_ms()) / 1000.),
                cx,
            ))
            .child(row(
                "ui.kdf_actual",
                div()
                    .id("actual-kdf")
                    .test_support()
                    .aria_label(actual_kdf.clone())
                    .child(actual_kdf),
                cx,
            ))
            .child(row(
                "ui.attachment_limit",
                format!("{} MiB", policy.attachment_bytes() / (1024 * 1024)),
                cx,
            ))
            .child(row(
                "ui.attachment_usage",
                div()
                    .id("attachment-usage")
                    .test_support()
                    .aria_label(attachment_usage.clone())
                    .child(attachment_usage),
                cx,
            ))
            .child(row(
                "ui.total_attachment_limit",
                format!("{} MiB", policy.total_attachment_bytes() / (1024 * 1024)),
                cx,
            ))
            .when(
                database
                    .usage
                    .as_ref()
                    .is_some_and(|usage| usage.over_limit),
                |el| {
                    el.child(
                        div()
                            .id("attachment-quota-exceeded")
                            .test_support()
                            .aria_label(tr("ui.attachment_quota_exceeded"))
                            .px_6()
                            .pt_2()
                            .text_color(cx.theme().warning)
                            .child(tr("ui.attachment_quota_exceeded")),
                    )
                },
            )
            .into_any_element()
    }
    fn protection(&self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.store.read(cx);
        let Some(connection) = state.connection().cloned() else {
            return;
        };
        let Some(database) = state.catalog().read(cx).database(&connection.database) else {
            return;
        };
        let policy = database.policy;
        let Ok(operation) = taypeer_services::new_operation_id()
            .map(|id| taypeer_trust::Digest::of(id.as_str().as_bytes()))
        else {
            return;
        };
        let store = self.store.clone();
        forms::text_form(
            "ui.protection",
            vec![
                (
                    "ui.kdf_seconds",
                    format!("{:.3}", f64::from(policy.kdf_target_ms()) / 1000.),
                    false,
                ),
                (
                    "ui.attachment_limit",
                    (policy.attachment_bytes() / (1024 * 1024)).to_string(),
                    false,
                ),
                (
                    "ui.total_attachment_limit",
                    (policy.total_attachment_bytes() / (1024 * 1024)).to_string(),
                    false,
                ),
                ("password", String::new(), true),
            ],
            Box::new(move |values, _, _| {
                let seconds: f64 = values[0].parse().map_err(|_| FormError::InvalidNumber)?;
                if !seconds.is_finite() || !(0.5..=5.).contains(&seconds) {
                    return Err(FormError::InvalidNumber);
                }
                let bytes = |value: &str| {
                    value
                        .parse::<u64>()
                        .ok()
                        .and_then(|n| n.checked_mul(1024 * 1024))
                        .ok_or(FormError::InvalidNumber)
                };
                let updated = taypeer_core::DatabasePolicy::new(
                    bytes(&values[1])?,
                    bytes(&values[2])?,
                    (seconds * 1000.).round() as u32,
                )
                .map_err(|_| FormError::InvalidNumber)?;
                let password = (policy.kdf_target_ms() != updated.kdf_target_ms())
                    .then(|| zeroize::Zeroizing::new(values[3].as_bytes().to_vec()));
                let ticket = connection.command::<serde_json::Value>(
                    taypeer_runtime::Command::SetDatabasePolicy {
                        operation,
                        policy: updated,
                        password,
                    },
                );
                let store = store.clone();
                Ok(Some(Box::new(move |done, _, cx| {
                    store.update(cx, |store, _| {
                        store.watch(ticket, move |store, result, window, cx| {
                            let result = result.map(|_| ()).map_err(FormError::Runtime);
                            if result.is_ok() {
                                store.refresh(cx);
                            }
                            done(result, window, cx);
                        })
                    });
                })))
            }),
            window,
            cx,
        );
    }
}
impl Render for DatabaseSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.database(cx)
    }
}
