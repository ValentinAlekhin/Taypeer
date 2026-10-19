// Full-catalogue selection remains local to the picker until explicit confirmation.
fn appearance(app: &mut Session) {
    app.update(|window, cx| window.within("entry-tabs").click(2usize, cx));
    app.pump();
    app.wait(
        "the editable appearance controls are visible",
        |window, _| window.try_find("choose-icon").is_some(),
    );
}

fn selected_icon(app: &mut Session, name: &str, phase: &'static str) {
    app.wait(phase, |window, _| {
        window
            .try_find("icon-selection")
            .and_then(|element| element.label().map(|label| label.ends_with(name)))
            == Some(true)
    });
}

fn search_icon(app: &mut Session, name: &'static str) {
    fill(app, "icon-search", name);
    app.wait("literal full-catalogue icon is reachable", |window, _| {
        window
            .try_find(gpui_kit::SharedString::from(format!("icon-choice-{name}")))
            .is_some_and(|icon| icon.visible())
    });
}

fn edit_group(app: &mut Session) {
    click(app, "group-menu");
    app.update(|window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    app.pump();
    app.wait("saved group metadata is editable", |window, _| {
        window.try_find("group-icon").is_some()
    });
}

pub(super) fn full_lucide_picker_searches_selects_and_saves() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "full-lucide-picker");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    click(&mut app, "edit-entry");
    appearance(&mut app);
    let original = std::fs::read(&path).unwrap();

    click(&mut app, "choose-icon");
    app.wait(
        "icon search receives initial keyboard focus",
        |window, _| {
            window.try_find("icon-search").is_some()
                && observed_input(window, "icon-search").focused() == Some(true)
        },
    );
    selected_icon(&mut app, "key-round", "initial entry icon selection");
    app.wait(
        "the selected icon is initially scrolled into view",
        |window, _| {
            window
                .try_find("icon-choice-key-round")
                .is_some_and(|icon| icon.visible())
        },
    );
    app.update(|window, _| {
        let mounted = gpui_kit::base::test_support::snapshots(window)
            .iter()
            .filter(|element| {
                matches!(element.path().last(), Some(gpui_kit::ElementId::Name(name)) if name.starts_with("icon-option-"))
            })
            .count();
        assert!(mounted > 0 && mounted < 200, "the full catalogue must be virtualized");
    });

    fill(&mut app, "icon-search", "PUBLIC nonexistent icon");
    app.wait(
        "unknown icon search has an explicit empty state",
        |window, _| window.try_find("icon-no-results").is_some(),
    );
    selected_icon(
        &mut app,
        "key-round",
        "empty search preserves the selection",
    );
    app.update(|window, cx| window.press("enter", cx));
    app.pump();
    app.update(|window, _| {
        assert!(window.find("icon-search").visible());
        assert!(window.find("icon-no-results").visible());
    });
    fill(&mut app, "icon-search", "");
    app.wait(
        "clearing the query restores the local catalogue",
        |window, _| {
            window.try_find("icon-no-results").is_none()
                && window.try_find("icon-choice-key-round").is_some()
        },
    );
    search_icon(&mut app, "alarm-clock");
    app.update(|window, _| {
        assert_eq!(
            window.find("icon-choice-alarm-clock").label(),
            Some("alarm-clock")
        );
    });
    click(&mut app, "icon-choice-alarm-clock");
    selected_icon(&mut app, "alarm-clock", "click stages an entry icon");
    app.update(|window, _| {
        assert_eq!(
            window.find("icon-option-alarm-clock").selected(),
            Some(true)
        );
    });
    assert_eq!(std::fs::read(&path).unwrap(), original);
    click(&mut app, "cancel-icon");
    click(&mut app, "choose-icon");
    selected_icon(
        &mut app,
        "key-round",
        "Cancel preserves the entry icon draft",
    );
    search_icon(&mut app, "alarm-clock");
    app.update(|window, cx| window.press("enter", cx));
    app.pump();
    app.wait(
        "Enter confirms only the matching explicit icon",
        |window, _| window.try_find("icon-search").is_none(),
    );
    click(&mut app, "choose-icon");
    selected_icon(
        &mut app,
        "alarm-clock",
        "Enter updates the entry icon draft",
    );
    click(&mut app, "cancel-icon");
    click(&mut app, "save-entry");
    app.wait("the entry icon is durably saved", |window, _| {
        window.try_find("save-entry").is_none() && window.try_find("edit-entry").is_some()
    });

    edit_group(&mut app);
    click(&mut app, "group-icon");
    // Existing Default icons use the shared key-round presentation fallback.
    selected_icon(&mut app, "key-round", "initial group icon selection");
    app.wait("group icon search receives keyboard focus", |window, _| {
        window.try_find("icon-search").is_some()
            && observed_input(window, "icon-search").focused() == Some(true)
    });
    app.update(|window, cx| {
        window.press("down", cx);
        window.press("end", cx);
    });
    app.pump();
    selected_icon(&mut app, "zoom-out", "End stages the final catalogue icon");
    app.wait(
        "keyboard End scrolls to the final catalogue row",
        |window, _| {
            window
                .try_find("icon-choice-zoom-out")
                .is_some_and(|icon| icon.visible())
        },
    );
    app.update(|window, cx| {
        window.press("home", cx);
        window.press("up", cx);
    });
    app.pump();
    app.wait(
        "Up from the first row returns focus to search",
        |window, _| observed_input(window, "icon-search").focused() == Some(true),
    );
    search_icon(&mut app, "zoom-in");
    click(&mut app, "icon-choice-zoom-in");
    selected_icon(&mut app, "zoom-in", "click stages a group icon");
    click(&mut app, "confirm-icon");
    click(&mut app, "save-metadata");
    app.wait("the group icon is durably saved", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    drop(app);

    let mut app = start(directory.path(), "full-lucide-picker-reopened");
    open(&mut app, &path);
    edit_group(&mut app);
    click(&mut app, "group-icon");
    selected_icon(&mut app, "zoom-in", "saved group icon survives reopening");
    click(&mut app, "cancel-icon");
    click(&mut app, "cancel-metadata");
    app.wait("group metadata dialog is fully dismissed", |window, _| {
        window.try_find("dialog").is_none()
    });
    app.wait(
        "entry is loaded after closing group metadata",
        |window, _| title_cell(window).is_some(),
    );
    click_title(&mut app);
    app.wait(
        "saved entry is selected after group metadata",
        |window, _| window.try_find("edit-entry").is_some(),
    );
    click(&mut app, "edit-entry");
    appearance(&mut app);
    click(&mut app, "choose-icon");
    selected_icon(
        &mut app,
        "alarm-clock",
        "saved entry icon survives reopening",
    );
    search_icon(&mut app, "zoom-in");
    click(&mut app, "icon-choice-zoom-in");
    selected_icon(&mut app, "zoom-in", "picker stages a change before locking");
    let saved = std::fs::read(&path).unwrap();
    app.system_lock();
    app.wait(
        "lock removes the unconfirmed picker and selected name",
        |window, _| window.try_find("unlock").is_some() && window.try_find("icon-search").is_none(),
    );
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    drop(app);

    let mut app = start(directory.path(), "full-lucide-picker-after-lock");
    open(&mut app, &path);
    app.wait("reopened entry is loaded", |window, _| {
        title_cell(window).is_some() || window.try_find("save-entry").is_some()
    });
    if app.update(|window, _| window.try_find("save-entry").is_none()) {
        click_title(&mut app);
    }
    app.wait("saved or resumed entry is available", |window, _| {
        window.try_find("edit-entry").is_some() || window.try_find("save-entry").is_some()
    });
    if app.update(|window, _| window.try_find("edit-entry").is_some()) {
        click(&mut app, "edit-entry");
    }
    appearance(&mut app);
    click(&mut app, "choose-icon");
    selected_icon(
        &mut app,
        "alarm-clock",
        "lock discards only unconfirmed picker selection",
    );
    click(&mut app, "cancel-icon");
}
