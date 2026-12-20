// Exercise the real Settings sidebar, native search, and protected database slot.
use super::*;
use gpui_kit::InputEvent;

fn search(app: &mut Session, text: &str) {
    app.update(|window, cx| {
        window.within("settings-sidebar").click("input-state", cx);
        window.press(taypeer_desktop_platform::primary_shortcut!("a"), cx);
        if text.is_empty() {
            window.press("backspace", cx);
        } else {
            window.input(text, cx);
        }
    });
    app.pump();
}

pub(super) fn settings_sidebar_search_and_locked_access() {
    for (width, height) in [(1100., 720.), (1320., 820.)] {
        let directory = tempfile::tempdir().unwrap();
        let russian = width == 1320.;
        if russian {
            std::fs::write(
                directory.path().join("preferences.toml"),
                "language = \"ru\"\ntheme = \"system\"\nfont_size = 16\ngroup_width = 224\nentry_width = 520\n",
            )
            .unwrap();
        }
        let font_query = if russian { "Размер" } else { "Font" };
        let mut app = Session::with_viewport(
            directory.path(),
            Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
            "settings-layout",
            gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)),
        );
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!(","), cx));
        app.wait("settings sidebar and fields installed", |window, _| {
            window.try_find("0-0").is_some() && window.try_find("font-size").is_some()
        });
        app.update(|window, _| {
            let page = window.find("0-0").bounds();
            let name = window.find("device-name").bounds();
            assert_eq!(f32::from(page.origin.x + page.size.width), 238.);
            assert!(name.origin.x > gpui_kit::px(250.));
            assert!(name.origin.x + name.size.width <= gpui_kit::px(width));
            assert!(window.try_find("settings-tabs").is_none());
            assert!(window.try_find("database-name").is_none());
            assert!(window.within("settings-sidebar").try_find("0-1").is_none());
            let search = window.within("settings-sidebar").find("input-state");
            assert!(search.visible() && search.value().is_some());
            assert!(search.bounds().origin.x < gpui_kit::px(250.));
            assert_eq!(
                search.label(),
                Some(if russian {
                    "Поиск настроек"
                } else {
                    "Search settings"
                })
            );
        });
        if cfg!(target_os = "macos") {
            search(&mut app, "Touch ID");
            app.wait("unavailable biometric switch is visible", |window, _| {
                window
                    .try_find("biometric")
                    .is_some_and(|control| control.visible())
            });
            app.update(|window, _| {
                let biometric = window.find("biometric");
                assert_eq!(biometric.role(), Some(gpui_kit::Role::Switch));
                assert_eq!(biometric.checked(), Some(false));
                assert_eq!(biometric.label(), Some("Touch ID"));
            });
            let preferences = std::fs::read(directory.path().join("preferences.toml")).ok();
            click_disabled(&mut app, "biometric");
            app.update(|window, _| {
                let biometric = window.find("biometric");
                assert!(biometric.visible());
                assert_eq!(biometric.checked(), Some(false));
                assert_ne!(biometric.focused(), Some(true));
            });
            assert_eq!(
                std::fs::read(directory.path().join("preferences.toml")).ok(),
                preferences
            );
        }
        search(&mut app, font_query);
        app.wait("native search filters the settings", |window, _| {
            window.try_find("font-size").is_some()
                && window.try_find("device-name").is_none()
                && window.try_find("theme").is_none()
        });
        search(&mut app, "");
        app.wait("clearing search restores device settings", |window, _| {
            window.try_find("device-name").is_some() && window.try_find("theme").is_some()
        });
        search(&mut app, "PUBLIC no matching setting");
        app.wait(
            "no matching settings produces an empty result",
            |window, _| {
                window.try_find("font-size").is_none()
                    && window.try_find("device-name").is_none()
                    && window.try_find("0-0").is_none()
            },
        );
        search(&mut app, "");
        app.wait(
            "clearing no results restores a valid Device page",
            |window, _| {
                window.try_find("theme").is_some() && window.try_find("device-name").is_some()
            },
        );
        if !russian {
            click(&mut app, "language");
            app.update(|window, cx| {
                window.press("up", cx);
                window.press("enter", cx);
            });
            app.wait(
                "open settings localizes the native search after language change",
                |window, _| {
                    window
                        .within("settings-sidebar")
                        .find("input-state")
                        .label()
                        == Some("Поиск настроек")
                        && std::fs::read_to_string(directory.path().join("preferences.toml"))
                            .is_ok_and(|text| text.contains("language = \"ru\""))
                },
            );
            app.update(|window, _| {
                assert!(window.find("device-name").visible());
                assert!(window.find("theme").visible());
            });
        }
        click(&mut app, "theme");
        app.update(|window, cx| {
            window.press("up", cx);
            window.press("enter", cx);
        });
        app.wait("theme choice durably applies without a database", |_, _| {
            std::fs::read_to_string(directory.path().join("preferences.toml"))
                .is_ok_and(|text| text.contains("theme = \"dark\""))
        });
        if app.captures_enabled() {
            app.capture_checkpoint("device-sidebar")
                .expect("public device settings screenshot");
        }
        click(&mut app, "close-settings");
        app.wait("settings returns to welcome", |window, _| {
            window.try_find("welcome-create").is_some()
        });
        let path = create(
            &mut app,
            &directory.path().join(
                "PUBLIC-settings-storage-path-that-must-stay-within-the-native-value-column-at-the-minimum-supported-window-width.taypeer",
            ),
        );
        let saved = std::fs::read(&path).unwrap();
        app.update(|window, _| assert!(window.try_find("devices").is_none()));
        click(&mut app, "settings");
        app.wait(
            "unlocked database exposes its settings page",
            |window, _| {
                window
                    .try_find("close-settings")
                    .is_some_and(|button| button.visible())
                    && window.within("settings-sidebar").try_find("0-1").is_some()
            },
        );
        click(&mut app, "0-1");
        app.wait("database metadata uses the typed page", |window, _| {
            window.try_find("database-name").is_some()
        });
        app.update(|window, _| {
            let storage = window.find("database-storage");
            let bounds = storage.bounds();
            assert_eq!(storage.label(), Some(path.to_string_lossy().as_ref()));
            assert!(bounds.origin.x > gpui_kit::px(250.));
            assert!(bounds.origin.x + bounds.size.width <= gpui_kit::px(width));
        });
        select_database_settings_group(&mut app, "0-1-2");
        click(&mut app, "devices");
        app.wait("Settings opens database devices", |window, _| {
            window.try_find("devices-back-settings").is_some()
                && window.try_find("devices-header").is_some()
                && window.try_find("share-database").is_some()
        });
        click(&mut app, "devices-back-settings");
        app.wait("devices return to Settings", |window, _| {
            window.try_find("settings-view").is_some()
                && window.try_find("close-settings").is_some()
        });
        let actual_query = taypeer_ui::style::tr("ui.kdf_actual").to_string();
        search(&mut app, &actual_query);
        app.wait(
            "database search filters individual native settings",
            |window, _| {
                window.try_find("actual-kdf").is_some()
                    && window.try_find("database-name").is_none()
                    && window.try_find("target-kdf").is_none()
            },
        );
        let font_query = taypeer_ui::style::tr("font").to_string();
        search(&mut app, &font_query);
        app.wait("search from Database selects Device", |window, _| {
            window.try_find("font-size").is_some() && window.try_find("actual-kdf").is_none()
        });
        search(&mut app, &taypeer_ui::style::tr("ui.protection"));
        app.wait("database protection action is visible", |window, _| {
            window
                .try_find("protection")
                .is_some_and(|control| control.visible())
        });
        // Lock between pointer-down and pointer-up on a database-owned callback.
        let position = app.update(|window, cx| {
            let position = window.find("protection").bounds().center();
            window.dispatch_event(
                gpui_kit::MouseDownEvent {
                    button: gpui_kit::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            position
        });
        app.system_lock();
        app.wait("database locked", |window, _| {
            window.try_find("unlock-password").is_some()
        });
        app.update(|window, cx| {
            window.dispatch_event(
                gpui_kit::MouseUpEvent {
                    button: gpui_kit::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
        });
        app.pump();
        click(&mut app, "settings");
        app.wait(
            "locked database still permits device settings",
            |window, _| window.try_find("theme").is_some(),
        );
        app.update(|window, _| {
            assert!(window.within("settings-sidebar").try_find("0-1").is_none());
            assert!(window.try_find("database-name").is_none());
            assert!(window.try_find("database-info").is_none());
            assert!(window.try_find("protection").is_none());
            assert!(window.try_find("actual-kdf").is_none());
            assert!(window.try_find("attachment-usage").is_none());
            assert!(window.try_find("attachment-quota-exceeded").is_none());
            assert_eq!(
                window
                    .within("settings-sidebar")
                    .find("input-state")
                    .value(),
                Some("")
            );
        });
        assert!(app.worker_controls().iter().all(|worker| !worker.is_open()));
        app.assert_capture_safe();
        assert_eq!(std::fs::read(&path).unwrap(), saved);
    }
}
