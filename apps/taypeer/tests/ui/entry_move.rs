// Move through the real menu and destination dialog, then reopen the durable file.
use gpui_kit::{ElementId, SharedString};

fn group_ids(window: &gpui_kit::Window) -> Vec<SharedString> {
    gpui_kit::base::test_support::snapshots(window)
        .iter()
        .filter_map(|element| match element.path().last()? {
            ElementId::Name(name) if name.starts_with("group-node-") => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn select_group(app: &mut Session, group: &SharedString) {
    app.wait_idle();
    app.update(|window, cx| window.click(group.clone(), cx));
    app.pump();
    app.wait_idle();
}

fn select_entry(app: &mut Session) {
    app.wait("selected group has loaded the saved entry", |window, _| {
        title_cell(window).is_some()
    });
    click_title(app);
}

fn open_move(app: &mut Session, editing: bool) {
    click(app, "entry-menu");
    app.update(|window, cx| {
        window.press("up", cx);
        if !editing {
            // Delete remains last in the read menu; Move immediately precedes it.
            window.press("up", cx);
        }
        window.press("enter", cx);
    });
    app.pump();
    app.wait(
        "move resolves the editor before showing destinations",
        |window, _| {
            window.try_find("confirm-entry-move").is_some()
                || window.try_find("unsaved-stay").is_some()
        },
    );
}

fn destination(group: &SharedString) -> SharedString {
    format!(
        "move-entry-target-{}",
        group.rsplit('-').next().expect("group identity")
    )
    .into()
}

fn select_destination(app: &mut Session, group: &SharedString) {
    wait_for_stable_control(app, "confirm-entry-move");
    let target = destination(group);
    app.update(|window, cx| window.click(target.clone(), cx));
    app.pump();
}

pub(super) fn entry_move_preserves_identity_and_survives_reopening() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "entry-move");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    let source = app.update(|window, _| group_ids(window).into_iter().next().unwrap());
    let entry_cell =
        app.update(|window, _| title_cell(window).unwrap().path().last().unwrap().clone());

    click(&mut app, "add-group");
    fill_nowait(&mut app, "field-name", "PUBLIC move destination");
    click(&mut app, "save-metadata");
    app.wait("destination group durably created", |window, _| {
        window.try_find("save-metadata").is_none() && group_ids(window).len() == 2
    });
    let target = app.update(|window, _| {
        group_ids(window)
            .into_iter()
            .find(|group| group != &source)
            .unwrap()
    });
    select_group(&mut app, &source);
    select_entry(&mut app);

    let unchanged = std::fs::read(&path).unwrap();
    open_move(&mut app, false);
    app.update(|window, _| {
        assert!(window.find(destination(&source)).visible());
        assert!(window.find(destination(&target)).visible());
    });
    // Kit does not expose Button's disabled flag; the actual click must be inert.
    click(&mut app, "confirm-entry-move");
    app.wait_idle();
    app.update(|window, _| {
        assert!(window.find("confirm-entry-move").visible());
        assert!(window.try_find("entry-move-error").is_none());
    });
    assert_eq!(std::fs::read(&path).unwrap(), unchanged);
    select_destination(&mut app, &target);
    click(&mut app, "cancel-entry-move");
    app.wait(
        "canceled move keeps the selected source entry",
        |window, _| {
            window.try_find("confirm-entry-move").is_none()
                && window.try_find(entry_cell.clone()).is_some()
        },
    );
    assert_eq!(std::fs::read(&path).unwrap(), unchanged);

    click(&mut app, "edit-entry");
    fill_nowait(&mut app, "field-username", "PUBLIC input saved before move");
    open_move(&mut app, true);
    click(&mut app, "unsaved-stay");
    app.wait(
        "Stay keeps the dirty editor without opening the picker",
        |window, _| {
            window.try_find("confirm-entry-move").is_none()
                && observed_input(window, "field-username").value()
                    == Some("PUBLIC input saved before move")
        },
    );
    assert_eq!(std::fs::read(&path).unwrap(), unchanged);

    open_move(&mut app, true);
    click(&mut app, "unsaved-save");
    app.wait(
        "Save confirms input before destination selection",
        |window, _| {
            window.try_find("confirm-entry-move").is_some()
                && window.try_find("save-entry").is_none()
        },
    );
    select_destination(&mut app, &target);

    // Retry the same frozen move after a real publication refusal.
    let before_move = std::fs::read(&path).unwrap();
    let parent = path.parent().unwrap();
    let permissions = std::fs::metadata(parent).unwrap().permissions();
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o500)).unwrap();
    click(&mut app, "confirm-entry-move");
    app.wait("failed move remains explicit and retryable", |window, _| {
        window.try_find("entry-move-error").is_some()
            && window.find("confirm-entry-move").disabled() != Some(true)
    });
    // A failed request keeps its exact destination and operation, even after a click elsewhere.
    select_destination(&mut app, &source);
    assert_eq!(std::fs::read(&path).unwrap(), before_move);
    std::fs::set_permissions(parent, permissions).unwrap();
    click(&mut app, "confirm-entry-move");
    app.wait(
        "durable move selects the same entry in its destination",
        |window, _| {
            window.try_find("confirm-entry-move").is_none()
                && window
                    .try_find(entry_cell.clone())
                    .is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        },
    );
    select_group(&mut app, &source);
    app.wait("the source no longer lists the moved entry", |window, _| {
        window.try_find(entry_cell.clone()).is_none()
    });
    select_group(&mut app, &target);
    select_entry(&mut app);

    let before_lock = std::fs::read(&path).unwrap();
    open_move(&mut app, false);
    select_destination(&mut app, &source);
    app.system_lock();
    app.wait("lock revokes the destination picker", |window, _| {
        window.try_find("unlock").is_some()
            && window.try_find("confirm-entry-move").is_none()
            && window.try_find(destination(&source)).is_none()
    });
    assert_eq!(std::fs::read(&path).unwrap(), before_lock);
    app.assert_capture_safe();
    drop(app);

    let mut reopened = start(directory.path(), "entry-move-reopened");
    open(&mut reopened, &path);
    select_group(&mut reopened, &source);
    reopened.wait("reopened source remains empty", |window, _| {
        window.try_find(entry_cell.clone()).is_none()
    });
    select_group(&mut reopened, &target);
    reopened.wait(
        "reopened destination retains the original entry ID",
        |window, _| {
            window
                .try_find(entry_cell.clone())
                .is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        },
    );
    select_entry(&mut reopened);
    click(&mut reopened, "edit-entry");
    reopened.wait(
        "input saved by the navigation guard survives reopening",
        |window, _| {
            window.try_find("field-username").is_some()
                && observed_input(window, "field-username").value()
                    == Some("PUBLIC input saved before move")
        },
    );
}
