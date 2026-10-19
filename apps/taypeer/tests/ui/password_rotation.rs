// Master-password changes use real portable credentials and durable worker replies.
use super::*;

const NEXT_PASSWORD: &str = " PUBLIC next master password 73 ";

fn portable(directory: &Path, scenario: &'static str) -> Session {
    Session::new_portable(
        directory,
        Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
        scenario,
    )
}

fn protection(app: &mut Session) {
    click(app, "settings");
    app.wait("settings opened", |window, _| {
        window
            .try_find("close-settings")
            .is_some_and(|item| item.visible())
    });
    select_database_settings_group(app, "0-1-1");
    app.wait("master password action is available", |window, _| {
        window
            .try_find("change-password")
            .is_some_and(|item| item.visible())
    });
}

fn change_password(app: &mut Session) {
    click(app, "change-password");
    app.wait("password rotation inputs ready", |window, _| {
        window
            .try_find("rotation-password")
            .is_some_and(|item| item.visible())
            && window.try_find("rotation-confirmation").is_some()
    });
    assert_eq!(
        app.capture_checkpoint("password-rotation-forbidden"),
        Err("PNG forbidden for sensitive UI or closed window")
    );
}

fn password_pair(app: &mut Session, password: &str, confirmation: &str) {
    secret_input(app, "rotation-password", password);
    secret_input(app, "rotation-confirmation", confirmation);
}

fn secret_input(app: &mut Session, id: &'static str, value: &str) {
    app.wait("secret input is visible", |window, _| {
        window.try_find(id).is_some_and(|item| item.visible())
    });
    wait_for_stable_control(app, id);
    app.step("master password input");
    app.update(|window, cx| {
        window.click(id, cx);
        window.press(&taypeer_desktop_platform::primary_shortcut("a"), cx);
        window.input(value, cx);
        assert_eq!(observed_input(window, id).focused(), Some(true));
    });
    app.pump();
}

fn rotation_closed(app: &mut Session) {
    app.wait("password rotation finished", |window, _| {
        window.try_find("rotation-password").is_none()
            && window.try_find("rotation-retry").is_none()
    });
    app.wait_idle();
    app.assert_capture_safe();
}

fn unlock_with(app: &mut Session, password: &str) {
    app.system_active();
    app.wait("password unlock available", |window, _| {
        window
            .try_find("unlock-password")
            .is_some_and(|item| item.visible())
    });
    secret_input(app, "unlock-password", password);
    click(app, "unlock");
}

pub(super) fn password_rotation_retries_the_exact_durable_attempt() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = portable(directory.path(), "password-rotation-exact");
    let path = create(&mut app, &directory.path().join("PUBLIC rotation.taypeer"));
    create_entry(&mut app);
    let before = std::fs::read(&path).unwrap();
    protection(&mut app);
    change_password(&mut app);

    click(&mut app, "rotation-submit");
    app.wait("empty password is refused locally", |window, _| {
        window.try_find("rotation-error").is_some()
    });
    password_pair(&mut app, NEXT_PASSWORD, "PUBLIC mismatched confirmation");
    click(&mut app, "rotation-submit");
    app.wait("password confirmation is required", |window, _| {
        window.try_find("rotation-error").is_some()
    });
    assert_eq!(std::fs::read(&path).unwrap(), before);
    click(&mut app, "rotation-cancel");
    rotation_closed(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    change_password(&mut app);
    password_pair(&mut app, PASSWORD, PASSWORD);
    click(&mut app, "rotation-submit");
    app.wait("the previous master password is refused", |window, _| {
        window.try_find("rotation-error").is_some() && window.try_find("rotation-retry").is_none()
    });
    app.wait_idle();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    password_pair(&mut app, NEXT_PASSWORD, NEXT_PASSWORD);

    let fail_before = path.with_extension("fail-before");
    std::fs::write(&fail_before, b"PUBLIC precommit fault").unwrap();
    click(&mut app, "rotation-submit");
    app.wait("failed persistence retains an exact retry", |window, _| {
        window
            .try_find("rotation-retry")
            .is_some_and(|item| item.visible())
    });
    app.wait_idle();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_file(fail_before).unwrap();

    let lose_ack = path.with_extension("rotation-ack-once");
    std::fs::write(&lose_ack, b"PUBLIC postcommit acknowledgement fault").unwrap();
    click(&mut app, "rotation-retry");
    app.wait("durable rotation lost its acknowledgement", |window, _| {
        !lose_ack.exists()
            && window
                .try_find("rotation-retry")
                .is_some_and(|item| item.visible())
    });
    app.wait_idle();
    let rotated = std::fs::read(&path).unwrap();
    assert_ne!(rotated, before);
    assert!(
        app.worker_controls()
            .iter()
            .any(|control| control.is_open())
    );
    app.update(|window, cx| {
        window.click("rotation-password", cx);
        window.press(&taypeer_desktop_platform::primary_shortcut("a"), cx);
        window.input("PUBLIC changed frozen input", cx);
        window.click("rotation-reveal-password", cx);
        window.click("rotation-cancel", cx);
        window.press("escape", cx);
        window.dispatch_keystroke(
            gpui_kit::Keystroke::parse(&taypeer_desktop_platform::primary_shortcut("q")).unwrap(),
            cx,
        );
    });
    app.pump();
    app.update(|window, _| {
        assert!(window.find("rotation-retry").visible());
        assert_eq!(observed_input(window, "rotation-password").value(), None);
        assert_eq!(
            observed_input(window, "rotation-confirmation").value(),
            None
        );
    });
    assert_eq!(std::fs::read(&path).unwrap(), rotated);
    assert_eq!(
        app.capture_checkpoint("password-rotation-retry-forbidden"),
        Err("PNG forbidden for sensitive UI or closed window")
    );
    click(&mut app, "rotation-retry");
    rotation_closed(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), rotated);
    app.system_lock();
    unlock_with(&mut app, PASSWORD);
    app.wait_idle();
    app.update(|window, _| assert!(window.find("unlock-password").visible()));
    unlock_with(&mut app, NEXT_PASSWORD);
    app.wait(
        "rotated database reopens with its exact password",
        |window, _| title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry")),
    );
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), rotated);
}

pub(super) fn password_rotation_lock_revokes_the_pending_form() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("preferences.toml"),
        "language = \"ru\"\ntheme = \"dark\"\nfont_size = 16\ngroup_width = 224\nentry_width = 520\n",
    )
    .unwrap();
    let mut app = portable(directory.path(), "password-rotation-lock");
    let path = create(
        &mut app,
        &directory.path().join("PUBLIC locked rotation.taypeer"),
    );
    protection(&mut app);
    change_password(&mut app);
    password_pair(&mut app, NEXT_PASSWORD, NEXT_PASSWORD);
    let hold = path.with_extension("hold-after");
    std::fs::write(&hold, b"PUBLIC held rotation acknowledgement").unwrap();
    click(&mut app, "rotation-submit");
    app.wait("rotation reached durable commit before locking", |_, _| {
        path.with_extension("committed").exists()
    });
    let committed = std::fs::read(&path).unwrap();
    app.update(|window, cx| {
        window.dispatch_keystroke(
            gpui_kit::Keystroke::parse(&taypeer_desktop_platform::primary_shortcut("q")).unwrap(),
            cx,
        );
    });
    app.pump();
    app.update(|window, _| {
        assert!(window.find("rotation-password").visible());
        assert!(window.find("rotation-cancel").visible());
    });
    app.system_lock();
    app.wait("lock removes the pending password owner", |window, _| {
        window.try_find("unlock-password").is_some()
            && window.try_find("rotation-password").is_none()
            && window.try_find("rotation-confirmation").is_none()
            && window.try_find("rotation-retry").is_none()
    });
    app.assert_capture_safe();
    assert!(
        app.worker_controls()
            .iter()
            .all(|control| !control.is_open())
    );
    std::fs::remove_file(hold).unwrap();
    drop(app);
    assert_eq!(std::fs::read(&path).unwrap(), committed);

    let mut reopened = portable(directory.path(), "password-rotation-lock-reopened");
    reopened.open_paths(Some(vec![path.clone()]));
    reopened
        .update(|window, cx| window.press(&taypeer_desktop_platform::primary_shortcut("o"), cx));
    reopened.pump();
    reopened.assert_dialogs_consumed();
    unlock_with(&mut reopened, NEXT_PASSWORD);
    reopened.wait(
        "new password reconciles the committed rotation",
        |window, _| window.try_find("empty-add-group").is_some(),
    );
    reopened.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), committed);
}
