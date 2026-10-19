// History replies and destructive confirmations belong to their original database session.
use super::*;

fn database_page(app: &mut Session) {
    click(app, "settings");
    app.wait("device settings are ready", |window, _| {
        window
            .try_find("font-size")
            .is_some_and(|control| control.visible())
    });
    select_database_settings_group(app, "0-1-0");
    app.wait("database history action is visible", |window, _| {
        window
            .try_find("database-history")
            .is_some_and(|control| control.visible())
    });
}

fn menu_database(window: &gpui_kit::Window, name: &str) -> gpui_kit::ElementId {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find(|element| {
            element.role() == Some(gpui_kit::Role::MenuItem) && element.label() == Some(name)
        })
        .and_then(|element| element.path().last().cloned())
        .expect("actual database switcher item")
}

fn select_database(app: &mut Session, name: &str) {
    click(app, "database-switcher");
    app.update(|window, cx| {
        let id = menu_database(window, name);
        window.within("popup-menu").click(id, cx);
    });
    app.pump();
    app.wait("database switch acknowledged", |window, _| {
        window.find("database-switcher").label() == Some(name)
    });
    app.wait_idle();
}

fn show_history(app: &mut Session) {
    click(app, "database-history");
    app.wait("confirmed metadata history is displayed", |window, _| {
        window
            .try_find("metadata-history-menu")
            .is_some_and(|control| control.visible())
    });
}

fn revisions(window: &gpui_kit::Window) -> usize {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter(|element| {
            matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id)) if id.starts_with("metadata-history-version-"))
        })
        .count()
}

fn prepare_purge(app: &mut Session) {
    click(app, "metadata-history-menu");
    app.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    app.pump();
    app.wait("history purge requires confirmation", |window, _| {
        window.try_find("dialog-confirm").is_some()
    });
}

pub(super) fn database_history_rejects_stale_provider_and_preserves_other_database() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "database-history-lifetime");
    let source = create(&mut app, &directory.path().join("PUBLIC source.taypeer"));
    database_page(&mut app);
    click(&mut app, "database-info");
    fill_nowait(&mut app, "field-name", "PUBLIC history A");
    fill_nowait(&mut app, "field-ui.description", "PUBLIC source revision");
    click(&mut app, "save-metadata");
    app.wait("source metadata is durably saved", |window, _| {
        window.try_find("save-metadata").is_none()
            && window.find("database-name").label() == Some("PUBLIC history A")
    });
    click(&mut app, "close-settings");
    app.wait_idle();

    app.update(|window, cx| {
        let key =
            gpui_kit::Keystroke::parse(&taypeer_desktop_platform::primary_shortcut("shift-n"))
                .unwrap();
        window.dispatch_keystroke(key, cx);
    });
    app.pump();
    fill_nowait(&mut app, "field-name", "PUBLIC history B");
    fill_nowait(&mut app, "field-password", PASSWORD);
    fill_nowait(&mut app, "field-confirm_password", PASSWORD);
    fill_nowait(&mut app, "field-ui.kdf_seconds", "0.5");
    click(&mut app, "dialog-confirm");
    app.wait("second database is created", |window, _| {
        window.try_find("empty-add-group").is_some()
            && window.find("database-switcher").label() == Some("PUBLIC history B")
    });
    app.wait_idle();
    let profile = directory.path().join("profile");
    app.wait("both database paths are durably remembered", |_, _| {
        taypeer_settings_ui::local_settings::LocalSettings::load(&profile)
            .is_ok_and(|settings| settings.recent.len() == 2)
    });
    let target = taypeer_settings_ui::local_settings::LocalSettings::load(&profile)
        .unwrap()
        .recent
        .into_iter()
        .find(|recent| recent.path != source)
        .expect("the other database has its own working file")
        .path;
    assert_ne!(source, target);
    let source_saved = std::fs::read(&source).unwrap();
    let target_saved = std::fs::read(&target).unwrap();

    select_database(&mut app, "PUBLIC history A");
    database_page(&mut app);
    app.step("history request loses its database provider before polling");
    app.update(|window, cx| {
        window.click("database-history", cx);
        // Both real clicks occur before the UI polls the queued history reply.
        window.click("database-switcher", cx);
        let id = menu_database(window, "PUBLIC history B");
        window.within("popup-menu").click(id, cx);
    });
    app.pump();
    app.wait_idle();
    app.update(|window, _| {
        assert_eq!(
            window.find("database-switcher").label(),
            Some("PUBLIC history B")
        );
        assert!(window.try_find("metadata-history-menu").is_none());
        assert!(window.try_find("close-history").is_none());
        assert_eq!(revisions(window), 0);
    });
    assert_eq!(std::fs::read(&source).unwrap(), source_saved);
    assert_eq!(std::fs::read(&target).unwrap(), target_saved);

    select_database(&mut app, "PUBLIC history A");
    database_page(&mut app);
    show_history(&mut app);
    app.update(|window, _| assert!(revisions(window) > 0));
    prepare_purge(&mut app);
    click(&mut app, "dialog-cancel");
    app.wait("cancel preserves the history dialog", |window, _| {
        window.try_find("dialog-confirm").is_none()
            && window.try_find("metadata-history-menu").is_some()
    });
    assert_eq!(std::fs::read(&source).unwrap(), source_saved);
    assert_eq!(std::fs::read(&target).unwrap(), target_saved);
    app.system_lock();
    app.wait("lock removes retained metadata history", |window, _| {
        window.try_find("unlock").is_some() && window.try_find("close-history").is_none()
    });
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&source).unwrap(), source_saved);
    drop(app);

    let mut reopened = start(directory.path(), "database-history-purge-reopened");
    open(&mut reopened, &source);
    database_page(&mut reopened);
    show_history(&mut reopened);
    reopened.update(|window, _| assert!(revisions(window) > 0));
    prepare_purge(&mut reopened);
    click(&mut reopened, "dialog-confirm");
    reopened.wait(
        "only the confirmed source history is purged",
        |window, _| {
            window.try_find("close-history").is_none()
                && window.try_find("dialog-confirm").is_none()
                && window.find("database-name").label() == Some("PUBLIC history A")
        },
    );
    assert_ne!(std::fs::read(&source).unwrap(), source_saved);
    assert_eq!(std::fs::read(&target).unwrap(), target_saved);
    drop(reopened);

    let mut reopened = start(directory.path(), "database-history-purge-confirmed");
    open(&mut reopened, &source);
    database_page(&mut reopened);
    show_history(&mut reopened);
    reopened.update(|window, _| assert_eq!(revisions(window), 0));
    assert_eq!(std::fs::read(&target).unwrap(), target_saved);
}
