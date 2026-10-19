// Exercise row actions and gestures through the real table and durable worker.
use super::*;
use gpui_kit::{ElementId, InputEvent, SharedString};

struct EntryRow {
    row: SharedString,
    name: SharedString,
    username: SharedString,
}

fn entry_row(window: &gpui_kit::Window, title: &str) -> EntryRow {
    let name = gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find_map(|element| match element.path().last()? {
            ElementId::Name(id)
                if id.starts_with("entry-cell-")
                    && id.ends_with("-name")
                    && element.label() == Some(title) =>
            {
                Some(id.clone())
            }
            _ => None,
        })
        .expect("saved entry title cell");
    let stem = name.strip_suffix("-name").expect("title cell suffix");
    EntryRow {
        row: stem.replacen("entry-cell-", "entry-row-", 1).into(),
        username: format!("{stem}-username").into(),
        name,
    }
}

fn group_rows(window: &gpui_kit::Window) -> Vec<SharedString> {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter_map(|element| match element.path().last()? {
            ElementId::Name(id) if id.starts_with("group-node-") => Some(id.clone()),
            _ => None,
        })
        .collect()
}

fn select_row(app: &mut Session, entry: &EntryRow) {
    app.wait_idle();
    app.update(|window, cx| window.click(entry.name.clone(), cx));
    app.pump();
    app.wait("entry selection is acknowledged", |window, _| {
        window.find(entry.row.clone()).selected() == Some(true)
            && window.try_find("edit-entry").is_some()
    });
    app.wait_idle();
}

fn select_group(app: &mut Session, group: &SharedString) {
    app.wait_idle();
    app.update(|window, cx| window.click(group.clone(), cx));
    app.pump();
    app.wait_idle();
}

fn two_entries(app: &mut Session) -> (EntryRow, EntryRow, SharedString) {
    create_entry(app);
    let first = app.update(|window, _| entry_row(window, "PUBLIC entry"));
    let group = app.update(|window, _| group_rows(window).into_iter().next().unwrap());
    click(app, "new-entry");
    fill(app, "field-name", "PUBLIC second entry");
    fill(app, "field-username", "PUBLIC second user");
    fill(app, "field-password", "PUBLIC second secret");
    click(app, "save-entry");
    app.wait("second entry is durably saved", |window, _| {
        window.try_find("save-entry").is_none()
            && gpui_kit::base::test_support::snapshots(window)
                .iter()
                .any(|element| element.label() == Some("PUBLIC second entry"))
    });
    app.wait_idle();
    let second = app.update(|window, _| entry_row(window, "PUBLIC second entry"));
    (first, second, group)
}

fn context_menu(app: &mut Session, entry: &EntryRow) {
    app.wait_idle();
    app.step("open the pressed entry row menu");
    app.update(|window, cx| window.right_click(entry.name.clone(), cx));
    app.pump();
    app.wait("entry row menu is open", |window, _| {
        window
            .try_find("popup-menu")
            .is_some_and(|menu| menu.visible())
    });
}

fn menu_action(app: &mut Session, index: usize) {
    app.update(|window, cx| window.within("popup-menu").click(index, cx));
    app.pump();
}

fn clipboard_probe(directory: &Path, scenario: &'static str) -> Session {
    let mut probe = start(directory, scenario);
    click(&mut probe, "welcome-create");
    probe.wait(
        "an unsaved form receives the fixture clipboard",
        |window, _| window.try_find("field-name").is_some(),
    );
    probe
}

fn paste_clipboard(source: &mut Session, probe: &mut Session) {
    source.wait_idle();
    source.transfer_clipboard_to(probe);
    fill(probe, "field-name", "");
    probe.update(|window, cx| {
        window.press(&taypeer_desktop_platform::primary_shortcut("v"), cx);
    });
    probe.pump();
}

fn assert_saved_row(window: &gpui_kit::Window, entry: &EntryRow, username: &str) {
    assert!(
        window.find(entry.username.clone()).label() == Some(username),
        "saved row has the expected username"
    );
}

fn entry_drop(window: &gpui_kit::Window, group: &SharedString) -> SharedString {
    let row = window.find(group.clone());
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find_map(|element| {
            if !element.path().starts_with(row.path()) {
                return None;
            }
            match element.path().last()? {
                ElementId::Name(id) if id.starts_with("group-drop-into-") => Some(id.clone()),
                _ => None,
            }
        })
        .expect("entry drop target belongs to the destination group row")
}

fn move_target(window: &gpui_kit::Window, group: &SharedString) -> SharedString {
    format!(
        "move-entry-target-{}",
        entry_drop(window, group)
            .strip_prefix("group-drop-into-")
            .expect("group drop identity")
    )
    .into()
}

fn drag_entry(app: &mut Session, entry: &EntryRow, group: &SharedString) {
    app.wait_idle();
    app.step("drag an entry into an active group");
    app.update(|window, cx| {
        let target = entry_drop(window, group);
        assert!(window.find(entry.row.clone()).visible());
        assert!(window.find(target.clone()).visible());
        // The title cell is visible even when the row extends past the viewport.
        window.drag_to(entry.name.clone(), target, cx);
    });
    app.pump();
    app.wait_idle();
}

fn wait_moved(app: &mut Session, entry: &EntryRow, username: &str) {
    app.wait(
        "drop confirms the same entry and saved input",
        |window, _| {
            window.try_find("confirm-entry-move").is_none()
                && window.try_find("unsaved-stay").is_none()
                && window.try_find("save-entry").is_none()
                && window
                    .try_find(entry.name.clone())
                    .is_some_and(|cell| cell.label() == Some("PUBLIC second entry"))
                && window
                    .try_find(entry.username.clone())
                    .is_some_and(|cell| cell.label() == Some(username))
                && window.find(entry.row.clone()).selected() == Some(true)
        },
    );
    app.wait_idle();
}

pub(super) fn entry_row_context_menu_targets_the_pressed_entry() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "entry-row-menu");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    let (first, second, group) = two_entries(&mut app);
    select_row(&mut app, &first);
    let before = std::fs::read(&path).unwrap();

    context_menu(&mut app, &second);
    app.update(|window, _| {
        for index in 0usize..6 {
            assert!(window.within("popup-menu").find(index).visible());
        }
    });
    // Clone remains an explicit disabled action until its draft contract exists.
    menu_action(&mut app, 1);
    app.wait_idle();
    app.update(|window, _| {
        assert!(window.try_find("popup-menu").is_some());
        assert!(window.try_find("save-entry").is_none());
    });
    assert!(
        std::fs::read(&path).unwrap() == before,
        "disabled clone does not write"
    );
    menu_action(&mut app, 0);
    app.wait(
        "Edit opens the pressed row rather than the selected row",
        |window, _| {
            window.try_find("save-entry").is_some()
                && window.try_find("field-name").is_some()
                && observed_input(window, "field-name").value() == Some("PUBLIC second entry")
        },
    );
    fill(&mut app, "field-username", "PUBLIC context edit B");
    click(&mut app, "save-entry");
    app.wait(
        "context edit changes only its captured entry",
        |window, _| {
            window.try_find("save-entry").is_none()
                && window.find(second.username.clone()).label() == Some("PUBLIC context edit B")
                && window.find(first.username.clone()).label() == Some("PUBLIC user")
        },
    );

    select_row(&mut app, &first);
    let before_move = std::fs::read(&path).unwrap();
    let mut probe = clipboard_probe(
        &directory.path().join("clipboard-probe"),
        "entry-row-copy-probe",
    );
    context_menu(&mut app, &second);
    menu_action(&mut app, 4);
    paste_clipboard(&mut app, &mut probe);
    probe.update(|window, _| {
        assert!(
            observed_input(window, "field-name").value() == Some("PUBLIC context edit B"),
            "Copy username reads the pressed row"
        );
    });
    context_menu(&mut app, &second);
    menu_action(&mut app, 5);
    paste_clipboard(&mut app, &mut probe);
    probe.update(|window, _| {
        assert!(
            observed_input(window, "field-name").value() == Some("PUBLIC second secret"),
            "Copy password reads the pressed row"
        );
    });
    app.update(|window, _| {
        assert!(window.find(first.row.clone()).selected() == Some(true));
        assert!(window.try_find("save-entry").is_none());
    });
    assert!(
        std::fs::read(&path).unwrap() == before_move,
        "copy leaves selection, editor and saved data unchanged"
    );
    drop(probe);
    context_menu(&mut app, &second);
    menu_action(&mut app, 2);
    app.wait("Move captures the pressed entry", |window, _| {
        window.try_find("confirm-entry-move").is_some()
            && window
                .find("entry-move-source")
                .label()
                .is_some_and(|label| label.starts_with("PUBLIC second entry"))
    });
    click(&mut app, "cancel-entry-move");
    app.wait("cancel leaves both saved rows in place", |window, _| {
        window.try_find("confirm-entry-move").is_none()
            && window.try_find(first.name.clone()).is_some()
            && window.try_find(second.name.clone()).is_some()
    });
    assert!(
        std::fs::read(&path).unwrap() == before_move,
        "cancel does not write"
    );
    drop(app);

    let mut reopened = start(directory.path(), "entry-row-menu-reopened");
    open(&mut reopened, &path);
    select_group(&mut reopened, &group);
    reopened.wait(
        "both context-menu identities survive reopening",
        |window, _| {
            window.try_find(first.name.clone()).is_some()
                && window.try_find(second.name.clone()).is_some()
        },
    );
    reopened.update(|window, _| {
        assert_saved_row(window, &first, "PUBLIC user");
        assert_saved_row(window, &second, "PUBLIC context edit B");
    });
}

pub(super) fn entry_drag_resolves_input_retries_and_survives_reopening() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "entry-row-drag");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    let (first, second, source) = two_entries(&mut app);
    click(&mut app, "add-group");
    fill(&mut app, "field-name", "PUBLIC drop destination");
    click(&mut app, "save-metadata");
    app.wait("drop destination is durably created", |window, _| {
        window.try_find("save-metadata").is_none() && group_rows(window).len() == 2
    });
    let target = app.update(|window, _| {
        group_rows(window)
            .into_iter()
            .find(|group| group != &source)
            .unwrap()
    });
    select_group(&mut app, &source);
    select_row(&mut app, &second);

    let confirmed = std::fs::read(&path).unwrap();
    drag_entry(&mut app, &second, &source);
    app.update(|window, _| {
        assert!(window.try_find("confirm-entry-move").is_none());
        assert!(window.try_find(second.name.clone()).is_some());
    });
    assert!(
        std::fs::read(&path).unwrap() == confirmed,
        "same-group drop does not write"
    );

    click(&mut app, "edit-entry");
    fill(&mut app, "field-username", "PUBLIC discarded drag input");
    drag_entry(&mut app, &second, &target);
    click(&mut app, "unsaved-stay");
    app.wait("Stay retains the dirty source editor", |window, _| {
        window.try_find("unsaved-stay").is_none()
            && window.try_find("field-username").is_some()
            && observed_input(window, "field-username").value()
                == Some("PUBLIC discarded drag input")
            && window.try_find(first.name.clone()).is_some()
    });
    assert!(
        std::fs::read(&path).unwrap() == confirmed,
        "Stay does not publish a move"
    );
    drag_entry(&mut app, &second, &target);
    click(&mut app, "unsaved-discard");
    wait_moved(&mut app, &second, "PUBLIC second user");
    select_group(&mut app, &source);
    app.update(|window, _| {
        assert!(window.try_find(second.name.clone()).is_none());
        assert_saved_row(window, &first, "PUBLIC user");
    });

    select_group(&mut app, &target);
    select_row(&mut app, &second);
    click(&mut app, "edit-entry");
    fill(&mut app, "field-username", "PUBLIC saved by drop");
    drag_entry(&mut app, &second, &source);
    click(&mut app, "unsaved-save");
    wait_moved(&mut app, &second, "PUBLIC saved by drop");
    app.update(|window, _| assert_saved_row(window, &first, "PUBLIC user"));

    let before_failure = std::fs::read(&path).unwrap();
    let fault = path.with_extension("fail-before");
    std::fs::write(&fault, b"PUBLIC fault").unwrap();
    drag_entry(&mut app, &second, &target);
    app.wait("failed drop retains an explicit retry", |window, _| {
        window.try_find("entry-move-error").is_some()
            && window.find("confirm-entry-move").disabled() != Some(true)
    });
    assert!(
        std::fs::read(&path).unwrap() == before_failure,
        "failed drop does not publish"
    );
    // A rejected attempt freezes its destination despite a different target click.
    app.update(|window, cx| {
        let target = move_target(window, &source);
        window.click(target, cx);
    });
    app.pump();
    std::fs::remove_file(&fault).unwrap();
    click(&mut app, "confirm-entry-move");
    wait_moved(&mut app, &second, "PUBLIC saved by drop");
    select_group(&mut app, &source);
    app.update(|window, _| {
        assert!(window.try_find(second.name.clone()).is_none());
        assert_saved_row(window, &first, "PUBLIC user");
    });
    select_group(&mut app, &target);
    select_row(&mut app, &second);

    let mut probe = clipboard_probe(
        &directory.path().join("clipboard-probe"),
        "entry-row-stale-copy-probe",
    );
    select_group(&mut app, &target);
    context_menu(&mut app, &second);
    app.step("copy response loses its source group before polling");
    app.update(|window, cx| {
        window.within("popup-menu").click(5usize, cx);
        window.click(source.clone(), cx);
    });
    app.pump();
    app.wait_idle();
    paste_clipboard(&mut app, &mut probe);
    probe.update(|window, _| {
        assert!(
            observed_input(window, "field-name").value() != Some("PUBLIC second secret"),
            "a stale reveal never writes the protected value to the clipboard"
        );
    });
    drop(probe);
    select_group(&mut app, &target);
    select_row(&mut app, &second);

    let before_lock = std::fs::read(&path).unwrap();
    app.step("begin an entry gesture before access revocation");
    app.update(|window, cx| {
        let from = window.find(second.name.clone()).bounds().center();
        window.dispatch_event(
            gpui_kit::MouseMoveEvent {
                position: from,
                pressed_button: None,
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::MouseDownEvent {
                button: gpui_kit::MouseButton::Left,
                position: from,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            gpui_kit::MouseMoveEvent {
                position: from + gpui_kit::point(gpui_kit::px(20.), gpui_kit::px(20.)),
                pressed_button: Some(gpui_kit::MouseButton::Left),
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        assert!(cx.has_active_drag(), "real entry gesture starts a drag");
    });
    app.pump();
    app.wait("entry drag preview is visible", |window, _| {
        window
            .try_find("entry-drag-preview")
            .is_some_and(|preview| preview.visible())
    });
    app.system_lock();
    app.wait(
        "lock revokes the entry gesture and preview",
        |window, cx| {
            window.try_find("unlock").is_some()
                && window.try_find("entry-drag-preview").is_none()
                && !cx.has_active_drag()
        },
    );
    app.assert_capture_safe();
    assert!(
        std::fs::read(&path).unwrap() == before_lock,
        "lock aborts an unfinished drop"
    );
    drop(app);

    let mut reopened = start(directory.path(), "entry-row-drag-reopened");
    open(&mut reopened, &path);
    select_group(&mut reopened, &source);
    reopened.update(|window, _| {
        assert!(window.try_find(second.name.clone()).is_none());
        assert_saved_row(window, &first, "PUBLIC user");
    });
    select_group(&mut reopened, &target);
    reopened.wait(
        "the original moved entry and saved input survive reopening",
        |window, _| {
            window.try_find(second.name.clone()).is_some()
                && window.find(second.username.clone()).label() == Some("PUBLIC saved by drop")
        },
    );
    select_row(&mut reopened, &second);
    click(&mut reopened, "edit-entry");
    reopened.wait("the saved editor value survives reopening", |window, _| {
        window.try_find("save-entry").is_some()
            && window.try_find("field-name").is_some()
            && window.try_find("field-username").is_some()
            && observed_input(window, "field-name").value() == Some("PUBLIC second entry")
            && observed_input(window, "field-username").value() == Some("PUBLIC saved by drop")
    });
}
