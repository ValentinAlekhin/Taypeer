// The parent is part of the retained metadata form, never a separate move command.
use super::*;

fn group_rows(window: &gpui_kit::Window) -> Vec<gpui_kit::ElementId> {
    gpui_kit::base::test_support::snapshots(window)
        .iter()
        .filter_map(|element| match element.path().last()? {
            gpui_kit::ElementId::Name(name) if name.starts_with("group-node-") => {
                Some(gpui_kit::ElementId::Name(name.clone()))
            }
            _ => None,
        })
        .collect()
}

fn parent_value(app: &mut Session, value: &str) {
    app.wait("group parent selection is visible", |window, _| {
        window.try_find("group-parent").is_some()
            && observed_input(window, "group-parent").value() == Some(value)
    });
}

fn change_parent(app: &mut Session, direction: &str, steps: usize, value: &str) {
    wait_for_stable_control(app, "group-parent");
    app.update(|window, cx| window.click("group-parent", cx));
    app.pump();
    app.update(|window, _| {
        assert_eq!(window.find("group-parent").expanded(), Some(true));
    });
    app.update(|window, cx| {
        for _ in 0..steps {
            window.press(direction, cx);
        }
        window.press("enter", cx);
    });
    app.pump();
    parent_value(app, value);
}

fn save_group(app: &mut Session, action: &'static str, name: &str) {
    click(app, action);
    fill_nowait(app, "field-name", name);
    click(app, "save-metadata");
    app.wait("root group saved", |window, _| {
        window.try_find("save-metadata").is_none()
    });
}

pub(super) fn group_parent_selection_saves_cancels_and_resumes_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "group-parent");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    save_group(&mut app, "empty-add-group", "PUBLIC A");
    save_group(&mut app, "add-group", "PUBLIC B");
    // Closing Save does not acknowledge the separate catalog/tree refresh.
    app.wait("both initial root groups are projected", |window, _| {
        group_rows(window).len() == 2
    });
    let roots = app.update(|window, _| group_rows(window));
    let confirmed = std::fs::read(&path).unwrap();

    click(&mut app, "add-group");
    parent_value(&mut app, "Top level");
    change_parent(&mut app, "down", 1, "PUBLIC A");
    fill_nowait(&mut app, "field-name", "PUBLIC cancelled group");
    click(&mut app, "cancel-metadata");
    app.wait("cancel removes the entire group form", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    assert_eq!(std::fs::read(&path).unwrap(), confirmed);

    click(&mut app, "add-group");
    parent_value(&mut app, "Top level");
    change_parent(&mut app, "down", 1, "PUBLIC A");
    fill_nowait(&mut app, "field-name", "PUBLIC captured group");
    fill_nowait(
        &mut app,
        "field-ui.description",
        "PUBLIC captured description",
    );
    assert_eq!(std::fs::read(&path).unwrap(), confirmed);
    app.system_lock();
    app.wait(
        "lock removes the group parent and form contents",
        |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find("group-parent").is_none()
                && window.try_find("field-name").is_none()
        },
    );
    drop(app);

    let mut app = start(directory.path(), "group-parent-resumed");
    open(&mut app, &path);
    app.wait("group metadata resumes after unlocking", |window, _| {
        window.try_find("group-parent").is_some()
            && observed_input(window, "field-name").value() == Some("PUBLIC captured group")
            && observed_input(window, "field-ui.description").value()
                == Some("PUBLIC captured description")
    });
    parent_value(&mut app, "PUBLIC A");
    std::fs::write(path.with_extension("hold-after"), b"PUBLIC hold").unwrap();
    app.update(|window, cx| window.click("save-metadata", cx));
    app.wait(
        "group snapshot committed while its acknowledgement waits",
        |_, _| path.with_extension("committed").exists(),
    );
    change_parent(&mut app, "down", 1, "PUBLIC B");
    fill_nowait(&mut app, "field-name", "PUBLIC latest group");
    fill_nowait(
        &mut app,
        "field-ui.description",
        "PUBLIC latest description",
    );
    std::fs::remove_file(path.with_extension("hold-after")).unwrap();
    app.wait_idle();
    parent_value(&mut app, "PUBLIC B");
    app.update(|window, _| {
        assert_eq!(
            observed_input(window, "field-name").value(),
            Some("PUBLIC latest group")
        );
        assert!(window.find("save-metadata").visible());
    });

    change_parent(&mut app, "up", 2, "Top level");
    click(&mut app, "save-metadata");
    app.wait("the latest complete group form is saved", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    let saved_group = app.update(|window, _| {
        group_rows(window)
            .into_iter()
            .find(|row| !roots.contains(row))
            .expect("the reserved group is visible at top level")
    });
    drop(app);

    let mut app = start(directory.path(), "group-parent-confirmed");
    open(&mut app, &path);
    app.wait(
        "the saved root group reopens without a duplicate",
        |window, _| window.try_find(saved_group.clone()).is_some() && group_rows(window).len() == 3,
    );
    app.wait_idle();
    app.update(|window, cx| window.click(saved_group.clone(), cx));
    // The menu captures the accepted group, not merely the last clicked row.
    app.wait("the reopened target group is selected", |window, _| {
        window
            .try_find(saved_group.clone())
            .is_some_and(|row| row.selected() == Some(true))
    });
    click(&mut app, "group-menu");
    app.update(|window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    app.pump();
    parent_value(&mut app, "Top level");
    app.update(|window, _| {
        assert_eq!(
            observed_input(window, "field-name").value(),
            Some("PUBLIC latest group")
        );
        assert_eq!(
            observed_input(window, "field-ui.description").value(),
            Some("PUBLIC latest description")
        );
    });
    let confirmed = std::fs::read(&path).unwrap();
    click(&mut app, "cancel-metadata");
    app.wait(
        "reading and cancelling the saved group changes nothing",
        |window, _| window.try_find("save-metadata").is_none(),
    );
    assert_eq!(std::fs::read(&path).unwrap(), confirmed);
}
