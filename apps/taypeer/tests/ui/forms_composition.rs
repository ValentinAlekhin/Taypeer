// Real retained forms use advisory quality and exact multiline attribute values.
use super::*;

fn quality(app: &mut Session, key: &'static str) {
    app.wait("current entered-password assessment", |window, _| {
        window.try_find("password-quality").is_some_and(|item| {
            item.visible() && item.label() == Some(taypeer_ui::style::tr(key).as_ref())
        })
    });
}

fn lock(app: &mut Session) {
    app.update(|window, cx| {
        let key = gpui_kit::Keystroke::parse(taypeer_desktop_platform::primary_shortcut!("l"))
            .expect("valid public window shortcut");
        window.dispatch_keystroke(key, cx);
    });
    app.pump();
    app.wait("window command exposes password unlock", |window, _| {
        window
            .try_find("unlock-password")
            .is_some_and(|item| item.visible())
    });
}

pub(super) fn entered_password_quality_is_advisory() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = Session::new_portable(
        directory.path(),
        Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
        "entered-password-quality",
    );
    click(&mut app, "welcome-create");
    app.update(|window, _| assert!(window.try_find("password-quality").is_none()));
    fill(&mut app, "field-password", "password");
    quality(&mut app, "ui.quality_low");
    fill(&mut app, "field-password", "PUBLIC-7quartz!Fjord-91Violet?");
    quality(&mut app, "ui.quality_high");
    fill(&mut app, "field-password", &"Ж".repeat(101));
    app.wait(
        "long entered password is explicitly partial",
        |window, _| {
            window
                .try_find("password-quality-partial")
                .is_some_and(|item| item.visible())
        },
    );
    // Returning to a weak password must replace the previous high/partial assessment.
    fill(&mut app, "field-password", "password");
    quality(&mut app, "ui.quality_low");
    app.update(|window, _| assert!(window.try_find("password-quality-partial").is_none()));
    fill(&mut app, "field-name", "PUBLIC advisory quality");
    fill(&mut app, "field-confirm_password", "password");
    fill(&mut app, "field-ui.kdf_seconds", "0.5");
    click(&mut app, "dialog-confirm");
    app.wait(
        "weak password remains an accepted product choice",
        |window, _| {
            window.try_find("empty-add-group").is_some()
                && window.try_find("password-quality").is_none()
        },
    );
    lock(&mut app);
    fill(&mut app, "unlock-password", "password");
    click(&mut app, "unlock");
    app.wait(
        "the exact weak master password unlocks the durable database",
        |window, _| window.try_find("empty-add-group").is_some(),
    );
}

fn rotation_secret(app: &mut Session, id: &'static str, value: &str) {
    wait_for_stable_control(app, id);
    app.step("synthetic rotation password input");
    app.update(|window, cx| {
        window.click(id, cx);
        window.press(taypeer_desktop_platform::primary_shortcut!("a"), cx);
        window.input(value, cx);
        assert_eq!(observed_input(window, id).focused(), Some(true));
        assert!(observed_input(window, id).value().is_none());
    });
    app.pump();
}

pub(super) fn rotation_composition_preserves_the_full_assessed_password() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = Session::new_portable(
        directory.path(),
        Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
        "rotation-quality-composition",
    );
    create(&mut app, &directory.path().join("PUBLIC quality.taypeer"));
    click(&mut app, "settings");
    app.wait("Settings database navigation is mounted", |window, _| {
        window
            .try_find("settings-view")
            .is_some_and(|item| item.visible())
            && window
                .try_find("close-settings")
                .is_some_and(|item| item.visible())
            && window
                .within("settings-sidebar")
                .try_find("0-1")
                .is_some_and(|item| item.visible())
    });
    select_database_settings_group(&mut app, "0-1-1");
    click(&mut app, "change-password");
    app.wait("rotation identifies the selected database", |window, _| {
        window.try_find("rotation-context").is_some_and(|item| {
            item.label()
                .is_some_and(|label| label.contains("PUBLIC database"))
        })
    });
    rotation_secret(&mut app, "rotation-password", "password");
    quality(&mut app, "ui.quality_low");
    let full_password = "PUBLIC-7quartz!Fjord-91Violet?".repeat(4);
    rotation_secret(&mut app, "rotation-password", &full_password);
    app.wait(
        "rotation explains the estimator's prefix limit",
        |window, _| {
            window
                .try_find("password-quality-partial")
                .is_some_and(|item| item.visible())
        },
    );
    rotation_secret(&mut app, "rotation-confirmation", &full_password);
    click(&mut app, "rotation-submit");
    app.wait(
        "rotation accepted and removed its secret owner",
        |window, _| {
            window.try_find("rotation-password").is_none()
                && window.try_find("password-quality").is_none()
        },
    );
    click(&mut app, "close-settings");
    lock(&mut app);
    rotation_secret(&mut app, "unlock-password", &full_password);
    click(&mut app, "unlock");
    app.wait(
        "full password beyond the assessed prefix unlocks the database",
        |window, _| window.try_find("empty-add-group").is_some(),
    );
}

fn advanced(app: &mut Session) {
    app.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
    app.pump();
}

fn editor_advanced(app: &mut Session) {
    // Inspector and editor share the tab IDs; wait for the actual editor before changing tabs.
    app.wait("entry editor is mounted", |window, _| {
        window
            .try_find("save-entry")
            .is_some_and(|item| item.visible())
            && window.try_find("edit-entry").is_none()
    });
    advanced(app);
    app.wait("editor attributes tab is mounted", |window, _| {
        window
            .try_find("add-attribute")
            .is_some_and(|item| item.visible())
    });
}

fn edit_attribute(app: &mut Session, index: usize) {
    app.wait_idle();
    app.wait("addressed attribute edit control is ready", |window, _| {
        window
            .try_find(("edit-attribute", index))
            .is_some_and(|item| item.visible() && item.disabled() != Some(true))
    });
    app.step("edit addressed attribute");
    app.update(|window, cx| window.click(("edit-attribute", index), cx));
    app.pump();
    app.wait("addressed attribute form is mounted", |window, _| {
        window
            .try_find("attribute-protected")
            .is_some_and(|item| item.visible())
            && window
                .try_find("field-ui.key")
                .is_some_and(|item| item.visible())
    });
}

fn attribute_value(window: &gpui_kit::Window) -> gpui_kit::base::test_support::ElementSnapshot {
    let wrapper = window.find("field-value");
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .find(|item| {
            item.path().starts_with(wrapper.path())
                && item.role() == Some(gpui_kit::Role::MultilineTextInput)
        })
        .expect("attribute value is a real native multiline input")
}

fn protected_multiline(app: &mut Session, value: &str) {
    app.update(|window, _| {
        // Hidden surface is still native multiline, but its AX value is public fixed bullets.
        assert!(attribute_value(window).value() == Some("••••••••••••"));
    });
    wait_for_stable_control(app, "field-value");
    app.update(|window, cx| {
        window.click("field-value", cx);
        window.input("PUBLIC ignored while concealed", cx);
    });
    app.pump();
    app.update(|window, _| assert!(attribute_value(window).value() == Some("••••••••••••")));
    click(app, "attribute-reveal");
    wait_for_stable_control(app, "field-value");
    app.step("protected multiline attribute input");
    app.update(|window, cx| {
        window.click("field-value", cx);
        window.press(taypeer_desktop_platform::primary_shortcut!("a"), cx);
        window.input(value, cx);
        assert_eq!(attribute_value(window).focused(), Some(true));
        assert!(attribute_value(window).value() == Some(value));
    });
    app.pump();
    click(app, "attribute-reveal");
    app.update(|window, _| {
        assert!(attribute_value(window).value() == Some("••••••••••••"));
        let wrapper = window.find("field-value");
        assert!(
            gpui_kit::base::test_support::snapshots(window)
                .iter()
                .filter(|item| item.path().starts_with(wrapper.path()))
                .all(|item| item.value() != Some(value)),
            "hidden multiline field must not expose its real AX value"
        );
    });
}

fn attribute_closed(app: &mut Session) {
    app.wait("attribute form acknowledged", |window, _| {
        window.try_find("attribute-protected").is_none()
    });
}

pub(super) fn multiline_attribute_protection_and_keep_survive_reopening() {
    const VALUE: &str = "PUBLIC first line\nPUBLIC second line\n  PUBLIC exact spaces  ";
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "multiline-attribute");
    let path = create(&mut app, &directory.path().join("PUBLIC attribute.taypeer"));
    create_entry(&mut app);
    click(&mut app, "edit-entry");
    editor_advanced(&mut app);
    click(&mut app, "add-attribute");
    fill(&mut app, "field-ui.key", "PUBLIC duplicate baseline");
    // Reopened rows sort by opaque IDs; either addressed duplicate must have the same known value.
    protected_multiline(&mut app, VALUE);
    click(&mut app, "dialog-confirm");
    attribute_closed(&mut app);
    click(&mut app, "add-attribute");
    app.update(|window, _| {
        assert_eq!(window.find("attribute-protected").checked(), Some(true));
    });
    protected_multiline(&mut app, VALUE);
    click(&mut app, "dialog-confirm");
    app.wait(
        "required attribute name leaves the value available for correction",
        |window, _| {
            window.try_find("form-error-ui.key").is_some()
                && window.try_find("attribute-protected").is_some()
        },
    );
    fill(&mut app, "field-ui.key", "PUBLIC duplicate baseline");
    let before = std::fs::read(&path).unwrap();
    let fault = path.with_extension("attribute-fail-once");
    std::fs::write(&fault, b"PUBLIC one-shot pre-command fault").unwrap();
    click(&mut app, "dialog-confirm");
    app.wait("attribute command failure retains the form", |window, _| {
        !fault.exists()
            && window.try_find("form-error").is_some()
            && window.try_find("attribute-protected").is_some()
    });
    assert_eq!(std::fs::read(&path).unwrap(), before);
    click(&mut app, "attribute-protected");
    app.update(|window, _| {
        assert!(
            attribute_value(window).value() == Some(VALUE),
            "command failure must preserve exact input"
        );
    });
    click(&mut app, "attribute-protected");
    click(&mut app, "dialog-confirm");
    attribute_closed(&mut app);
    // Equal names are valid by spec; the acknowledged retry adds a separate addressed attribute.
    app.wait("same-name attributes both remain available", |window, _| {
        window.try_find(("edit-attribute", 0usize)).is_some()
            && window.try_find(("edit-attribute", 1usize)).is_some()
            && window.try_find(("edit-attribute", 2usize)).is_none()
    });
    click(&mut app, "save-entry");
    app.wait(
        "entry with protected multiline attribute saved",
        |window, _| window.try_find("edit-entry").is_some(),
    );
    drop(app);

    let mut app = start(directory.path(), "multiline-attribute-reopened");
    open(&mut app, &path);
    click_title(&mut app);
    click(&mut app, "edit-entry");
    editor_advanced(&mut app);
    edit_attribute(&mut app, 1);
    app.wait("existing hidden attribute form opened", |window, _| {
        window.try_find("attribute-protected").is_some()
    });
    // Cancel is allowed during a readonly reveal; its eventual response cannot reopen the form.
    wait_for_stable_control(&mut app, "attribute-reveal");
    app.update(|window, cx| {
        window.click("attribute-reveal", cx);
        window.press("escape", cx);
    });
    app.pump();
    attribute_closed(&mut app);
    edit_attribute(&mut app, 1);
    app.wait("fresh attribute owner starts concealed", |window, _| {
        window.try_find("attribute-protected").is_some()
            && attribute_value(window).value() == Some("••••••••••••")
    });
    click(&mut app, "attribute-reveal");
    app.wait(
        "explicit Show loads the original protected multiline value",
        |window, _| attribute_value(window).value() == Some(VALUE),
    );
    fill(
        &mut app,
        "field-ui.key",
        "PUBLIC renamed multiline attribute",
    );
    click(&mut app, "dialog-confirm");
    attribute_closed(&mut app);
    // Programmatic revelation does not turn a name-only edit into a replacement.
    edit_attribute(&mut app, 1);
    app.wait(
        "existing attribute form opened concealed again",
        |window, _| {
            window.try_find("attribute-protected").is_some()
                && attribute_value(window).value() == Some("••••••••••••")
        },
    );
    click(&mut app, "attribute-protected");
    app.wait(
        "Protection off explicitly loads the service-owned value",
        |window, _| {
            window.find("attribute-protected").checked() == Some(false)
                && attribute_value(window).value() == Some(VALUE)
        },
    );
    app.update(|window, _| {
        assert_eq!(window.find("attribute-protected").checked(), Some(false));
        assert!(attribute_value(window).value() == Some(VALUE));
    });
    click(&mut app, "dialog-confirm");
    attribute_closed(&mut app);
    click(&mut app, "save-entry");
    app.wait("changed protection saved", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    drop(app);

    let mut app = start(directory.path(), "multiline-attribute-unprotected");
    open(&mut app, &path);
    click_title(&mut app);
    advanced(&mut app);
    app.wait(
        "exact multiline value persists with requested protection",
        |window, _| {
            gpui_kit::base::test_support::snapshots(window)
                .iter()
                .any(|item| item.label() == Some(VALUE))
        },
    );
    click(&mut app, "edit-entry");
    editor_advanced(&mut app);
    edit_attribute(&mut app, 1);
    app.wait("unprotected value is editable", |window, _| {
        window.try_find("attribute-protected").is_some()
            && attribute_value(window).value() == Some(VALUE)
    });
    fill(&mut app, "field-value", "");
    click(&mut app, "dialog-confirm");
    attribute_closed(&mut app);
    click(&mut app, "save-entry");
    app.wait("explicit empty replacement saved", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    drop(app);

    let mut app = start(directory.path(), "multiline-attribute-cleared");
    open(&mut app, &path);
    click_title(&mut app);
    click(&mut app, "edit-entry");
    editor_advanced(&mut app);
    edit_attribute(&mut app, 1);
    app.wait(
        "empty replacement persists rather than Keep",
        |window, _| {
            window.try_find("attribute-protected").is_some()
                && attribute_value(window).value() == Some("")
        },
    );
}
