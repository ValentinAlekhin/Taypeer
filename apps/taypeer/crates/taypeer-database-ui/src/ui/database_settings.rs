//! Authenticated database settings, separate from device preferences.
use super::{forms, style::*, workspace::WorkspaceStore};
use crate::ui_state::*;
use gpui_kit::{
    component::{
        setting::{SettingField, SettingGroup, SettingItem, SettingPage},
        *,
    },
    *,
};
use taypeer_settings_ui::host::DatabaseSettingsPage;

#[derive(Clone)]
struct PageTarget {
    database: DatabaseId,
    epoch: u64,
}
#[derive(Clone, Copy)]
enum DatabaseAction {
    Metadata,
    History,
    Protection,
    RotatePassword,
    Devices,
    Trash,
}
impl DatabaseAction {
    fn control(self) -> (&'static str, &'static str) {
        match self {
            Self::Metadata => ("database-info", "ui.database_info"),
            Self::History => ("database-history", "ui.database_history"),
            Self::Protection => ("protection", "ui.protection"),
            Self::RotatePassword => ("change-password", "ui.change_master_password"),
            Self::Devices => ("devices", "ui.devices"),
            Self::Trash => ("settings-trash", "ui.trash"),
        }
    }
    fn allowed(self, database: &Database) -> bool {
        match self {
            Self::Metadata => database.writable,
            Self::History | Self::Devices | Self::Trash => true,
            Self::Protection | Self::RotatePassword => database.managing,
        }
    }
}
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
    fn current_database<'a>(&self, target: &PageTarget, cx: &'a App) -> Option<&'a Database> {
        let state = self.store.read(cx);
        if !state.is_unlocked()
            || state.selected_database() != Some(&target.database)
            || state.secret_epoch() != target.epoch
            || state
                .connection()
                .is_none_or(|connection| !connection.control.is_open())
        {
            return None;
        }
        state.catalog().read(cx).database(&target.database)
    }
    fn readonly_item(
        &self,
        target: PageTarget,
        label: &'static str,
        id: &'static str,
        value: fn(&Database) -> String,
        cx: &Context<Self>,
    ) -> SettingItem {
        let view = cx.entity().downgrade();
        SettingItem::new(
            tr(label),
            SettingField::render(move |_, _, cx| {
                let text = view
                    .read_with(cx, |this, cx| this.current_database(&target, cx).map(value))
                    .ok()
                    .flatten();
                match text {
                    Some(text) => div()
                        .id(id)
                        .test_support()
                        .aria_label(text.clone())
                        .max_w_64()
                        .truncate()
                        .child(text)
                        .into_any_element(),
                    None => div().into_any_element(),
                }
            }),
        )
    }
    fn action_item(
        &self,
        target: PageTarget,
        action: DatabaseAction,
        cx: &Context<Self>,
    ) -> SettingItem {
        let view = cx.entity().downgrade();
        let (_, label) = action.control();
        SettingItem::new(
            tr(label),
            SettingField::render(move |_, _, cx| {
                view.update(cx, |this, cx| {
                    this.action_control(target.clone(), action, cx)
                })
                .unwrap_or_else(|_| div().into_any_element())
            }),
        )
    }
    fn action_control(
        &self,
        target: PageTarget,
        action: DatabaseAction,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(database) = self.current_database(&target, cx) else {
            return div().into_any_element();
        };
        let (id, label) = action.control();
        default_button(id)
            .label(tr(label))
            .disabled(!action.allowed(database))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this
                    .current_database(&target, cx)
                    .is_none_or(|database| !action.allowed(database))
                {
                    return;
                }
                match action {
                    DatabaseAction::Metadata => forms::database(
                        this.store.clone(),
                        Some(target.database.clone()),
                        window,
                        cx,
                    ),
                    DatabaseAction::History => this
                        .store
                        .update(cx, |store, cx| store.metadata_history(None, cx)),
                    DatabaseAction::Protection => this.protection(window, cx),
                    DatabaseAction::RotatePassword => this
                        .store
                        .update(cx, |store, cx| store.open_password_rotation(window, cx)),
                    DatabaseAction::Devices => this.store.update(cx, |store, cx| {
                        store.navigate(Destination::Devices, window, cx)
                    }),
                    DatabaseAction::Trash => this.store.update(cx, |store, cx| {
                        store.navigate(Destination::Trash, window, cx)
                    }),
                }
            }))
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
impl DatabaseSettingsPage for DatabaseSettings {
    fn settings_page(&self, cx: &mut Context<Self>) -> Option<SettingPage> {
        let state = self.store.read(cx);
        let id = state.selected_database()?;
        let target = PageTarget {
            database: id.clone(),
            epoch: state.secret_epoch(),
        };
        let database = self.current_database(&target, cx)?;
        let name = self.readonly_item(
            target.clone(),
            "name",
            "database-name",
            |database| database.name.clone(),
            cx,
        );
        let general = SettingGroup::new()
            .title(tr("ui.database_info"))
            .item(if database.metadata_conflict {
                name.description(tr("ui.history_alternatives"))
            } else {
                name
            })
            .item(self.readonly_item(
                target.clone(),
                "ui.description",
                "database-description",
                |database| database.description.clone().unwrap_or_default(),
                cx,
            ))
            .item(self.readonly_item(
                target.clone(),
                "ui.storage",
                "database-storage",
                |database| database.path.to_string_lossy().into_owned(),
                cx,
            ))
            .item(self.action_item(target.clone(), DatabaseAction::Metadata, cx))
            .item(self.action_item(target.clone(), DatabaseAction::History, cx));
        let warning_view = cx.entity().downgrade();
        let warning_target = target.clone();
        let protection = SettingGroup::new()
            .title(tr("ui.protection"))
            .item(self.action_item(target.clone(), DatabaseAction::Protection, cx))
            .item(self.action_item(target.clone(), DatabaseAction::RotatePassword, cx))
            .item(self.readonly_item(
                target.clone(),
                "ui.kdf_seconds",
                "target-kdf",
                |database| format!("{:.3}", f64::from(database.policy.kdf_target_ms()) / 1000.),
                cx,
            ))
            .item(self.readonly_item(
                target.clone(),
                "ui.kdf_actual",
                "actual-kdf",
                |database| {
                    database
                        .protection
                        .as_ref()
                        .and_then(|protection| protection.password_derivation_ms)
                        .map_or_else(|| "—".into(), |ms| format!("{:.3}", ms as f64 / 1000.))
                },
                cx,
            ))
            .item(self.readonly_item(
                target.clone(),
                "ui.attachment_limit",
                "attachment-limit",
                |database| format!("{} MiB", database.policy.attachment_bytes() / (1024 * 1024)),
                cx,
            ))
            .item(self.readonly_item(
                target.clone(),
                "ui.attachment_usage",
                "attachment-usage",
                |database| {
                    database.usage.as_ref().map_or_else(
                        || "—".into(),
                        |usage| {
                            format!(
                                "{} / {}",
                                file_size(usage.attachment_bytes),
                                file_size(usage.attachment_limit)
                            )
                        },
                    )
                },
                cx,
            ))
            .item(self.readonly_item(
                target.clone(),
                "ui.total_attachment_limit",
                "total-attachment-limit",
                |database| {
                    format!(
                        "{} MiB",
                        database.policy.total_attachment_bytes() / (1024 * 1024)
                    )
                },
                cx,
            ))
            .footer(move |_, cx| {
                let over_limit = warning_view
                    .read_with(cx, |this, cx| {
                        this.current_database(&warning_target, cx)
                            .and_then(|database| database.usage.as_ref())
                            .is_some_and(|usage| usage.over_limit)
                    })
                    .unwrap_or(false);
                if over_limit {
                    div()
                        .id("attachment-quota-exceeded")
                        .test_support()
                        .aria_label(tr("ui.attachment_quota_exceeded"))
                        .text_color(cx.theme().warning)
                        .child(tr("ui.attachment_quota_exceeded"))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }
            });
        let access = SettingGroup::new()
            .title(tr("ui.devices_access"))
            .item(self.readonly_item(
                target.clone(),
                "ui.managing_device",
                "database-managing-device",
                |database| {
                    tr(if database.managing {
                        "ui.this_device"
                    } else {
                        "ui.another_device"
                    })
                    .to_string()
                },
                cx,
            ))
            .item(self.action_item(target.clone(), DatabaseAction::Devices, cx));
        let data = SettingGroup::new()
            .title(tr("ui.database_data"))
            .item(self.action_item(target, DatabaseAction::Trash, cx));
        Some(
            SettingPage::new(tr("ui.database"))
                .description(database.name.clone())
                .icon(icon("database"))
                .resettable(false)
                .groups([general, protection, access, data]),
        )
    }
}
