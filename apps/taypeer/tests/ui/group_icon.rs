// PUBLIC images enter the same group form through the real picker and URL controls.
use super::*;

fn edit_group(app: &mut Session) {
    click(app, "group-menu");
    app.update(|window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    app.pump();
    app.wait("group image controls opened", |window, _| {
        window.try_find("group-image-file").is_some()
            && window.try_find("group-image-url").is_some()
    });
}

fn import_file(app: &mut Session, image: &Path) {
    app.open_paths(Some(vec![image.to_owned()]));
    click(app, "group-image-file");
    app.assert_dialogs_consumed();
    app.wait("the exact form shows its staged image", |window, _| {
        window
            .try_find("group-icon-image")
            .is_some_and(|image| image.visible() && image.label() == Some("Custom image"))
    });
}

pub(super) fn group_images_share_save_cancel_and_lock_lifetime() {
    let directory = tempfile::tempdir().unwrap();
    let image_path = directory.path().join("PUBLIC icon.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([42, 124, 210, 255]))
        .save(&image_path)
        .unwrap();
    let mut app = start(directory.path(), "group-icon");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    click(&mut app, "empty-add-group");
    fill_nowait(&mut app, "field-name", "PUBLIC image group");
    click(&mut app, "save-metadata");
    app.wait("group saved before choosing its image", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    let original = std::fs::read(&path).unwrap();
    edit_group(&mut app);

    click(&mut app, "group-image-url");
    fill_nowait(
        &mut app,
        "field-ui.image_url_label",
        "file:///PUBLIC-unsupported-image.png",
    );
    click(&mut app, "dialog-confirm");
    app.wait(
        "an unsupported URL remains an explicit failed import",
        |window, _| {
            window.try_find("form-error").is_some()
                && window.try_find("image-load-error").is_some()
                && window.try_find("group-icon-image").is_none()
        },
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    click(&mut app, "dialog-cancel");
    app.open_paths(None);
    click(&mut app, "group-image-file");
    app.assert_dialogs_consumed();
    app.wait_idle();
    app.update(|window, _| assert!(window.try_find("group-icon-image").is_none()));

    import_file(&mut app, &image_path);
    fill_nowait(&mut app, "field-name", "PUBLIC cancelled image group");
    assert_eq!(std::fs::read(&path).unwrap(), original);
    click(&mut app, "cancel-metadata");
    app.wait(
        "Cancel discards the staged image and text together",
        |window, _| window.try_find("save-metadata").is_none(),
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);

    edit_group(&mut app);
    app.update(|window, _| assert!(window.try_find("group-icon-image").is_none()));
    app.open_paths(Some(vec![image_path.clone()]));
    app.update(|window, cx| window.click("group-image-file", cx));
    app.system_lock();
    app.wait(
        "lock rejects a picker response before it can stage or revive a form",
        |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find("group-image-file").is_none()
                && window.try_find("group-icon-image").is_none()
        },
    );
    app.assert_dialogs_consumed();
    app.assert_capture_safe();
    assert_eq!(std::fs::read(&path).unwrap(), original);
    drop(app);

    let mut app = start(directory.path(), "group-icon-resumed");
    open(&mut app, &path);
    edit_group(&mut app);
    app.update(|window, _| {
        assert!(window.try_find("group-icon-image").is_none());
        assert_eq!(
            observed_input(window, "field-name").value(),
            Some("PUBLIC image group")
        );
    });
    import_file(&mut app, &image_path);
    fill_nowait(&mut app, "field-name", "PUBLIC saved image group");
    fill_nowait(
        &mut app,
        "field-ui.description",
        "PUBLIC saved image description",
    );
    click(&mut app, "save-metadata");
    app.wait(
        "Save confirms one complete group form with its image",
        |window, _| window.try_find("save-metadata").is_none(),
    );
    assert_ne!(std::fs::read(&path).unwrap(), original);
    drop(app);
    std::fs::remove_file(&image_path).unwrap();

    let mut app = start(directory.path(), "group-icon-confirmed");
    open(&mut app, &path);
    edit_group(&mut app);
    app.wait(
        "the embedded image survives reopening without its source file",
        |window, _| {
            window
                .try_find("group-icon-image")
                .is_some_and(|image| image.visible())
        },
    );
    app.update(|window, _| {
        assert_eq!(
            observed_input(window, "field-name").value(),
            Some("PUBLIC saved image group")
        );
        assert_eq!(
            observed_input(window, "field-ui.description").value(),
            Some("PUBLIC saved image description")
        );
    });
}
