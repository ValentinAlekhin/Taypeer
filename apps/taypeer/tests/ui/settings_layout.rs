// Exercise the real Settings sidebar, native search, and protected database slot.
use super::*;

fn search_id(window: &gpui_kit::Window) -> gpui_kit::ElementId {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find(|element| {
            element.visible()
                && element.value().is_some()
                && element.bounds().origin.x < gpui_kit::px(250.)
        })
        .and_then(|element| element.path().last().cloned())
        .expect("native settings search input")
}

fn search(app: &mut Session, text: &str) {
    app.update(|window, cx| {
        window.click(search_id(window), cx);
        window.press(&taypeer_desktop_platform::primary_shortcut("a"), cx);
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
        app.update(|window, cx| window.press(&taypeer_desktop_platform::primary_shortcut(","), cx));
        app.wait("settings sidebar and fields installed", |window, _| {
            window.try_find("0-1").is_some() && window.try_find("font-size").is_some()
        });
        app.update(|window, _| {
            let page = window.find("0-0").bounds();
            let name = window.find("device-name").bounds();
            assert_eq!(f32::from(page.origin.x + page.size.width), 238.);
            assert!(name.origin.x > gpui_kit::px(250.));
            assert!(name.origin.x + name.size.width <= gpui_kit::px(width));
            assert!(window.try_find("settings-tabs").is_none());
            assert!(window.try_find("database-name").is_none());
            let search = window.find(search_id(window));
            assert_eq!(
                search.label(),
                Some(if russian {
                    "Поиск настроек"
                } else {
                    "Search settings"
                })
            );
        });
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
        click(&mut app, "0-1");
        app.wait("database page remains locked", |window, _| {
            window.try_find("device-name").is_none() && window.try_find("close-settings").is_some()
        });
        app.update(|window, _| {
            assert!(window.try_find("database-name").is_none());
            assert!(window.try_find("database-info").is_none());
        });
        search(&mut app, font_query);
        app.wait(
            "search from Database selects a valid Device result",
            |window, _| window.try_find("font-size").is_some(),
        );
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
                    window.find(search_id(window)).label() == Some("Поиск настроек")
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
        create(&mut app, &directory.path().join("PUBLIC-settings.taypeer"));
        app.system_lock();
        app.wait("database locked", |window, _| {
            window.try_find("unlock-password").is_some()
        });
        click(&mut app, "settings");
        app.wait(
            "locked database still permits device settings",
            |window, _| window.try_find("theme").is_some(),
        );
        click(&mut app, "0-1");
        app.wait("locked database has no protected controls", |window, _| {
            window.try_find("device-name").is_none()
        });
        app.update(|window, _| {
            assert!(window.try_find("database-name").is_none());
            assert!(window.try_find("database-info").is_none());
            assert!(window.try_find("protection").is_none());
        });
        assert!(app.worker_controls().iter().all(|worker| !worker.is_open()));
    }
}
