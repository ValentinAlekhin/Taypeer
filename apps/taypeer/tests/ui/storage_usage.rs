use super::*;

fn database_settings(app: &mut Session) {
    click(app, "settings");
    app.wait("settings navigation is available", |window, _| {
        window
            .try_find("close-settings")
            .is_some_and(|button| button.visible())
    });
    app.update(|window, cx| window.within("settings-sidebar").click("0-1", cx));
    app.pump();
}

fn attachment_row(window: &gpui_kit::Window) -> Option<gpui_kit::SharedString> {
    gpui_kit::base::test_support::snapshots(window)
        .iter()
        .find_map(|element| match element.path().last()? {
            gpui_kit::ElementId::Name(name) if name.starts_with("attachment-row-") => {
                Some(name.clone())
            }
            _ => None,
        })
}

fn usage(app: &mut Session, expected: &str, step: &'static str) {
    app.wait(step, |window, _| {
        window
            .try_find("attachment-usage")
            .is_some_and(|value| value.visible() && value.label() == Some(expected))
    });
}

pub(super) fn attachment_usage_is_projected_and_revoked_on_lock() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("PUBLIC quota attachment.txt");
    let accepted = vec![b'Q'; 2 * 1024 * 1024];
    std::fs::write(&source, &accepted).unwrap();
    let mut app = start(directory.path(), "storage-usage-created");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    click(&mut app, "edit-entry");
    app.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
    app.pump();
    app.open_paths(Some(vec![source.clone()]));
    click(&mut app, "add-attachment");
    app.assert_dialogs_consumed();
    app.wait("PUBLIC attachment is staged", |window, _| {
        attachment_row(window).is_some()
    });
    click(&mut app, "save-entry");
    app.wait("the attachment is durably saved", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    let saved = std::fs::read(&path).unwrap();
    database_settings(&mut app);
    usage(
        &mut app,
        "2.1\u{a0}MB / 104.9\u{a0}MB",
        "saved usage is visible",
    );
    app.update(|window, _| {
        assert!(window.try_find("attachment-quota-exceeded").is_none());
    });
    assert_eq!(std::fs::read(&path).unwrap(), saved);

    // Lowering the real policy exercises service.over_limit without simulating a merge.
    click(&mut app, "protection");
    fill_nowait(&mut app, "field-ui.attachment_limit", "1");
    fill_nowait(&mut app, "field-ui.total_attachment_limit", "1");
    click(&mut app, "dialog-confirm");
    usage(
        &mut app,
        "2.1\u{a0}MB / 1\u{a0}MB",
        "the accepted content remains above the new quota",
    );
    app.wait("the service quota warning is visible", |window, _| {
        window
            .try_find("attachment-quota-exceeded")
            .is_some_and(|warning| warning.visible())
    });
    let lowered = std::fs::read(&path).unwrap();
    assert!(
        lowered != saved,
        "the acknowledged policy changes the archive"
    );
    drop(app);
    std::fs::remove_file(source).unwrap();

    let mut reopened = start(directory.path(), "storage-usage-reopened");
    open(&mut reopened, &path);
    database_settings(&mut reopened);
    usage(
        &mut reopened,
        "2.1\u{a0}MB / 1\u{a0}MB",
        "reopened usage comes from saved content",
    );
    reopened.wait("the quota warning survives reopening", |window, _| {
        window
            .try_find("attachment-quota-exceeded")
            .is_some_and(|warning| warning.visible())
    });
    click(&mut reopened, "close-settings");
    reopened.wait("the workspace is visible after Settings", |window, _| {
        window.try_find("settings-view").is_none() && title_cell(window).is_some()
    });
    click_title(&mut reopened);
    reopened.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
    reopened.pump();
    reopened.wait("the accepted attachment remains exportable", |window, _| {
        attachment_row(window).is_some()
    });
    let row = reopened.update(|window, _| attachment_row(window).unwrap());
    let export = format!("export-{}", row.strip_prefix("attachment-row-").unwrap());
    let destination = directory.path().join("PUBLIC accepted export.txt");
    reopened.save_path(Some(destination.clone()));
    reopened.update(|window, cx| window.click(gpui_kit::SharedString::from(export), cx));
    reopened.pump();
    reopened.wait("all accepted bytes survive the lower quota", |_, _| {
        std::fs::read(&destination).is_ok_and(|bytes| bytes == accepted)
    });
    reopened.assert_dialogs_consumed();
    assert_eq!(std::fs::read(&path).unwrap(), lowered);

    database_settings(&mut reopened);
    usage(
        &mut reopened,
        "2.1\u{a0}MB / 1\u{a0}MB",
        "usage is still visible before locking",
    );
    reopened.system_lock();
    reopened.wait("lock revokes usage and quota details", |window, _| {
        window.try_find("unlock").is_some()
            && window.try_find("attachment-usage").is_none()
            && window.try_find("attachment-quota-exceeded").is_none()
    });
    reopened.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), lowered);
}
