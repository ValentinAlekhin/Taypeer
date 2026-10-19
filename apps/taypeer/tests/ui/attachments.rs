// PUBLIC files exercise the retained attachment controls and durable export.
use gpui_kit::{ElementId, SharedString};

fn attachment_row(window: &gpui_kit::Window) -> Option<SharedString> {
    gpui_kit::base::test_support::snapshots(window)
        .iter()
        .find_map(|element| match element.path().last()? {
            ElementId::Name(name) if name.starts_with("attachment-row-") => Some(name.clone()),
            _ => None,
        })
}

fn advanced(app: &mut Session) {
    app.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
    app.pump();
}

fn edit_attachments(app: &mut Session) {
    click(app, "edit-entry");
    advanced(app);
    app.wait("attachment editor ready", |window, _| {
        window.try_find("add-attachment").is_some()
    });
}

fn open_actions(app: &mut Session) {
    app.update(|window, cx| window.click(("attachment-menu", 0usize), cx));
    app.pump();
    app.wait("attachment actions opened", |window, _| {
        window.try_find("popup-menu").is_some()
    });
}

fn replace(app: &mut Session, path: Option<&Path>) {
    open_actions(app);
    app.open_paths(path.map(|path| vec![path.to_owned()]));
    app.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    app.pump();
    app.assert_dialogs_consumed();
}

fn wait_size(app: &mut Session, row: &SharedString, size: &str, step: &'static str) {
    let expected = format!("PUBLIC attachment.txt · {size}");
    app.wait(step, |window, _| {
        window
            .try_find(row.clone())
            .is_some_and(|row| row.label() == Some(expected.as_str()))
    });
}

pub(super) fn attachment_replacement_preserves_identity_and_cancel() {
    let directory = tempfile::tempdir().unwrap();
    let original_path = directory.path().join("PUBLIC attachment.txt");
    let replacement_path = directory.path().join("PUBLIC replacement.txt");
    let original = vec![b'A'; 125];
    let replacement = vec![b'B'; 2500];
    std::fs::write(&original_path, &original).unwrap();
    std::fs::write(&replacement_path, &replacement).unwrap();
    let mut app = start(directory.path(), "attachment-replace");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    edit_attachments(&mut app);
    app.open_paths(Some(vec![original_path.clone()]));
    click(&mut app, "add-attachment");
    app.assert_dialogs_consumed();
    app.wait("attachment staged in the entry", |window, _| {
        attachment_row(window).is_some()
    });
    let row = app.update(|window, _| attachment_row(window).unwrap());
    wait_size(&mut app, &row, "125\u{a0}B", "added attachment size");
    click(&mut app, "save-entry");
    app.wait("initial attachment durably saved", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    wait_size(&mut app, &row, "125\u{a0}B", "saved attachment size");
    let saved = std::fs::read(&path).unwrap();

    edit_attachments(&mut app);
    replace(&mut app, None);
    wait_size(&mut app, &row, "125\u{a0}B", "cancelled picker keeps size");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    replace(&mut app, Some(&replacement_path));
    wait_size(&mut app, &row, "2.5\u{a0}KB", "replacement staged size");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    click(&mut app, "cancel-entry");
    app.wait("Cancel removes the entire entry draft", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    wait_size(
        &mut app,
        &row,
        "125\u{a0}B",
        "Cancel restores attachment size",
    );
    assert_eq!(std::fs::read(&path).unwrap(), saved);

    edit_attachments(&mut app);
    open_actions(&mut app);
    app.open_paths(Some(vec![replacement_path.clone()]));
    app.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    app.system_lock();
    app.wait(
        "lock revokes a late attachment picker result",
        |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find(row.clone()).is_none()
                && window.try_find("add-attachment").is_none()
        },
    );
    app.assert_dialogs_consumed();
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    drop(app);

    let mut app = start(directory.path(), "attachment-replace-resumed");
    open(&mut app, &path);
    click_title(&mut app);
    edit_attachments(&mut app);
    wait_size(
        &mut app,
        &row,
        "125\u{a0}B",
        "lock rejects late replacement",
    );
    replace(&mut app, Some(&replacement_path));
    wait_size(
        &mut app,
        &row,
        "2.5\u{a0}KB",
        "final replacement staged size",
    );
    click(&mut app, "save-entry");
    app.wait("replacement durably saved", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    drop(app);
    std::fs::remove_file(original_path).unwrap();
    std::fs::remove_file(replacement_path).unwrap();

    let mut app = start(directory.path(), "attachment-replace-confirmed");
    open(&mut app, &path);
    click_title(&mut app);
    advanced(&mut app);
    wait_size(&mut app, &row, "2.5\u{a0}KB", "reopened replacement size");
    let exported = directory.path().join("PUBLIC exported.txt");
    app.save_path(Some(exported.clone()));
    let id = format!("export-{}", row.strip_prefix("attachment-row-").unwrap());
    app.update(|window, cx| window.click(SharedString::from(id), cx));
    app.pump();
    app.wait(
        "exported bytes survive without either source file",
        |_, _| std::fs::read(&exported).is_ok_and(|bytes| bytes == replacement),
    );
    app.assert_dialogs_consumed();
}
