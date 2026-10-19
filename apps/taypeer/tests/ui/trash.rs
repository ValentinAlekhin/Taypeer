// Real trash handlers, exact lifecycle reviews and durable reopen outcomes.
use super::*;

fn portable(directory: &Path, scenario: &'static str) -> Session {
    Session::new_portable(
        directory,
        Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
        scenario,
    )
}
fn trash_cell(
    window: &gpui_kit::Window,
    name: &str,
) -> Option<gpui_kit::base::test_support::ElementSnapshot> {
    gpui_kit::base::test_support::snapshots(window).into_iter().find(|element| {
        matches!(element.path().last(), Some(gpui_kit::ElementId::Name(id)) if id.starts_with("trash-cell-") && id.ends_with("-0"))
            && element.label() == Some(name)
    })
}
fn choose_trash(app: &mut Session, name: &str) {
    app.wait_idle();
    app.wait("retained trash row is visible", |window, _| {
        window.try_find("trash-working").is_none()
            && trash_cell(window, name).is_some_and(|row| row.visible())
    });
    app.update(|window, cx| {
        let row = trash_cell(window, name).expect("retained trash row");
        window.click(row.path().last().unwrap().clone(), cx);
    });
    app.pump();
    app.wait("trash selection is acknowledged", |window, _| {
        window
            .try_find("trash-selection")
            .is_some_and(|selection| selection.label() == Some(name))
    });
}
fn tree_rows(window: &gpui_kit::Window) -> Vec<gpui_kit::ElementId> {
    gpui_kit::base::test_support::snapshots(window)
        .into_iter()
        .filter_map(|element| {
            let id = element.path().last()?;
            matches!(id, gpui_kit::ElementId::Name(name) if name.starts_with("group-node-"))
                .then(|| id.clone())
        })
        .collect()
}
fn show_trash(app: &mut Session) {
    app.wait_idle();
    click(app, "trash");
    app.wait("trash screen is open", |window, _| {
        window.try_find("trash-screen").is_some()
    });
    app.wait_idle();
}
fn trash_group(app: &mut Session) {
    click(app, "group-menu");
    app.update(|window, cx| {
        window.press("up", cx);
        window.press("enter", cx);
    });
    app.pump();
    app.wait_idle();
    app.wait(
        "group is durably removed from the ordinary tree",
        |window, _| window.try_find("empty-add-group").is_some(),
    );
}
fn reviewed(app: &mut Session) {
    app.wait(
        "exact lifecycle selection is ready for review",
        |window, _| window.try_find("trash-review-counts").is_some(),
    );
}
fn restored(app: &mut Session) {
    app.wait("lifecycle confirmation is acknowledged", |window, _| {
        window.try_find("trash-review").is_none()
    });
    app.wait_idle();
}
fn restore_selected(app: &mut Session) {
    click(app, "restore-trash");
    app.wait("restore destination is available", |window, _| {
        window.try_find("trash-destination").is_some()
    });
    click(app, "trash-confirm");
    reviewed(app);
    click(app, "trash-confirm");
    restored(app);
}

pub(super) fn trash_layout_keeps_toolbar_and_actions_in_view() {
    for (width, height, font) in [(1100., 720., 14), (1320., 820., 16), (1440., 980., 18)] {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("preferences.toml"),
            format!("language = \"ru\"\ntheme = \"dark\"\nfont_size = {font}\ngroup_width = 224\nentry_width = 520\n"),
        )
        .unwrap();
        let mut app = Session::with_viewport(
            directory.path(),
            Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
            "trash-layout",
            gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)),
        );
        create(&mut app, &directory.path().join("PUBLIC trash layout.taypeer"));
        create_entry(&mut app);
        let long_name = "PUBLIC длинное название группы ".repeat(100);
        click(&mut app, "group-menu");
        app.update(|window, cx| {
            window.press("down", cx);
            window.press("down", cx);
            window.press("enter", cx);
        });
        app.pump();
        fill(&mut app, "field-name", &long_name);
        click(&mut app, "save-metadata");
        app.wait("long group name is saved", |window, _| {
            window.try_find("save-metadata").is_none()
        });
        trash_group(&mut app);
        show_trash(&mut app);
        choose_trash(&mut app, &long_name);
        app.update(|window, _| {
            let toolbar = window.find("trash-toolbar").bounds();
            let table = window.find("trash-table-region").bounds();
            let selection = window.find("trash-selection").bounds();
            let restore = window.find("restore-trash").bounds();
            assert!(toolbar.origin.y < gpui_kit::px(64.));
            assert!(table.origin.y >= toolbar.bottom());
            assert!(table.origin.y - toolbar.bottom() <= gpui_kit::px(32.));
            assert!(table.size.height < gpui_kit::px(200.));
            assert!(selection.origin.y >= table.bottom());
            assert!(selection.origin.y - table.bottom() <= gpui_kit::px(32.));
            assert_eq!(window.find("trash-selection").label(), Some(long_name.as_str()));
            assert!(selection.size.height < gpui_kit::px(48.));
            assert!(restore.bottom() < gpui_kit::px(height - 28.));
        });
        restore_selected(&mut app);
        app.update(|window, _| {
            assert!(window.find("trash-empty").visible());
            assert!(window.find("trash-toolbar").bounds().origin.y < gpui_kit::px(64.));
            let table = window.find("trash-table-region").bounds();
            assert!(table.size.height < gpui_kit::px(200.));
            assert!(window.find("trash-empty").bounds().bottom() <= table.bottom());
        });
        if width == 1100. {
            app.update(|window, cx| {
                window.click(tree_rows(window).into_iter().next().unwrap(), cx);
            });
            app.pump();
            for index in 0..20 {
                click(&mut app, "new-entry");
                fill(&mut app, "field-name", &format!("PUBLIC overflow {index:02}"));
                click(&mut app, "save-entry");
                app.wait("overflow fixture entry is saved", |window, _| {
                    window.try_find("save-entry").is_none()
                        && window.try_find("edit-entry").is_some()
                });
            }
            trash_group(&mut app);
            show_trash(&mut app);
            app.update(|window, _| {
                let table = window.find("trash-table-region").bounds();
                let restore = window.find("restore-trash");
                assert!(table.size.height > gpui_kit::px(300.));
                assert!(restore.visible());
                assert!(restore.bounds().origin.y >= table.bottom());
                assert!(restore.bounds().bottom() < gpui_kit::px(height - 28.));
            });
        }
    }
}

pub(super) fn trash_restores_a_group_with_its_retained_entries() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = portable(directory.path(), "trash-group-restore");
    let path = create(
        &mut app,
        &directory.path().join("PUBLIC trash group.taypeer"),
    );
    create_entry(&mut app);
    trash_group(&mut app);
    let trashed = std::fs::read(&path).unwrap();
    show_trash(&mut app);
    choose_trash(&mut app, "PUBLIC group");
    click(&mut app, "restore-trash");
    app.wait(
        "top-level group restoration can be reviewed",
        |window, _| window.try_find("trash-destination").is_some(),
    );
    click(&mut app, "trash-confirm");
    reviewed(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), trashed);
    click(&mut app, "trash-cancel");
    restored(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), trashed);
    restore_selected(&mut app);
    app.wait("restored subtree leaves the trash", |window, _| {
        trash_cell(window, "PUBLIC group").is_none() && trash_cell(window, "PUBLIC entry").is_none()
    });
    app.wait_idle();
    app.step("return from trash through the restored sidebar group");
    app.update(|window, cx| {
        let group = tree_rows(window)
            .into_iter()
            .next()
            .expect("restored group is present in the native sidebar tree");
        assert!(window.find(group.clone()).visible());
        window.click(group, cx);
    });
    app.pump();
    app.wait(
        "restored group opens its ordinary entry list",
        |window, _| {
            window.try_find("trash-screen").is_none()
                && title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        },
    );
    click_title(&mut app);
    app.wait(
        "restored entry opens its saved ordinary fields",
        |window, _| {
            window
                .try_find("read-None-Username")
                .is_some_and(|field| field.label() == Some("PUBLIC user"))
        },
    );
    show_trash(&mut app);
    app.step("return from trash through the already selected sidebar group");
    app.update(|window, cx| {
        let group = tree_rows(window).into_iter().next().unwrap();
        assert_eq!(window.find(group.clone()).selected(), Some(true));
        window.click(group, cx);
    });
    app.pump();
    app.wait(
        "the same selected group returns to its ordinary entry list",
        |window, _| {
            window.try_find("trash-screen").is_none()
                && title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        },
    );
    click_title(&mut app);
    app.wait(
        "same-group navigation retains the saved entry",
        |window, _| {
            window
                .try_find("read-None-Username")
                .is_some_and(|field| field.label() == Some("PUBLIC user"))
        },
    );
    drop(app);

    let mut reopened = portable(directory.path(), "trash-group-restore-reopened");
    open(&mut reopened, &path);
    reopened.wait("restored entry content survives reopen", |window, _| {
        title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
    });
    click_title(&mut reopened);
    reopened.wait("restored ordinary fields survive reopen", |window, _| {
        window
            .try_find("read-None-Username")
            .is_some_and(|field| field.label() == Some("PUBLIC user"))
    });
    show_trash(&mut reopened);
    reopened.wait("restored subtree remains absent from trash", |window, _| {
        window.try_find("trash-empty").is_some()
    });
}

pub(super) fn trash_restores_to_an_active_group_and_retries_a_partial_purge() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = portable(directory.path(), "trash-active-destination");
    let path = create(
        &mut app,
        &directory.path().join("PUBLIC destination.taypeer"),
    );
    create_entry(&mut app);
    trash_group(&mut app);
    show_trash(&mut app);
    choose_trash(&mut app, "PUBLIC entry");
    click(&mut app, "restore-trash");
    app.wait(
        "missing destination leaves the chooser available",
        |window, _| {
            window.try_find("trash-destination").is_some()
                && window.try_find("trash-confirm").is_some()
        },
    );
    let before_destination = std::fs::read(&path).unwrap();
    click(&mut app, "trash-confirm");
    app.update(|window, cx| window.press("enter", cx));
    app.pump();
    app.wait_idle();
    app.update(|window, _| {
        assert!(window.find("trash-destination").visible());
        assert!(window.try_find("trash-review-counts").is_none());
        assert!(window.try_find("trash-progress").is_none());
        assert!(window.try_find("trash-error").is_none());
    });
    assert_eq!(std::fs::read(&path).unwrap(), before_destination);

    wait_for_stable_control(&mut app, "trash-create-group");
    app.step("navigation revokes the deferred destination form");
    app.update(|window, cx| {
        window.click("trash-create-group", cx);
        // The trash handler closes its chooser first; navigation then revokes that owner
        // before the separately deferred metadata form may read the workspace.
        window.defer(cx, |window, cx| window.click("settings", cx));
    });
    app.wait(
        "Settings remains free of the stale destination form",
        |window, _| {
            window.try_find("settings-view").is_some()
                && window.try_find("close-settings").is_some()
                && window.try_find("trash-destination").is_none()
                && window.try_find("save-metadata").is_none()
        },
    );
    app.wait_idle();
    app.update(|window, _| assert!(window.try_find("save-metadata").is_none()));
    assert_eq!(std::fs::read(&path).unwrap(), before_destination);
    click(&mut app, "close-settings");
    show_trash(&mut app);
    choose_trash(&mut app, "PUBLIC entry");
    click(&mut app, "restore-trash");
    app.wait(
        "current trash owner can create its destination",
        |window, _| window.try_find("trash-create-group").is_some(),
    );
    click(&mut app, "trash-create-group");
    app.wait(
        "destination group uses the real metadata form",
        |window, _| window.try_find("save-metadata").is_some(),
    );
    fill_nowait(&mut app, "field-name", "PUBLIC active destination");
    click(&mut app, "save-metadata");
    app.wait("active destination is durably created", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    app.wait_idle();
    choose_trash(&mut app, "PUBLIC entry");
    click(&mut app, "restore-trash");
    app.wait("active destination picker is ready", |window, _| {
        window.try_find("trash-destination").is_some()
    });
    click(&mut app, "trash-destination");
    app.update(|window, cx| {
        window.press("down", cx);
        window.press("enter", cx);
    });
    app.pump();
    click(&mut app, "trash-confirm");
    reviewed(&mut app);
    click(&mut app, "trash-confirm");
    restored(&mut app);
    app.wait(
        "entry is restored outside its still-trashed parent",
        |window, _| {
            trash_cell(window, "PUBLIC entry").is_none()
                && trash_cell(window, "PUBLIC group").is_some()
        },
    );

    let before_groups = app.update(|window, _| tree_rows(window));
    click(&mut app, "add-group");
    fill_nowait(&mut app, "field-name", "PUBLIC other trashed group");
    click(&mut app, "save-metadata");
    app.wait("second purge root is saved", |window, _| {
        window.try_find("save-metadata").is_none()
    });
    app.wait_idle();
    app.update(|window, cx| {
        let group = tree_rows(window)
            .into_iter()
            .find(|id| !before_groups.contains(id))
            .expect("new active group in native tree");
        window.click(group, cx);
    });
    app.pump();
    app.wait_idle();
    // There is another active destination, so deletion need not show the empty-tree state.
    click(&mut app, "group-menu");
    app.update(|window, cx| {
        window.press("up", cx);
        window.press("enter", cx);
    });
    app.pump();
    app.wait_idle();
    show_trash(&mut app);
    app.wait("both independent purge roots are visible", |window, _| {
        trash_cell(window, "PUBLIC group").is_some()
            && trash_cell(window, "PUBLIC other trashed group").is_some()
    });
    let before = std::fs::read(&path).unwrap();
    click(&mut app, "empty-trash");
    reviewed(&mut app);
    click(&mut app, "trash-cancel");
    restored(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    click(&mut app, "empty-trash");
    reviewed(&mut app);
    let hold = path.with_extension("hold-after");
    let fail = path.with_extension("fail-before");
    std::fs::write(&hold, b"PUBLIC hold first purge ACK").unwrap();
    click(&mut app, "trash-confirm");
    app.wait("first purge reached durable publication", |_, _| {
        path.with_extension("committed").exists()
    });
    std::fs::write(&fail, b"PUBLIC refuse later purge publication").unwrap();
    std::fs::remove_file(&hold).unwrap();
    app.wait(
        "partial purge stops with exact retry and explicit progress",
        |window, _| {
            window.try_find("trash-error").is_some()
                && window
                    .try_find("trash-progress")
                    .and_then(|progress| progress.label().map(str::to_owned))
                    .is_some_and(|label| label.contains('1') && label.contains('2'))
        },
    );
    let partial = std::fs::read(&path).unwrap();
    assert_ne!(partial, before);
    click(&mut app, "trash-cancel");
    app.update(|window, _| assert!(window.find("trash-review").visible()));
    std::fs::remove_file(fail).unwrap();
    click(&mut app, "trash-confirm");
    restored(&mut app);
    app.wait(
        "the confirmed disjoint batch empties the trash",
        |window, _| window.try_find("trash-empty").is_some(),
    );
    drop(app);

    let mut reopened = portable(directory.path(), "trash-partial-purge-reopened");
    open(&mut reopened, &path);
    reopened.wait(
        "purge preserves the separately restored entry",
        |window, _| title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry")),
    );
    show_trash(&mut reopened);
    reopened.wait("purge is durable after reopen", |window, _| {
        window.try_find("trash-empty").is_some()
    });
}

pub(super) fn trash_lock_revokes_a_purge_after_durable_publication() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = portable(directory.path(), "trash-purge-lock");
    let path = create(
        &mut app,
        &directory.path().join("PUBLIC locked purge.taypeer"),
    );
    create_entry(&mut app);
    trash_group(&mut app);
    show_trash(&mut app);
    click(&mut app, "empty-trash");
    reviewed(&mut app);
    let hold = path.with_extension("hold-after");
    std::fs::write(&hold, b"PUBLIC hold purge ACK before lock").unwrap();
    click(&mut app, "trash-confirm");
    app.wait("purge is durably published before locking", |_, _| {
        path.with_extension("committed").exists()
    });
    let committed = std::fs::read(&path).unwrap();
    app.system_lock();
    app.wait(
        "lock removes trash contents and the retained confirmation",
        |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find("trash-screen").is_none()
                && window.try_find("trash-review").is_none()
        },
    );
    app.assert_capture_safe();
    assert!(
        app.worker_controls()
            .iter()
            .all(|control| !control.is_open())
    );
    std::fs::remove_file(hold).unwrap();
    drop(app);
    assert_eq!(std::fs::read(&path).unwrap(), committed);
    let mut reopened = portable(directory.path(), "trash-purge-lock-reopened");
    open(&mut reopened, &path);
    reopened.wait("purged subtree is absent after reopening", |window, _| {
        window.try_find("empty-add-group").is_some()
    });
    show_trash(&mut reopened);
    reopened.wait(
        "late acknowledgement cannot revive purged rows",
        |window, _| window.try_find("trash-empty").is_some(),
    );
    assert_eq!(std::fs::read(&path).unwrap(), committed);
}
