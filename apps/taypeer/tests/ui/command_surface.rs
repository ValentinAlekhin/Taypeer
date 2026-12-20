// Window commands must remain available while a Kit Root overlay owns focus.
pub(super) fn modal_focus_keeps_window_lock_shortcut() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "modal-window-lock");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    let saved = std::fs::read(&path).unwrap();

    click(&mut app, "edit-entry");
    app.update(|window, cx| window.within("entry-tabs").click(2usize, cx));
    app.pump();
    click(&mut app, "choose-icon");
    app.wait("modal input owns keyboard focus", |window, _| {
        window.try_find("icon-search").is_some()
            && observed_input(window, "icon-search").focused() == Some(true)
    });
    fill(&mut app, "icon-search", "alarm-clock");
    click(&mut app, "icon-choice-alarm-clock");
    app.wait("modal selection remains unconfirmed", |window, _| {
        window
            .try_find("icon-option-alarm-clock")
            .is_some_and(|cell| cell.selected() == Some(true))
    });
    app.update(|window, cx| {
        // Kit's press() renders inside dispatch, before view observers settle the locked route.
        let key = gpui_kit::Keystroke::parse(taypeer_desktop_platform::primary_shortcut!("l"))
            .expect("valid public window shortcut");
        window.dispatch_keystroke(key, cx);
    });
    app.pump();
    app.update(|window, _| {
        assert!(
            window.try_find("icon-search").is_none() && window.try_find("icon-selection").is_none(),
            "the first locked frame must not retain the dialog"
        );
    });
    app.wait(
        "window shortcut locks through the focused modal",
        |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find("icon-search").is_none()
                && window.try_find("icon-selection").is_none()
        },
    );
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    drop(app);

    let mut reopened = start(directory.path(), "modal-window-lock-reopened");
    open(&mut reopened, &path);
    reopened.wait("saved entry survives modal lock", |window, _| {
        title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
    });
    click_title(&mut reopened);
    reopened.wait("saved fields survive modal lock", |window, _| {
        window
            .try_find("read-None-Username")
            .is_some_and(|field| field.label() == Some("PUBLIC user"))
    });
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}
