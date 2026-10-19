//! Device preferences and authenticated shared database settings.

use crate::preferences::{FONT_SIZES, Language, ThemePreference};
use crate::{
    appearance::PreferencesStore,
    host::{DatabaseSettingsPage, SettingsHost},
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Size,
        button::*,
        input::{Input, InputEvent, InputGroup, InputState},
        menu::{DropdownMenu, PopupMenuItem},
        select::{Select, SelectEvent, SelectItem, SelectState},
        setting::{SettingField, SettingGroup, SettingItem, SettingPage, Settings},
        switch::Switch,
        *,
    },
    *,
};
use taypeer_ui::FormError;
use taypeer_ui::{forms, style::*};

#[derive(Clone)]
struct SettingChoice {
    key: &'static str,
    label: SharedString,
}
impl SelectItem for SettingChoice {
    type Value = &'static str;
    fn title(&self) -> SharedString {
        self.label.clone()
    }
    fn value(&self) -> &Self::Value {
        &self.key
    }
}
type SettingSelect = SelectState<Vec<SettingChoice>>;
fn preference_button(id: &'static str, label: &str, value: SharedString) -> Button {
    Button::new(id)
        .outline()
        .with_size(Size::Medium)
        .accessibility_label(tr(label))
        .dropdown_caret(true)
        .label(value)
}
fn select_control(
    state: &Entity<SettingSelect>,
    id: &'static str,
    label: &str,
) -> Select<Vec<SettingChoice>> {
    Select::new(state)
        .id(id)
        .accessibility_label(tr(label))
        .with_size(Size::Medium)
        .w(rems(10.))
}
fn choices(options: &[(&'static str, &'static str)]) -> Vec<SettingChoice> {
    options
        .iter()
        .map(|(key, label)| SettingChoice {
            key,
            label: tr(label),
        })
        .collect()
}
fn select_state(
    options: &[(&'static str, &'static str)],
    selected: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SettingSelect> {
    let index = options
        .iter()
        .position(|(key, _)| *key == selected)
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(choices(options), index, window, cx))
}
const IDLE_CHOICES: &[(&str, &str)] = &[
    ("60", "ui.minute"),
    ("300", "ui.five_minutes"),
    ("900", "ui.fifteen_minutes"),
    ("custom", "ui.custom"),
];
const CLIPBOARD_CHOICES: &[(&str, &str)] = &[
    ("never", "ui.never"),
    ("30", "ui.thirty_seconds"),
    ("60", "ui.minute"),
    ("custom", "ui.custom"),
];
const RELAY_CHOICES: &[(&str, &str)] = &[
    ("public", "sync.relay_public"),
    ("off", "sync.relay_off"),
    ("custom", "sync.relay_custom"),
];
fn idle_choice(seconds: u32) -> &'static str {
    match seconds {
        60 => "60",
        300 => "300",
        900 => "900",
        _ => "custom",
    }
}
fn clipboard_choice(seconds: Option<u32>) -> &'static str {
    match seconds {
        None => "never",
        Some(30) => "30",
        Some(60) => "60",
        _ => "custom",
    }
}
fn relay_choice(relay: &crate::local_settings::RelayPreference) -> &'static str {
    match relay {
        crate::local_settings::RelayPreference::Public => "public",
        crate::local_settings::RelayPreference::Disabled => "off",
        crate::local_settings::RelayPreference::Custom(_) => "custom",
    }
}
/// Device settings presentation; the database feature supplies its own content slot.
pub struct SettingsView<H: SettingsHost, D: DatabaseSettingsPage> {
    store: Entity<H>,
    preferences: Entity<PreferencesStore>,
    database: Entity<D>,
    device_name: Entity<InputState>,
    device_name_dirty: bool,
    device_name_pending: bool,
    device_name_error: Option<FormError>,
    idle: Entity<SettingSelect>,
    clipboard: Entity<SettingSelect>,
    relay: Entity<SettingSelect>,
    _subscriptions: Vec<Subscription>,
}
impl<H: SettingsHost, D: DatabaseSettingsPage> SettingsView<H, D> {
    fn refresh_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.store.read(cx);
        let local = state.local(cx).clone();
        let idle = state.idle_seconds(cx);
        if !self.device_name_dirty && !self.device_name_pending {
            self.device_name.update(cx, |input, cx| {
                input.set_value(local.device_name.clone(), window, cx)
            });
        }
        let idle_key = idle_choice(idle);
        let clipboard_key = clipboard_choice(local.clipboard_seconds);
        let relay_key = relay_choice(&local.relay);
        for (state, items, key) in [
            (&self.idle, IDLE_CHOICES, idle_key),
            (&self.clipboard, CLIPBOARD_CHOICES, clipboard_key),
            (&self.relay, RELAY_CHOICES, relay_key),
        ] {
            state.update(cx, |state, cx| {
                state.set_items(choices(items), window, cx);
                state.set_selected_value(&key, window, cx);
            });
        }
    }
    fn commit_device_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.device_name_dirty
            || self.device_name_pending
            || self.store.read(cx).settings_busy(cx)
        {
            return;
        }
        let value = self.device_name.read(cx).value().to_string();
        if let Err(error) = taypeer_ui::require_name(&value) {
            self.device_name_error = Some(error);
            cx.notify();
            return;
        }
        let mut candidate = self.store.read(cx).local(cx).clone();
        if candidate.device_name == value {
            self.device_name_dirty = false;
            return;
        }
        candidate.device_name = value;
        self.device_name_pending = true;
        self.device_name_error = None;
        let view = cx.entity().downgrade();
        self.store.update(cx, |store, cx| {
            store.save_local_form(
                candidate,
                Box::new(move |result, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.device_name_pending = false;
                        this.device_name_error = result.err();
                        if result.is_ok() {
                            this.device_name_dirty = false;
                        }
                        cx.notify();
                    });
                }),
                window,
                cx,
            )
        });
        cx.notify();
    }
    fn custom_relay(&self, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &self.store.read(cx).local(cx).relay {
            crate::local_settings::RelayPreference::Custom(url) => url.clone(),
            _ => String::new(),
        };
        let store = self.store.clone();
        forms::text_form(
            "sync.relay_custom",
            vec![("sync.relay_url", value, false)],
            Box::new(move |values, _, _| {
                let relay = crate::local_settings::RelayPreference::Custom(values[0].clone());
                relay.setting().map_err(FormError::Runtime)?;
                let store = store.clone();
                Ok(Some(Box::new(move |done, _, cx| {
                    store.update(cx, |s, cx| s.set_relay(relay, Some(done), cx))
                })))
            }),
            window,
            cx,
        );
    }
    /// Retain settings controls and subscriptions; the host owns requested changes.
    pub fn new(
        store: Entity<H>,
        preferences: Entity<PreferencesStore>,
        database: Entity<D>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = store.read(cx).local(cx).device_name.clone();
        let idle_key = idle_choice(store.read(cx).idle_seconds(cx));
        let clipboard_key = clipboard_choice(store.read(cx).local(cx).clipboard_seconds);
        let relay_key = relay_choice(&store.read(cx).local(cx).relay);
        let device_name = input(&name, false, window, cx);
        let idle = select_state(IDLE_CHOICES, idle_key, window, cx);
        let clipboard = select_state(CLIPBOARD_CHOICES, clipboard_key, window, cx);
        let relay = select_state(RELAY_CHOICES, relay_key, window, cx);
        let subscriptions = vec![
            cx.observe(&database, |_, _, cx| cx.notify()),
            cx.observe_in(&store, window, |this, _, window, cx| {
                this.refresh_controls(window, cx);
                cx.notify();
            }),
            cx.observe_in(&preferences, window, |this, _, window, cx| {
                this.refresh_controls(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &device_name,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.device_name_dirty = true;
                        // A required-name error stays beside an incomplete correction.
                        if taypeer_ui::require_name(input.read(cx).value().as_str()).is_ok() {
                            this.device_name_error = None;
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter {
                        secondary: false,
                        shift: false,
                    }
                    | InputEvent::Blur => this.commit_device_name(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &idle,
                window,
                |this, _, event: &SelectEvent<Vec<SettingChoice>>, window, cx| match event {
                    SelectEvent::Confirm(Some("custom")) => {
                        this.refresh_controls(window, cx);
                        this.interval(false, window, cx);
                    }
                    SelectEvent::Confirm(Some(key)) => {
                        if let Ok(seconds) = key.parse() {
                            this.store
                                .update(cx, |store, cx| store.set_idle(seconds, cx));
                        }
                    }
                    SelectEvent::Confirm(None) => {}
                },
            ),
            cx.subscribe_in(
                &clipboard,
                window,
                |this, _, event: &SelectEvent<Vec<SettingChoice>>, window, cx| match event {
                    SelectEvent::Confirm(Some("custom")) => {
                        this.refresh_controls(window, cx);
                        this.interval(true, window, cx);
                    }
                    SelectEvent::Confirm(Some(key)) => {
                        let mut candidate = this.store.read(cx).local(cx).clone();
                        candidate.clipboard_seconds = if *key == "never" {
                            None
                        } else {
                            key.parse().ok()
                        };
                        this.store
                            .update(cx, |store, cx| store.save_local(candidate, cx));
                    }
                    SelectEvent::Confirm(None) => {}
                },
            ),
            cx.subscribe_in(
                &relay,
                window,
                |this, _, event: &SelectEvent<Vec<SettingChoice>>, window, cx| match event {
                    SelectEvent::Confirm(Some("custom")) => {
                        this.refresh_controls(window, cx);
                        this.custom_relay(window, cx);
                    }
                    SelectEvent::Confirm(Some(key)) => {
                        let choice = if *key == "off" {
                            crate::local_settings::RelayPreference::Disabled
                        } else {
                            crate::local_settings::RelayPreference::Public
                        };
                        this.store
                            .update(cx, |store, cx| store.set_relay(choice, None, cx));
                    }
                    SelectEvent::Confirm(None) => {}
                },
            ),
        ];
        Self {
            store,
            preferences,
            database,
            device_name,
            device_name_dirty: false,
            device_name_pending: false,
            device_name_error: None,
            idle,
            clipboard,
            relay,
            _subscriptions: subscriptions,
        }
    }
    fn setting(
        &self,
        label: &'static str,
        render: fn(&Self, &mut Window, &mut Context<Self>) -> AnyElement,
        cx: &Context<Self>,
    ) -> SettingItem {
        let view = cx.entity().downgrade();
        SettingItem::new(
            tr(label),
            SettingField::render(move |_, window, cx| {
                view.update(cx, |this, cx| render(this, window, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            }),
        )
    }
    fn device_name_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .w(rems(20.))
            .max_w_full()
            .gap_1()
            .child(
                InputGroup::new("device-name-group")
                    .invalid(self.device_name_error.is_some())
                    .input(
                        Input::new(&self.device_name)
                            .id("device-name")
                            .aria_label(tr("ui.device_name"))
                            .disabled(
                                self.store.read(cx).settings_busy(cx) || self.device_name_pending,
                            ),
                    ),
            )
            .when_some(self.device_name_error, |el, error| {
                el.child(
                    div()
                        .id("device-name-error")
                        .test_support()
                        .aria_label(tr(error.key()))
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(tr(error.key())),
                )
            })
            .into_any_element()
    }
    fn language_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let language = self.preferences.read(cx).values().language;
        let preferences = self.preferences.clone();
        preference_button("language", "language", language.label().into())
            .dropdown_menu(move |mut menu, _, _| {
                for language in Language::ALL {
                    let target = preferences.clone();
                    menu = menu.item(PopupMenuItem::new(language.label()).on_click(
                        move |_, window, cx| {
                            target.update(cx, |prefs, cx| prefs.set_language(language, window, cx))
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }
    fn theme_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.preferences.read(cx).values().theme;
        let preferences = self.preferences.clone();
        preference_button("theme", "theme", tr(theme.key()))
            .dropdown_menu(move |mut menu, _, _| {
                for theme in ThemePreference::ALL {
                    let target = preferences.clone();
                    menu = menu.item(PopupMenuItem::new(tr(theme.key())).on_click(
                        move |_, window, cx| {
                            target.update(cx, |prefs, cx| prefs.set_theme(theme, window, cx))
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }
    fn font_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let size = self.preferences.read(cx).values().font_size;
        let preferences = self.preferences.clone();
        preference_button("font-size", "font", size.to_string().into())
            .dropdown_menu(move |mut menu, _, _| {
                for size in FONT_SIZES {
                    let target = preferences.clone();
                    menu = menu.item(PopupMenuItem::new(size.to_string()).on_click(
                        move |_, window, cx| {
                            target.update(cx, |prefs, cx| prefs.set_font(size, window, cx))
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }
    fn idle_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        select_control(&self.idle, "autolock", "ui.auto_lock")
            .disabled(self.store.read(cx).settings_busy(cx))
            .into_any_element()
    }
    fn clipboard_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        select_control(&self.clipboard, "clipboard-timeout", "ui.clipboard_timeout")
            .disabled(self.store.read(cx).settings_busy(cx))
            .into_any_element()
    }
    fn biometric_control(&self, _: &mut Window, _: &mut Context<Self>) -> AnyElement {
        Switch::new("biometric")
            .checked(false)
            .disabled(true)
            .accessibility_label(tr("ui.touch_id"))
            .into_any_element()
    }
    fn relay_control(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        select_control(&self.relay, "relay", "ui.relay")
            .disabled(
                self.store.read(cx).settings_busy(cx) || self.store.read(cx).exchange_busy(cx),
            )
            .into_any_element()
    }
    fn page(&self, title: &'static str) -> SettingPage {
        SettingPage::new(tr(title)).resettable(false)
    }
    fn device_page(&self, cx: &Context<Self>) -> SettingPage {
        let mut protection = SettingGroup::new()
            .title(tr("ui.protection"))
            .item(self.setting("ui.auto_lock", Self::idle_control, cx))
            .item(self.setting("ui.clipboard_timeout", Self::clipboard_control, cx));
        if cfg!(target_os = "macos") {
            protection = protection.item(
                self.setting("ui.touch_id", Self::biometric_control, cx)
                    .description(tr("ui.touch_id_unavailable")),
            );
        }
        let mut device = SettingGroup::new()
            .title(tr("ui.device"))
            .item(self.setting("ui.device_name", Self::device_name_control, cx));
        if let Some(error) = self.preferences.read(cx).error() {
            device = device.item(
                SettingItem::render(move |_, _, cx| {
                    div().text_color(cx.theme().danger).child(tr(error))
                })
                .keywords([tr("settings")]),
            );
        }
        self.page("ui.device")
            .icon(icon("monitor"))
            .description(tr("ui.device_settings_description"))
            .default_open(true)
            .groups([
                device,
                SettingGroup::new()
                    .title(tr("ui.settings_appearance"))
                    .item(self.setting("language", Self::language_control, cx))
                    .item(self.setting("theme", Self::theme_control, cx))
                    .item(self.setting("font", Self::font_control, cx)),
                protection,
                SettingGroup::new().title(tr("ui.connection")).item(
                    self.setting("ui.relay", Self::relay_control, cx)
                        .description(tr("ui.relay_hint")),
                ),
            ])
    }
    fn interval(&self, clipboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let initial = if clipboard {
            self.store
                .read(cx)
                .local(cx)
                .clipboard_seconds
                .unwrap_or(30)
        } else {
            self.store.read(cx).idle_seconds(cx)
        };
        let store = self.store.clone();
        forms::text_form(
            if clipboard {
                "ui.clipboard_timeout"
            } else {
                "ui.auto_lock"
            },
            vec![("ui.seconds", initial.to_string(), false)],
            Box::new(move |values, _, _| {
                let seconds = values[0]
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(FormError::InvalidNumber)?;
                let store = store.clone();
                Ok(Some(Box::new(move |done, window, cx| {
                    store.update(cx, |store, cx| {
                        if clipboard {
                            let mut local = store.local(cx).clone();
                            local.clipboard_seconds = Some(seconds);
                            store.save_local_form(local, done, window, cx);
                        } else {
                            store.set_idle_form(seconds, done, window, cx);
                        }
                    })
                })))
            }),
            window,
            cx,
        );
    }
}
impl<H: SettingsHost, D: DatabaseSettingsPage> Render for SettingsView<H, D> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = self.preferences.read(cx).values().language;
        let database = self
            .database
            .update(cx, |database, cx| database.settings_page(cx));
        let has_database = database.is_some();
        let database = database.map(|page| page.resettable(false));
        // A revoked database must also clear its native search and page selection.
        let settings_id = SharedString::from(format!(
            "desktop-settings-{}-{has_database}",
            language.code()
        ));
        div()
            .id("settings-view")
            .test_support()
            .size_full()
            .relative()
            .child(
                Settings::new(settings_id)
                    .sidebar_width(px(250.))
                    .with_size(Size::Medium)
                    .with_group_variant(group_box::GroupBoxVariant::Outline)
                    .pages(std::iter::once(self.device_page(cx)).chain(database)),
            )
            .child(div().absolute().top_3().right_4().child(
                icon_button("close-settings", "x", "close").on_click(cx.listener(
                    |this, _, _, cx| {
                        this.store.update(cx, |store, cx| store.settings(cx));
                    },
                )),
            ))
    }
}

#[cfg(feature = "component-rendering")]
/// Retain the real device-settings screen with public state and no runtime or file destination.
pub fn settings_preview(window: &mut Window, cx: &mut App) -> AnyView {
    struct PreviewHost(Entity<crate::local_settings::LocalSettings>);
    impl SettingsHost for PreviewHost {
        fn local<'a>(&self, cx: &'a App) -> &'a crate::local_settings::LocalSettings {
            self.0.read(cx)
        }
        fn idle_seconds(&self, _: &App) -> u32 {
            300
        }
        fn settings_busy(&self, _: &App) -> bool {
            false
        }
        fn exchange_busy(&self, _: &App) -> bool {
            false
        }
        fn set_idle(&mut self, _: u32, _: &mut Context<Self>) {}
        fn save_local(&mut self, _: crate::local_settings::LocalSettings, _: &mut Context<Self>) {}
        fn save_local_form(
            &mut self,
            _: crate::local_settings::LocalSettings,
            done: forms::Done,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            done(Err(FormError::Canceled), window, cx);
        }
        fn set_idle_form(
            &mut self,
            _: u32,
            done: forms::Done,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            done(Err(FormError::Canceled), window, cx);
        }
        fn set_relay(
            &mut self,
            _: crate::local_settings::RelayPreference,
            _: Option<forms::Done>,
            _: &mut Context<Self>,
        ) {
        }
        fn settings(&mut self, _: &mut Context<Self>) {}
    }
    struct DatabaseSlot;
    impl DatabaseSettingsPage for DatabaseSlot {
        fn settings_page(&self, _: &mut Context<Self>) -> Option<SettingPage> {
            Some(
                SettingPage::new(tr("ui.database"))
                    .icon(icon("database"))
                    .group(SettingGroup::new().title(tr("ui.database_info")).item(
                        SettingItem::render(|_, _, _| div()).keywords([tr("ui.database_info")]),
                    )),
            )
        }
    }
    let local = crate::local_settings::LocalSettings {
        device_name: "MacBook Pro".into(),
        ..Default::default()
    };
    let local = cx.new(|_| local);
    let host = cx.new(|_| PreviewHost(local));
    let values = crate::preferences::Preferences {
        language: if rust_i18n::locale().starts_with("ru") {
            Language::Russian
        } else {
            Language::English
        },
        theme: ThemePreference::System,
        font_size: f32::from(window.rem_size()).round() as u8,
        ..Default::default()
    };
    let preferences = cx.new(|cx| PreferencesStore::preview(values, cx));
    let database = cx.new(|_| DatabaseSlot);
    cx.new(|cx| SettingsView::new(host, preferences, database, window, cx))
        .into()
}
