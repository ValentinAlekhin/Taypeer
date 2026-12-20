//! Real UI events against isolated public fixtures and process workers.
fn main() {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    desktop::run();
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    println!("UI scenarios require macOS or Linux; portable components are checked separately");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod desktop {
    use gpui_kit::test::TestWindowExt;
    use std::path::Path;
    use std::time::{Duration, Instant};
    use taypeer::testing::Session;

    fn title_cell(
        window: &gpui_kit::Window,
    ) -> Option<gpui_kit::base::test_support::ElementSnapshot> {
        gpui_kit::base::test_support::snapshots(window).into_iter().find(|e| {
            e.path().last().is_some_and(|id| matches!(id,
                gpui_kit::ElementId::Name(name) if name.starts_with("entry-cell-") && name.ends_with("-name")))
        })
    }

    fn click_title(app: &mut Session) {
        app.update(|window, cx| {
            let cell = title_cell(window).expect("entry title cell");
            window.click(cell.path().last().unwrap().clone(), cx);
        });
        app.pump();
    }

    const PASSWORD: &str = "PUBLIC-UI-password-42";
    fn assert_inter_typography(window: &gpui_kit::Window, cx: &gpui_kit::App) {
        use gpui_kit::{Font, FontWeight, TextRun, component::ActiveTheme, px};

        assert_eq!(cx.theme().font_family.as_ref(), "Inter");
        let text = "Taypeer · Настройки 0123456789";
        for weight in [
            FontWeight::NORMAL,
            FontWeight::MEDIUM,
            FontWeight::SEMIBOLD,
            FontWeight::BOLD,
        ] {
            let font = Font {
                family: cx.theme().font_family.clone(),
                weight,
                ..Default::default()
            };
            let font_id = cx.text_system().resolve_font(&font);
            assert_eq!(
                cx.text_system()
                    .get_font_for_id(font_id)
                    .unwrap()
                    .family
                    .as_ref(),
                "Inter",
                "UI font must resolve without falling back to the system family"
            );
            let line = window.text_system().shape_line(
                text.into(),
                px(16.),
                &[TextRun {
                    len: text.len(),
                    font,
                    ..Default::default()
                }],
                None,
            );
            assert!(!line.runs.is_empty());
            assert!(line.width() > px(0.));
            assert!(line.runs.iter().all(|run| run.font_id == font_id));
            assert!(
                line.runs
                    .iter()
                    .flat_map(|run| &run.glyphs)
                    .all(|glyph| glyph.id.0 != 0)
            );
        }
    }

    fn start(directory: &Path, scenario: &'static str) -> Session {
        Session::new(
            directory,
            Path::new(env!("CARGO_BIN_EXE_taypeer-ui-worker")),
            scenario,
        )
    }
    fn wait_for_stable_control(app: &mut Session, id: &'static str) {
        let mut previous = None;
        let mut stable_since = Instant::now();
        // Kit's click renders between locating the target and mouse-down. Its
        // dialog animation uses wall time, not Session's virtual executor clock.
        app.wait(id, |window, _| {
            let bounds = window
                .try_find(id)
                .filter(|item| item.visible())
                .map(|item| item.bounds());
            if bounds.is_none() || bounds != previous {
                previous = bounds;
                stable_since = Instant::now();
                return false;
            }
            stable_since.elapsed() >= Duration::from_millis(50)
        });
    }
    fn click(app: &mut Session, id: &'static str) {
        app.wait_idle();
        wait_for_stable_control(app, id);
        app.step(id);
        app.update(|window, cx| {
            assert!(window.find(id).visible(), "control must be visible: {id}");
            assert_ne!(
                window.find(id).disabled(),
                Some(true),
                "control must accept input: {id}"
            );
            window.click(id, cx);
        });
        app.pump();
    }
    fn click_disabled(app: &mut Session, id: &'static str) {
        app.wait_idle();
        wait_for_stable_control(app, id);
        app.step(id);
        app.update(|window, cx| {
            assert_eq!(window.find(id).disabled(), Some(true), "{id}");
            window.click(id, cx);
        });
        app.pump();
        app.wait_idle();
    }
    fn observed_input(
        window: &gpui_kit::Window,
        id: &'static str,
    ) -> gpui_kit::base::test_support::ElementSnapshot {
        let wrapper = window.find(id);
        if wrapper.value().is_some() {
            return wrapper;
        }
        gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .find(|element| {
                element.path().starts_with(wrapper.path())
                    && element.visible()
                    && element.value().is_some()
            })
            .unwrap_or(wrapper)
    }

    // The pause action is present while startup owns the receive form.
    fn wait_receive_ready(app: &mut Session) {
        app.wait("receive service ready", |window, _| {
            window
                .try_find("connect-invitation")
                .is_some_and(|button| button.visible())
                && window.try_find("pause-receive").is_none()
        });
    }

    // Callers open unfiltered Settings before selecting an actual sidebar group.
    fn select_database_settings_group(app: &mut Session, group: &'static str) {
        let expanded = app.update(|window, _| {
            window
                .within("settings-sidebar")
                .try_find(group)
                .is_some_and(|item| item.visible())
        });
        if !expanded {
            app.update(|window, cx| window.within("settings-sidebar").click("0-1", cx));
            app.pump();
        }
        app.wait("database Settings group is visible", |window, _| {
            window
                .within("settings-sidebar")
                .try_find(group)
                .is_some_and(|item| item.visible())
        });
        app.update(|window, cx| window.within("settings-sidebar").click(group, cx));
        app.pump();
    }

    fn fill_nowait(app: &mut Session, id: &'static str, value: &str) {
        wait_for_stable_control(app, id);
        app.step(id);
        app.update(|window, cx| {
            assert_ne!(
                window.find(id).disabled(),
                Some(true),
                "input enabled: {id}"
            );
            window.click(id, cx);
            window.press(taypeer_desktop_platform::primary_shortcut!("a"), cx);
        });
        app.pump();
        app.update(|window, cx| {
            if value.is_empty() {
                window.press("backspace", cx);
            } else {
                window.input(value, cx);
            }
            assert_eq!(observed_input(window, id).focused(), Some(true));
            if !id.contains("password") {
                assert!(
                    observed_input(window, id).value() == Some(value),
                    "input did not accept the expected text: {id}"
                );
            }
        });
        app.pump();
    }
    fn fill(app: &mut Session, id: &'static str, value: &str) {
        fill_nowait(app, id, value);
        app.wait_idle();
    }
    fn create(app: &mut Session, path: &Path) -> std::path::PathBuf {
        click(app, "welcome-create");
        fill(app, "field-name", "PUBLIC database");
        fill(app, "field-password", PASSWORD);
        fill(app, "field-confirm_password", PASSWORD);
        fill(app, "field-ui.kdf_seconds", "0.5");
        click(app, "dialog-confirm");
        app.assert_dialogs_consumed();
        app.wait("database created", |window, _| {
            window.try_find("empty-add-group").is_some()
        });
        let profile = path.parent().unwrap().join("profile");
        app.wait("created path persisted", |_, _| {
            taypeer_settings_ui::local_settings::LocalSettings::load(&profile)
                .is_ok_and(|settings| !settings.recent.is_empty())
        });
        let settings = taypeer_settings_ui::local_settings::LocalSettings::load(&profile).unwrap();
        let actual = settings
            .recent
            .last()
            .expect("created catalog item")
            .path
            .clone();
        assert!(
            actual.starts_with(profile.canonicalize().unwrap()),
            "host selects internal working directory"
        );
        assert!(actual.is_file(), "creation must publish a file");
        assert!(
            !path.exists(),
            "creation must not ask for an external destination"
        );
        actual
    }
    fn create_entry(app: &mut Session) {
        click(app, "empty-add-group");
        fill(app, "field-name", "PUBLIC group");
        click(app, "save-metadata");
        app.wait("group saved", |window, _| {
            window.try_find("save-metadata").is_none()
        });
        click(app, "new-entry");
        app.wait("editor opened", |window, _| {
            window.try_find("field-name").is_some()
        });
        fill(app, "field-name", "PUBLIC entry");
        fill(app, "field-username", "PUBLIC user");
        fill(app, "field-password", "PUBLIC secret");
        click(app, "save-entry");
        app.wait("entry saved", |window, _| {
            window.try_find("edit-entry").is_some() && title_cell(window).is_some()
        });
        app.update(|window, _| {
            assert_eq!(
                title_cell(window).expect("entry title cell").label(),
                Some("PUBLIC entry")
            )
        });
    }
    fn recent_databases_survive_restart() {
        use taypeer_settings_ui::local_settings::LocalSettings;

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("PUBLIC-recent.taypeer");
        let profile = directory.path().join("profile");
        let mut app = start(directory.path(), "recent-databases");
        let path = create(&mut app, &path);
        app.wait("recent database persisted", |_, _| {
            LocalSettings::load(&profile)
                .is_ok_and(|settings| settings.recent.iter().any(|item| item.path == path))
        });
        drop(app);

        let settings = LocalSettings::load(&profile).unwrap();
        assert_eq!(settings.recent.len(), 1);
        let id = format!("recent-database-{}", settings.recent[0].database.as_str());
        std::fs::write(
            directory.path().join("preferences.toml"),
            "language = \"ru\"\ntheme = \"dark\"\nfont_size = 16\ngroup_width = 224\nentry_width = 480\n",
        )
        .unwrap();
        let mut welcome = start(directory.path(), "recent-databases-welcome");
        welcome.wait("saved recent database shown on welcome", |window, _| {
            window
                .try_find(id.clone())
                .is_some_and(|item| item.visible())
                && window.try_find("welcome-open").is_some()
                && window.try_find("unlock").is_none()
        });
        welcome.update(|window, _| {
            let open = window.find("welcome-open").bounds();
            let create = window.find("welcome-create").bounds();
            let recent = window.find(id.clone()).bounds();
            let receive = window.find("welcome-receive").bounds();
            assert_eq!(open.origin.y, create.origin.y);
            assert!(open.origin.x < create.origin.x);
            assert!(recent.origin.y > open.origin.y + open.size.height);
            assert!(receive.origin.y > recent.origin.y + recent.size.height);
            assert!(window.try_find("welcome-import").is_none());
        });
        if welcome.captures_enabled() {
            welcome
                .capture_checkpoint("welcome-with-recent")
                .expect("safe dark welcome PNG");
        }
        drop(welcome);
        std::fs::write(
            directory.path().join("preferences.toml"),
            "language = \"ru\"\ntheme = \"light\"\nfont_size = 16\ngroup_width = 224\nentry_width = 480\n",
        )
        .unwrap();
        let mut light = start(directory.path(), "recent-databases-welcome-light");
        light.wait("recent database shown in light theme", |window, _| {
            window
                .try_find(id.clone())
                .is_some_and(|item| item.visible())
        });
        if light.captures_enabled() {
            light
                .capture_checkpoint("welcome-with-recent")
                .expect("safe light welcome PNG");
        }
        drop(light);
        let mut locked = start(directory.path(), "unlock-layout");
        locked.wait("recent file ready for unlock layout", |window, _| {
            window.try_find(id.clone()).is_some()
        });
        locked.update(|window, cx| window.click(id.clone(), cx));
        locked.wait("unlock layout shown", |window, _| {
            window.try_find("unlock-back").is_some()
        });
        locked.update(|window, _| {
            let input = window.find("unlock-password").bounds();
            let back = window.find("unlock-back").bounds();
            let unlock = window.find("unlock").bounds();
            assert_eq!(window.find("unlock-password").focused(), Some(true));
            #[cfg(target_os = "macos")]
            assert!(window.find("unlock-touch-id").visible());
            #[cfg(target_os = "linux")]
            assert!(window.try_find("unlock-touch-id").is_none());
            assert!(back.origin.y > input.origin.y + input.size.height);
            assert_eq!(back.origin.y, unlock.origin.y);
            assert!(back.origin.x < unlock.origin.x);
        });
        drop(locked);
        let mut reopened = start(directory.path(), "recent-databases");
        reopened.wait("recent database visible after restart", |window, _| {
            window
                .try_find(id.clone())
                .is_some_and(|item| item.visible())
        });
        assert!(reopened.worker_controls().is_empty());
        reopened.update(|window, cx| {
            assert!(window.find("welcome-open").visible());
            assert!(window.try_find("unlock").is_none());
            assert_eq!(
                window.find(id.clone()).label(),
                Some(path.to_str().unwrap())
            );
            // Kit reports no explicit enabled flag; the real click and unlock below
            // verify that this visible control accepts input.
            window.click(id.clone(), cx);
        });
        reopened.wait("recent database requires password", |window, _| {
            window.try_find("unlock").is_some()
        });
        assert!(reopened.worker_controls().is_empty());
        fill(&mut reopened, "unlock-password", "PUBLIC discarded input");
        click(&mut reopened, "unlock-back");
        reopened.wait("back returns to recent files", |window, _| {
            window.try_find("welcome-open").is_some()
        });
        reopened.update(|window, cx| window.click(id.clone(), cx));
        reopened.wait("fresh unlock input after back", |window, _| {
            window.try_find("unlock-password").is_some()
        });
        reopened.assert_capture_safe();
        unlock(&mut reopened);
        reopened.wait("recent database opened", |window, _| {
            window.try_find("empty-add-group").is_some()
        });
    }

    fn creation_and_editing_survive_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("PUBLIC.taypeer");
        let mut app = start(directory.path(), "editing");
        let path = create(&mut app, &path);
        create_entry(&mut app);
        click(&mut app, "edit-entry");
        app.wait("edit ready", |window, _| {
            window.try_find("field-name").is_some()
        });
        fill(&mut app, "field-name", "PUBLIC edited");
        app.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
        app.pump();
        app.wait("attribute action enabled", |window, _| {
            window
                .try_find("add-attribute")
                .is_some_and(|e| e.disabled() != Some(true))
        });
        click(&mut app, "add-attribute");
        app.wait("attribute form opened", |window, _| {
            window.try_find("field-ui.key").is_some()
        });
        fill(&mut app, "field-ui.key", "PUBLIC attribute");
        click(&mut app, "attribute-protected");
        fill(&mut app, "field-value", "PUBLIC value");
        click(&mut app, "dialog-confirm");
        app.wait("attribute accepted", |window, _| {
            window.try_find("dialog-confirm").is_none()
        });
        click(&mut app, "save-entry");
        app.wait("edited entry saved", |window, _| {
            window.try_find("edit-entry").is_some()
                && title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC edited"))
        });
        drop(app);
        let mut reopened = start(directory.path(), "editing");
        open(&mut reopened, &path);
        reopened.wait("reopened saved entry", |window, _| {
            title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC edited"))
        });
        click_title(&mut reopened);
        reopened.wait("saved details", |window, _| {
            window
                .try_find("read-None-Username")
                .is_some_and(|e| e.label() == Some("PUBLIC user"))
        });
        reopened.update(|window, cx| window.within("entry-tabs").click(1usize, cx));
        reopened.wait("saved attribute", |window, _| {
            gpui_kit::base::test_support::snapshots(window)
                .iter()
                .any(|e| e.label() == Some("PUBLIC value"))
        });
    }
    fn unlock(app: &mut Session) {
        app.wait("unlock screen", |window, _| {
            window.try_find("unlock-password").is_some()
        });
        fill(app, "unlock-password", PASSWORD);
        click(app, "unlock");
        app.wait("unlocked", |window, _| {
            window.try_find("new-entry").is_some()
        });
    }
    fn open(app: &mut Session, path: &Path) {
        app.open_paths(Some(vec![path.to_owned()]));
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!("o"), cx));
        app.pump();
        app.assert_dialogs_consumed();
        unlock(app);
    }
    fn locking_automatically_resumes_the_encrypted_draft() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "lock");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        click(&mut app, "edit-entry");
        app.wait("edit ready", |window, _| {
            window.try_find("field-name").is_some()
        });
        fill(&mut app, "field-name", "PUBLIC draft");
        fill(&mut app, "field-ui.expires", "unfinished");
        click(&mut app, "editor-password-eye");
        app.wait("protected value revealed", |window, _| {
            window
                .try_find("field-password")
                .is_some_and(|e| e.value() == Some("PUBLIC secret"))
        });
        let controls = app.worker_controls();
        assert_eq!(controls.len(), 1);
        app.system_lock();
        app.wait("locked editor removed", |window, _| {
            window.try_find("unlock").is_some()
                && window.try_find("field-name").is_none()
                && window.try_find("field-password").is_none()
        });
        for control in controls {
            assert!(!control.is_open());
            assert!(control.wait_closed().unwrap().error.is_none());
        }
        app.system_active();
        unlock(&mut app);

        app.wait("draft restored", |window, _| {
            window
                .try_find("field-name")
                .is_some_and(|e| e.value() == Some("PUBLIC draft"))
        });
        app.update(|window, _| {
            assert!(
                window.find("field-password").value().is_none(),
                "resuming a draft must keep the protected value hidden"
            );
        });
        // A fresh editor's eye requests Keep from the service. Revoke before
        // polling that real response, then resume the encrypted draft again.
        app.update(|window, cx| window.click("editor-password-eye", cx));
        let controls = app.worker_controls();
        assert_eq!(controls.len(), 1);
        app.system_lock();
        app.wait("pending reveal revoked", |window, _| {
            window.try_find("unlock").is_some() && window.try_find("field-password").is_none()
        });
        for control in controls {
            assert!(!control.is_open());
            assert!(control.wait_closed().unwrap().error.is_none());
        }
        app.system_active();
        unlock(&mut app);
        app.wait("draft restored after pending reveal", |window, _| {
            window
                .try_find("field-name")
                .is_some_and(|e| e.value() == Some("PUBLIC draft"))
        });
        app.update(|window, _| {
            assert!(
                window.find("field-password").value().is_none(),
                "a revoked reveal must not repopulate the resumed input"
            );
        });
        click(&mut app, "editor-password-eye");
        app.wait(
            "protected password retained in resumed draft",
            |window, _| {
                window
                    .try_find("field-password")
                    .is_some_and(|e| e.value() == Some("PUBLIC secret"))
            },
        );
        fill(&mut app, "field-ui.expires", "");
        click(&mut app, "save-entry");
        app.wait("restored draft saved", |window, _| {
            window.try_find("edit-entry").is_some()
                && title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC draft"))
        });
        drop(app);
        let mut app = start(directory.path(), "lock-password-reopened");
        open(&mut app, &path);
        click_title(&mut app);
        click(&mut app, "edit-entry");
        click(&mut app, "editor-password-eye");
        app.wait("protected password retained durably", |window, _| {
            window
                .try_find("field-password")
                .is_some_and(|e| e.value() == Some("PUBLIC secret"))
        });
    }

    fn two_devices_join_and_exchange() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut a = start(first.path(), "exchange-a");
        let mut b = start(second.path(), "exchange-b");
        create(&mut a, &first.path().join("PUBLIC.taypeer"));
        create_entry(&mut a);
        click(&mut a, "settings");
        a.wait("database Settings available", |window, _| {
            window.try_find("settings-view").is_some()
                && window.within("settings-sidebar").try_find("0-1").is_some()
        });
        select_database_settings_group(&mut a, "0-1-2");
        click(&mut a, "devices");
        a.wait("sharing available", |window, _| {
            window
                .try_find("share-database")
                .is_some_and(|e| e.disabled() != Some(true))
        });
        click(&mut a, "share-database");
        a.wait("invitation created", |window, _| {
            window.try_find("copy-invitation").is_some()
        });
        assert_eq!(
            a.capture_checkpoint("invitation-forbidden").unwrap_err(),
            "PNG forbidden for sensitive UI or closed window"
        );
        click(&mut a, "copy-invitation");
        a.transfer_clipboard_to(&mut b);
        click(&mut b, "welcome-receive");
        wait_receive_ready(&mut b);
        assert_eq!(
            b.capture_checkpoint("receive-forbidden").unwrap_err(),
            "PNG forbidden for sensitive UI or closed window"
        );
        fill(&mut b, "invitation-password", PASSWORD);
        click(&mut b, "invitation-code");
        b.update(|window, cx| {
            window.press(taypeer_desktop_platform::primary_shortcut!("v"), cx);
        });
        b.pump();

        click(&mut b, "connect-invitation");
        b.assert_dialogs_consumed();
        a.wait("join request received", |window, _| {
            b.pump();
            window
                .try_find("approve-invite")
                .is_some_and(|e| e.disabled() != Some(true))
        });
        click(&mut a, "approve-invite");
        b.wait("received database stays locked", |window, _| {
            a.pump();
            window.try_find("unlock").is_some()
        });
        b.wait("received internal path persisted", |_, _| {
            taypeer_settings_ui::local_settings::LocalSettings::load(&second.path().join("profile"))
                .is_ok_and(|settings| !settings.recent.is_empty())
        });
        let received = taypeer_settings_ui::local_settings::LocalSettings::load(
            &second.path().join("profile"),
        )
        .unwrap()
        .recent[0]
            .path
            .clone();
        assert!(received.is_file());
        assert!(b.worker_controls().is_empty());
        unlock(&mut b);
        b.wait("received entry applied", |window, _| {
            title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC entry"))
        });
        a.update(|window, cx| window.press("escape", cx));
        a.wait("clipboard confirmation cleared", |window, _| {
            window.try_find("notification").is_none()
        });
        a.pump();
        a.update(|window, cx| { let group = gpui_kit::base::test_support::snapshots(window).into_iter().find(|e| e.path().last().is_some_and(|id| matches!(id, gpui_kit::ElementId::Name(name) if name.starts_with("group-node-")))).expect("database group"); window.click(group.path().last().unwrap().clone(), cx); });
        a.wait("sender workspace", |window, _| title_cell(window).is_some());
        rename_entry(&mut a, "PUBLIC from A");
        b.wait("A edit observed by B", |window, _| {
            a.pump();
            title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC from A"))
        });
        rename_entry(&mut b, "PUBLIC from B");
        a.wait("B edit observed by A", |window, _| {
            b.pump();
            title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC from B"))
        });
        let controls = b.worker_controls();
        b.system_lock();
        b.wait("recipient locked", |window, _| {
            window.try_find("unlock").is_some()
        });
        for control in &controls {
            assert!(control.wait_closed().unwrap().error.is_none());
        }
        let before = std::fs::read(&received).unwrap();
        rename_entry(&mut a, "PUBLIC while locked");
        b.wait("locked ciphertext durably received", |window, _| {
            a.pump();
            window.try_find("unlock").is_some() && std::fs::read(&received).unwrap() != before
        });
        assert!(controls.iter().all(|control| !control.is_open()));
        b.update(|window, _| assert!(title_cell(window).is_none()));
        b.system_active();
        unlock(&mut b);
        b.wait("received ciphertext applied on unlock", |window, _| {
            title_cell(window).is_some_and(|e| e.label() == Some("PUBLIC while locked"))
        });
    }

    fn rename_entry(app: &mut Session, title: &str) {
        click_title(app);
        app.wait("entry details ready", |window, _| {
            window.try_find("read-None-Title").is_some()
        });
        click(app, "edit-entry");
        app.wait("edit ready", |window, _| {
            window.try_find("field-name").is_some()
        });
        fill(app, "field-name", title);
        click(app, "save-entry");
        app.wait("local edit persisted", |window, _| {
            window.try_find("edit-entry").is_some()
                && title_cell(window).is_some_and(|e| e.label() == Some(title))
        });
    }

    fn zoom_and_edit_preserve_entry_identity() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "zoom");
        app.update(|window, cx| {
            assert!(window.find("welcome-create").visible());
            assert_inter_typography(window, cx);
        });
        create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        let identity =
            app.update(|window, _| title_cell(window).unwrap().path().last().unwrap().clone());
        rename_entry(&mut app, "PUBLIC renamed");
        app.update(|window, _| {
            assert_eq!(title_cell(window).unwrap().path().last(), Some(&identity))
        });
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!(","), cx));
        app.wait("settings opened", |window, _| {
            window.try_find("font-size").is_some()
        });
        click(&mut app, "font-size");
        app.update(|window, cx| {
            window.press("up", cx);
            window.press("enter", cx);
        });
        app.wait("zoom applied", |window, _| {
            f32::from(window.rem_size()) == 18.
        });
        app.update(|window, cx| {
            assert!(window.find("font-size").visible());
            assert_inter_typography(window, cx);
        });
        app.wait("zoom persisted", |_, _| {
            std::fs::read_to_string(directory.path().join("preferences.toml"))
                .is_ok_and(|text| text.contains("font_size = 18"))
        });
        app.update(|window, cx| window.press("escape", cx));
        app.wait("zoomed workspace", |window, _| title_cell(window).is_some());
        app.update(|window, cx| {
            assert_eq!(title_cell(window).unwrap().path().last(), Some(&identity));
            window.press(taypeer_desktop_platform::primary_shortcut!("f"), cx);
        });
        app.pump();
        app.update(|window, _| assert_eq!(window.find("search").focused(), Some(true)));
    }

    fn inspector_reveal_can_be_hidden_and_revoked() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "inspector-reveal");
        create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        for _ in 0..2 {
            app.update(|window, cx| window.hover("value-None-Password", cx));
            app.pump();
            click(&mut app, "show-None-Password");
            app.wait("inspector password revealed", |window, _| {
                window
                    .try_find("read-None-Password")
                    .is_some_and(|e| e.label() == Some("PUBLIC secret"))
            });
            click(&mut app, "show-None-Password");
            app.wait("inspector password hidden", |window, _| {
                window.try_find("read-None-Password").is_none()
            });
        }
        // Revocation between the request and its completion must discard the value.
        app.update(|window, cx| window.click("show-None-Password", cx));
        app.system_lock();
        app.wait("pending inspector reveal revoked", |window, _| {
            window.try_find("unlock").is_some() && window.try_find("read-None-Password").is_none()
        });
        #[cfg(target_os = "linux")]
        {
            let revoked = app.worker_controls();
            fill(&mut app, "unlock-password", PASSWORD);
            click(&mut app, "unlock");
            app.wait_idle();
            app.update(|window, _| {
                assert!(window.find("unlock").visible());
                assert!(title_cell(window).is_none());
                assert!(window.try_find("read-None-Password").is_none());
            });
            let controls = app.worker_controls();
            assert_eq!(
                controls.len(),
                revoked.len(),
                "inactive OS must not publish a new session"
            );
            assert!(
                controls.iter().all(|control| !control.is_open()),
                "revoked workers remain closed"
            );
        }
        app.system_active();
        unlock(&mut app);
        app.wait("unlocked rows loaded", |window, _| {
            title_cell(window).is_some()
        });
        click_title(&mut app);
        app.wait("reopened inspector stays masked", |window, _| {
            window.try_find("show-None-Password").is_some()
                && window.try_find("read-None-Password").is_none()
        });
    }

    fn save_failure_can_be_retried_or_edited() {
        for changed in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("PUBLIC-retry.taypeer");
            let mut app = start(directory.path(), "save-retry");
            let path = create(&mut app, &path);
            create_entry(&mut app);
            click(&mut app, "edit-entry");
            app.wait("editor available", |window, _| {
                window.try_find("field-name").is_some()
            });
            let before = std::fs::read(&path).unwrap();
            std::fs::write(path.with_extension("fail-before"), b"PUBLIC fault").unwrap();
            fill_nowait(&mut app, "field-name", "PUBLIC first attempt");
            app.update(|window, cx| {
                window.press(taypeer_desktop_platform::primary_shortcut!("s"), cx)
            });
            app.pump();
            app.wait_idle();
            app.wait_idle();
            app.update(|window, _| {
                assert!(window.find("save-entry").visible());
                assert_ne!(window.find("save-entry").disabled(), Some(true));
                assert_eq!(
                    window.find("field-name").value(),
                    Some("PUBLIC first attempt")
                );
            });
            assert_eq!(std::fs::read(&path).unwrap(), before);
            std::fs::remove_file(path.with_extension("fail-before")).unwrap();
            let expected = if changed {
                fill(&mut app, "field-name", "PUBLIC corrected attempt");
                "PUBLIC corrected attempt"
            } else {
                "PUBLIC first attempt"
            };
            click(&mut app, "save-entry");
            app.wait("retry saved", |window, _| {
                window.try_find("edit-entry").is_some()
            });
            drop(app);
            let mut reopened = start(directory.path(), "save-retry-reopened");
            open(&mut reopened, &path);
            reopened.wait("retry persisted", |window, _| {
                title_cell(window).is_some_and(|cell| cell.label() == Some(expected))
            });
        }
    }
    fn cancel_waits_for_publication_and_preserves_confirmed_data() {
        for uncertain in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let mut app = start(directory.path(), "cancel-during-save");
            let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
            create_entry(&mut app);
            click(&mut app, "edit-entry");
            let fault = path.with_extension(if uncertain {
                "fail-after"
            } else {
                "hold-after"
            });
            std::fs::write(&fault, b"PUBLIC fault").unwrap();
            fill_nowait(&mut app, "field-name", "PUBLIC confirmed before cancel");
            app.update(|window, cx| {
                window.press(taypeer_desktop_platform::primary_shortcut!("s"), cx)
            });
            if uncertain {
                app.wait_idle();
                app.wait("uncertain publication is reported", |window, _| {
                    window.try_find("save-error").is_some()
                });
            } else {
                app.wait("publication started before cancel", |_, _| {
                    path.with_extension("committed").exists()
                });
            }
            fill_nowait(&mut app, "field-name", "PUBLIC discarded newer input");
            app.update(|window, cx| window.click("cancel-entry", cx));
            app.pump();
            if !uncertain {
                app.update(|window, _| {
                    assert!(
                        window.try_find("field-name").is_some(),
                        "cancel waits for the started write"
                    )
                });
            }
            std::fs::remove_file(&fault).unwrap();
            app.wait(
                "cancel removes only the remaining local form",
                |window, _| {
                    window.try_find("field-name").is_none()
                        && title_cell(window).is_some_and(|cell| {
                            cell.label() == Some("PUBLIC confirmed before cancel")
                        })
                },
            );
            drop(app);
            let mut reopened = start(directory.path(), "cancel-during-save-reopened");
            open(&mut reopened, &path);
            reopened.wait(
                "confirmed snapshot survives cancel without restoring newer input",
                |window, _| {
                    window.try_find("field-name").is_none()
                        && title_cell(window).is_some_and(|cell| {
                            cell.label() == Some("PUBLIC confirmed before cancel")
                        })
                },
            );
        }
    }

    fn lock_during_save_reconciles_the_committed_draft() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("PUBLIC-lock-save.taypeer");
        let mut app = start(directory.path(), "lock-save");
        let path = create(&mut app, &path);
        create_entry(&mut app);
        click(&mut app, "edit-entry");
        app.wait("editor available", |window, _| {
            window.try_find("field-name").is_some()
        });
        std::fs::write(path.with_extension("hold-after"), b"PUBLIC hold").unwrap();
        fill_nowait(&mut app, "field-name", "PUBLIC committed during lock");
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!("s"), cx));
        app.pump();
        app.wait("storage committed before response", |_, _| {
            path.with_extension("committed").exists()
        });
        app.system_lock();
        app.wait("lock clears editor", |window, _| {
            window.try_find("unlock").is_some() && window.try_find("save-entry").is_none()
        });
        app.assert_capture_safe();
        let committed = std::fs::read(&path).unwrap();
        drop(app);
        std::fs::remove_file(path.with_extension("hold-after")).unwrap();
        let mut reopened = start(directory.path(), "lock-save-reopened");
        open(&mut reopened, &path);
        reopened.wait("committed state reopened", |window, _| {
            title_cell(window)
                .is_some_and(|cell| cell.label() == Some("PUBLIC committed during lock"))
        });
        reopened.update(|window, _| {
            assert!(window.try_find("restore-draft").is_none());
        });
        assert_eq!(std::fs::read(&path).unwrap(), committed);
    }

    fn manual_save_keeps_newer_input_uncommitted() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "manual-save-newer-input");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        click(&mut app, "edit-entry");
        std::fs::write(path.with_extension("hold-after"), b"PUBLIC hold").unwrap();
        fill_nowait(&mut app, "field-name", "PUBLIC captured input");
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!("s"), cx));
        app.wait(
            "first snapshot committed while response is delayed",
            |_, _| path.with_extension("committed").exists(),
        );
        fill_nowait(&mut app, "field-name", "PUBLIC newer input");
        app.update(|window, _| {
            assert_eq!(
                window.find("field-name").value(),
                Some("PUBLIC newer input")
            );
            assert_eq!(window.find("field-name").focused(), Some(true));
            assert_ne!(window.find("field-name").disabled(), Some(true));
            assert!(window.find("save-entry").visible());
        });
        std::fs::remove_file(path.with_extension("hold-after")).unwrap();
        app.wait_idle();
        app.wait(
            "captured snapshot is shown while newer input stays editable",
            |window, _| {
                title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC captured input"))
                    && window
                        .try_find("field-name")
                        .is_some_and(|field| field.value() == Some("PUBLIC newer input"))
            },
        );
        let snapshot = std::fs::read(&path).unwrap();
        let started = Instant::now();
        app.wait("idle does not save later input", |_, _| {
            started.elapsed() >= Duration::from_millis(700)
        });
        assert_eq!(std::fs::read(&path).unwrap(), snapshot);
        app.update(|window, _| {
            assert_eq!(
                window.find("field-name").value(),
                Some("PUBLIC newer input")
            );
            assert_eq!(window.find("field-name").focused(), Some(true));
        });
        click(&mut app, "save-entry");
        app.wait("second explicit snapshot saved", |window, _| {
            window.try_find("field-name").is_none()
                && title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC newer input"))
        });
        drop(app);
        let confirmed = std::fs::read(&path).unwrap();
        for _ in 0..2 {
            let mut reopened = start(directory.path(), "manual-save-newer-input-reopened");
            open(&mut reopened, &path);
            reopened.wait("latest input retained across reopen", |window, _| {
                title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC newer input"))
            });
            drop(reopened);
            assert_eq!(
                std::fs::read(&path).unwrap(),
                confirmed,
                "opening must not create history or rewrite the archive"
            );
        }
    }

    fn manual_save_and_dirty_navigation_choices() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "manual-save-choices");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        app.update(|window, _| assert!(window.try_find("ungrouped").is_none()));
        click_disabled(&mut app, "new-entry");
        app.update(|window, _| {
            assert!(
                window.try_find("save-entry").is_none(),
                "disabled New Entry ignores activation without a group"
            );
        });
        let empty = std::fs::read(&path).unwrap();
        click(&mut app, "empty-add-group");
        fill(&mut app, "field-name", "PUBLIC first group");
        let started = Instant::now();
        app.wait("group pause leaves archive unchanged", |_, _| {
            started.elapsed() >= Duration::from_millis(700)
        });
        assert_eq!(std::fs::read(&path).unwrap(), empty);
        app.update(|window, cx| window.press("escape", cx));
        click(&mut app, "unsaved-stay");
        app.update(|window, _| {
            assert_eq!(
                window.find("field-name").value(),
                Some("PUBLIC first group")
            )
        });
        app.update(|window, cx| window.press("escape", cx));
        click(&mut app, "unsaved-discard");
        app.wait(
            "discarded group never creates a document object",
            |window, _| window.try_find("save-metadata").is_none(),
        );
        assert_eq!(std::fs::read(&path).unwrap(), empty);
        click(&mut app, "empty-add-group");
        fill(&mut app, "field-name", "PUBLIC cancelled group");
        click(&mut app, "cancel-metadata");
        app.wait(
            "metadata Cancel discards without a decision dialog",
            |window, _| {
                window.try_find("save-metadata").is_none()
                    && window.try_find("unsaved-save").is_none()
            },
        );
        assert_eq!(std::fs::read(&path).unwrap(), empty);
        click(&mut app, "empty-add-group");
        fill(&mut app, "field-name", "PUBLIC first group");
        click(&mut app, "save-metadata");
        app.wait("first saved group enables entry creation", |window, _| {
            window.try_find("save-metadata").is_none()
                && window.find("new-entry").disabled() != Some(true)
        });
        click(&mut app, "new-entry");
        fill(&mut app, "field-name", "PUBLIC unsaved entry");
        let grouped = std::fs::read(&path).unwrap();
        let started = Instant::now();
        app.wait("entry pause leaves archive unchanged", |_, _| {
            started.elapsed() >= Duration::from_millis(700)
        });
        assert_eq!(std::fs::read(&path).unwrap(), grouped);
        click(&mut app, "close-editor");
        click(&mut app, "unsaved-stay");
        app.update(|window, _| {
            assert_eq!(
                window.find("field-name").value(),
                Some("PUBLIC unsaved entry")
            )
        });
        click(&mut app, "close-editor");
        click(&mut app, "unsaved-discard");
        app.wait(
            "discard removes only the current local form",
            |window, _| window.try_find("field-name").is_none() && title_cell(window).is_none(),
        );
        assert_eq!(std::fs::read(&path).unwrap(), grouped);
        click(&mut app, "new-entry");
        fill(&mut app, "field-name", "PUBLIC confirmed entry");
        click(&mut app, "close-editor");
        click(&mut app, "unsaved-save");
        app.wait(
            "save choice confirms the entry and leaves the editor",
            |window, _| {
                window.try_find("field-name").is_none()
                    && title_cell(window)
                        .is_some_and(|cell| cell.label() == Some("PUBLIC confirmed entry"))
            },
        );
        click(&mut app, "edit-entry");
        fill(&mut app, "field-name", "PUBLIC cancelled edit");
        click(&mut app, "cancel-entry");
        app.wait(
            "explicit cancel discards changes without a decision dialog",
            |window, _| {
                window.try_find("field-name").is_none() && window.try_find("unsaved-save").is_none()
            },
        );
        click(&mut app, "edit-entry");
        fill(&mut app, "field-name", "");
        click(&mut app, "close-editor");
        click(&mut app, "unsaved-save");
        app.wait("invalid save keeps the form", |window, _| {
            window.try_find("save-error").is_some() && window.try_find("field-name").is_some()
        });
        click(&mut app, "cancel-entry");
        app.wait("invalid form can be discarded", |window, _| {
            window.try_find("field-name").is_none()
        });
        drop(app);
        let mut reopened = start(directory.path(), "manual-save-choices-reopened");
        open(&mut reopened, &path);
        reopened.wait(
            "only explicitly confirmed entry survives reopen",
            |window, _| {
                title_cell(window)
                    .is_some_and(|cell| cell.label() == Some("PUBLIC confirmed entry"))
                    && window.try_find("restore-draft").is_none()
            },
        );
    }

    fn metadata_save_keeps_newer_input_uncommitted() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "metadata-newer-input");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        click(&mut app, "empty-add-group");
        fill_nowait(&mut app, "field-name", "PUBLIC captured group");
        std::fs::write(path.with_extension("hold-after"), b"PUBLIC hold").unwrap();
        app.update(|window, cx| window.press(taypeer_desktop_platform::primary_shortcut!("s"), cx));
        app.wait(
            "metadata snapshot committed while response is delayed",
            |_, _| path.with_extension("committed").exists(),
        );
        fill_nowait(&mut app, "field-name", "PUBLIC newer group name");
        std::fs::remove_file(path.with_extension("hold-after")).unwrap();
        app.wait_idle();
        app.update(|window, _| {
            assert_eq!(
                window.find("field-name").value(),
                Some("PUBLIC newer group name")
            )
        });
        let captured = std::fs::read(&path).unwrap();
        let started = Instant::now();
        app.wait(
            "metadata pause does not publish a second snapshot",
            |_, _| started.elapsed() >= Duration::from_millis(700),
        );
        assert_eq!(std::fs::read(&path).unwrap(), captured);
        click(&mut app, "save-metadata");
        app.wait(
            "second explicit metadata Save closes the form",
            |window, _| window.try_find("save-metadata").is_none(),
        );
        drop(app);
        let mut reopened = start(directory.path(), "metadata-newer-input-reopened");
        open(&mut reopened, &path);
        reopened.wait("latest explicitly saved name survives reopen without a duplicate group", |window, _| {
            let elements = gpui_kit::base::test_support::snapshots(window);
            elements.iter().any(|element| element.label() == Some("PUBLIC newer group name"))
                && elements.iter().filter(|element| matches!(element.path().last(), Some(gpui_kit::ElementId::Name(name)) if name.starts_with("group-node-"))).count() == 1
        });
    }

    fn metadata_forms_resume_and_save_atomically() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "metadata-drafts");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        click(&mut app, "empty-add-group");
        fill(
            &mut app,
            "field-ui.description",
            "PUBLIC unfinished group description",
        );
        click(&mut app, "save-metadata");
        app.wait(
            "invalid metadata remains editable without a document commit",
            |window, _| {
                window.try_find("save-metadata").is_some()
                    && window.try_find("metadata-name-error").is_some()
            },
        );
        app.system_lock();
        app.wait(
            "OS lock preserves the local metadata form and hides input",
            |window, _| {
                window.try_find("field-name").is_none() && window.try_find("unlock").is_some()
            },
        );
        drop(app);
        let mut resumed = start(directory.path(), "metadata-drafts-resumed");
        open(&mut resumed, &path);
        resumed.wait(
            "metadata form resumes without a restore prompt",
            |window, _| {
                window.try_find("field-ui.description").is_some()
                    && observed_input(window, "field-ui.description").value()
                        == Some("PUBLIC unfinished group description")
            },
        );
        fill_nowait(&mut resumed, "field-name", "PUBLIC resumed group");
        resumed.update(|window, cx| window.click("save-metadata", cx));
        resumed.wait("complete group durably created by Save", |window, _| {
            window.try_find("save-metadata").is_none()
                && gpui_kit::base::test_support::snapshots(window)
                    .iter()
                    .any(|element| element.label() == Some("PUBLIC resumed group"))
        });
        click(&mut resumed, "settings");
        resumed.wait("device settings opened", |window, _| {
            window.try_find("font-size").is_some()
        });
        select_database_settings_group(&mut resumed, "0-1-0");
        resumed.wait("database settings available", |window, _| {
            window.try_find("database-info").is_some()
        });
        click(&mut resumed, "database-info");
        fill_nowait(&mut resumed, "field-name", "PUBLIC renamed database");
        fill_nowait(
            &mut resumed,
            "field-ui.description",
            "PUBLIC renamed description",
        );
        resumed.update(|window, cx| window.click("save-metadata", cx));
        resumed.wait(
            "database form closed after durable grouped patch",
            |window, _| window.try_find("save-metadata").is_none(),
        );
        click(&mut resumed, "database-history");
        resumed.wait("confirmed database history shown", |window, _| {
            gpui_kit::base::test_support::snapshots(window)
                .iter()
                .any(|element| element.label() == Some("PUBLIC renamed description"))
        });
        click(&mut resumed, "close-history");
        drop(resumed);
        let mut final_open = start(directory.path(), "metadata-drafts-confirmed");
        open(&mut final_open, &path);
        click(&mut final_open, "settings");
        final_open.wait("device settings reopened", |window, _| {
            window.try_find("font-size").is_some()
        });
        select_database_settings_group(&mut final_open, "0-1-0");
        final_open.wait("database metadata survives reopening", |window, _| {
            let snapshots = gpui_kit::base::test_support::snapshots(window);
            ["PUBLIC renamed database", "PUBLIC renamed description"]
                .iter()
                .all(|label| {
                    snapshots
                        .iter()
                        .any(|element| element.label() == Some(*label))
                })
        });
    }

    fn trash_is_immediate_and_undo_restores_the_selection() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "trash-undo");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        click(&mut app, "entry-menu");
        app.update(|window, cx| {
            // The last command is Delete; exercise the real menu keyboard handler.
            window.press("up", cx);
            window.press("enter", cx);
        });
        app.pump();
        app.wait(
            "trash takes effect without a confirmation dialog",
            |window, _| {
                title_cell(window).is_none()
                    && window.try_find("dialog-confirm").is_none()
                    && window.try_find("undo-trash").is_some()
            },
        );
        click(&mut app, "new-entry");
        fill_nowait(&mut app, "field-username", "PUBLIC input before undo");
        app.update(|window, cx| window.click("undo-trash", cx));
        click(&mut app, "unsaved-discard");
        app.wait("undo restores the exact entry", |window, _| {
            title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        });
        drop(app);
        let mut reopened = start(directory.path(), "trash-undo-confirmed");
        open(&mut reopened, &path);
        reopened.wait("restoration is durable", |window, _| {
            title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
        });
    }

    fn double_write_failure_blocks_navigation_but_never_lock() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "double-write-failure");
        let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        click(&mut app, "edit-entry");
        let original = std::fs::read(&path).unwrap();
        let parent = path.parent().unwrap();
        let permissions = std::fs::metadata(parent).unwrap().permissions();
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o500)).unwrap();
        fill_nowait(&mut app, "field-name", "PUBLIC unconfirmed input");
        click(&mut app, "close-editor");
        click(&mut app, "unsaved-save");
        app.wait("double failure keeps the editor and its input", |window, _| {
            window.try_find("field-name").is_some_and(|field| field.value() == Some("PUBLIC unconfirmed input"))
                && gpui_kit::base::test_support::snapshots(window).iter().any(|element| element.label() == Some("The file could not be read or saved. Check the path and access."))
        });
        app.wait_idle();
        app.update(|window, _| {
            assert!(window.find("save-entry").visible());
            assert_ne!(window.find("field-name").disabled(), Some(true));
            assert!(window.try_find("dialog-confirm").is_none());
        });
        assert_eq!(std::fs::read(&path).unwrap(), original);
        app.system_lock();
        app.wait(
            "OS lock removes plaintext even when the draft cannot be published",
            |window, _| {
                window.try_find("unlock").is_some() && window.try_find("field-name").is_none()
            },
        );
        app.assert_capture_safe();
        std::fs::set_permissions(parent, permissions).unwrap();
        drop(app);
        let mut reopened = start(directory.path(), "double-write-failure-confirmed");
        open(&mut reopened, &path);
        reopened.wait(
            "failed save never changed confirmed content",
            |window, _| title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry")),
        );
    }

    fn opening_external_source_preserves_it_and_uses_the_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = start(directory.path(), "external-working-copy");
        let working = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
        create_entry(&mut app);
        drop(app);
        let source = directory.path().join("PUBLIC-external.taypeer");
        std::fs::copy(&working, &source).unwrap();
        let original = std::fs::read(&source).unwrap();
        let mut reopened = start(directory.path(), "external-working-copy-reopened");
        open(&mut reopened, &source);
        reopened.wait(
            "external archive opens through its confirmed working copy",
            |window, _| title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry")),
        );
        rename_entry(&mut reopened, "PUBLIC internal edit");
        assert_eq!(
            std::fs::read(&source).unwrap(),
            original,
            "source must remain unchanged after editing"
        );
        reopened.wait("catalog retains the working path", |_, _| {
            taypeer_settings_ui::local_settings::LocalSettings::load(
                &directory.path().join("profile"),
            )
            .is_ok_and(|settings| settings.recent.len() == 1 && settings.recent[0].path == working)
        });
        drop(reopened);
        let mut confirmed = start(directory.path(), "external-working-copy-confirmed");
        open(&mut confirmed, &working);
        confirmed.wait("internal edit survives reopening", |window, _| {
            title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC internal edit"))
        });
        assert_eq!(std::fs::read(&source).unwrap(), original);
    }

    mod visual_capture {
        use super::*;
        include!("ui/visual_capture.rs");
    }
    mod settings_behavior {
        include!("ui/settings_behavior.rs");
    }
    mod generator_behavior {
        include!("ui/generator_behavior.rs");
    }
    mod card_behavior {
        use super::*;
        include!("ui/card_behavior.rs");
    }
    mod group_dnd {
        use super::*;
        include!("ui/group_dnd.rs");
    }
    mod table_layout {
        use super::*;
        include!("ui/table_layout.rs");
    }
    mod group_parent {
        include!("ui/group_parent.rs");
    }
    mod settings_layout {
        include!("ui/settings_layout.rs");
    }
    mod entry_move {
        use super::*;
        include!("ui/entry_move.rs");
    }
    mod policy_details {
        use super::*;
        include!("ui/policy_details.rs");
    }
    mod storage_usage {
        include!("ui/storage_usage.rs");
    }
    mod group_icon {
        include!("ui/group_icon.rs");
    }
    mod icon_picker {
        use super::*;
        include!("ui/icon_picker.rs");
    }
    mod attachments {
        use super::*;
        include!("ui/attachments.rs");
    }
    mod command_surface {
        use super::*;
        include!("ui/command_surface.rs");
    }
    mod receive_focus {
        use super::*;
        include!("ui/receive_focus.rs");
    }
    mod database_history_lifetime {
        include!("ui/database_history_lifetime.rs");
    }
    mod password_rotation {
        include!("ui/password_rotation.rs");
    }
    mod entry_table_actions {
        include!("ui/entry_table_actions.rs");
    }
    mod image_feedback {
        include!("ui/image_feedback.rs");
    }
    mod trash {
        include!("ui/trash.rs");
    }
    mod forms_composition {
        include!("ui/forms_composition.rs");
    }

    pub fn run() {
        let filters: Vec<_> = std::env::args()
            .skip(1)
            .filter(|arg| !arg.starts_with("--"))
            .collect();
        let scenarios: &[(&str, fn())] = &[
            (
                "entered_password_quality_is_advisory",
                forms_composition::entered_password_quality_is_advisory,
            ),
            (
                "rotation_composition_preserves_the_full_assessed_password",
                forms_composition::rotation_composition_preserves_the_full_assessed_password,
            ),
            (
                "multiline_attribute_protection_and_keep_survive_reopening",
                forms_composition::multiline_attribute_protection_and_keep_survive_reopening,
            ),
            (
                "trash_layout_keeps_toolbar_and_actions_in_view",
                trash::trash_layout_keeps_toolbar_and_actions_in_view,
            ),
            (
                "trash_restores_a_group_with_its_retained_entries",
                trash::trash_restores_a_group_with_its_retained_entries,
            ),
            (
                "trash_restores_to_an_active_group_and_retries_a_partial_purge",
                trash::trash_restores_to_an_active_group_and_retries_a_partial_purge,
            ),
            (
                "trash_lock_revokes_a_purge_after_durable_publication",
                trash::trash_lock_revokes_a_purge_after_durable_publication,
            ),
            (
                "entry_row_context_menu_targets_the_pressed_entry",
                entry_table_actions::entry_row_context_menu_targets_the_pressed_entry,
            ),
            (
                "entry_drag_resolves_input_retries_and_survives_reopening",
                entry_table_actions::entry_drag_resolves_input_retries_and_survives_reopening,
            ),
            (
                "explicit_image_downloads_report_outcomes_and_revoke_late_results",
                image_feedback::explicit_image_downloads_report_outcomes_and_revoke_late_results,
            ),
            (
                "password_rotation_retries_the_exact_durable_attempt",
                password_rotation::password_rotation_retries_the_exact_durable_attempt,
            ),
            (
                "password_rotation_lock_revokes_the_pending_form",
                password_rotation::password_rotation_lock_revokes_the_pending_form,
            ),
            (
                "database_history_rejects_stale_provider_and_preserves_other_database",
                database_history_lifetime::database_history_rejects_stale_provider_and_preserves_other_database,
            ),
            (
                "attachment_usage_is_projected_and_revoked_on_lock",
                storage_usage::attachment_usage_is_projected_and_revoked_on_lock,
            ),
            (
                "receive_password_accepts_pointer_focus",
                receive_focus::receive_password_accepts_pointer_focus,
            ),
            (
                "modal_focus_keeps_window_lock_shortcut",
                command_surface::modal_focus_keeps_window_lock_shortcut,
            ),
            (
                "attachment_replacement_preserves_identity_and_cancel",
                attachments::attachment_replacement_preserves_identity_and_cancel,
            ),
            (
                "full_lucide_picker_searches_selects_and_saves",
                icon_picker::full_lucide_picker_searches_selects_and_saves,
            ),
            (
                "group_images_share_save_cancel_and_lock_lifetime",
                group_icon::group_images_share_save_cancel_and_lock_lifetime,
            ),
            (
                "password_open_exposes_actual_kdf_separately_from_target",
                policy_details::password_open_exposes_actual_kdf_separately_from_target,
            ),
            (
                "entry_move_preserves_identity_and_survives_reopening",
                entry_move::entry_move_preserves_identity_and_survives_reopening,
            ),
            (
                "settings_sidebar_search_and_locked_access",
                settings_layout::settings_sidebar_search_and_locked_access,
            ),
            (
                "group_parent_selection_saves_cancels_and_resumes_atomically",
                group_parent::group_parent_selection_saves_cancels_and_resumes_atomically,
            ),
            (
                "resetting_table_layout_keeps_search_and_selection",
                table_layout::resetting_table_layout_keeps_search_and_selection,
            ),
            (
                "group_drag_changes_order_and_parent_durably",
                group_dnd::group_drag_changes_order_and_parent_durably,
            ),
            (
                "generator_modes_insert_and_persist_the_generated_value",
                generator_behavior::generator_modes_insert_and_persist_the_generated_value,
            ),
            (
                "capture_guards_and_supported_viewports",
                visual_capture::capture_guards_and_supported_viewports,
            ),
            (
                "editor_password_commands_preserve_keep_clear_and_typed_input",
                card_behavior::editor_password_commands_preserve_keep_clear_and_typed_input,
            ),
            (
                "labels_focus_fields_without_moving_values",
                card_behavior::labels_focus_fields_without_moving_values,
            ),
            (
                "visual_workspace_checkpoints",
                card_behavior::visual_workspace_checkpoints,
            ),
            (
                "inline_settings_apply_and_keep_invalid_input",
                settings_behavior::inline_settings_apply_and_keep_invalid_input,
            ),
            (
                "opening_external_source_preserves_it_and_uses_the_catalog",
                opening_external_source_preserves_it_and_uses_the_catalog,
            ),
            (
                "double_write_failure_blocks_navigation_but_never_lock",
                double_write_failure_blocks_navigation_but_never_lock,
            ),
            (
                "metadata_save_keeps_newer_input_uncommitted",
                metadata_save_keeps_newer_input_uncommitted,
            ),
            (
                "metadata_forms_resume_and_save_atomically",
                metadata_forms_resume_and_save_atomically,
            ),
            (
                "trash_is_immediate_and_undo_restores_the_selection",
                trash_is_immediate_and_undo_restores_the_selection,
            ),
            (
                "manual_save_keeps_newer_input_uncommitted",
                manual_save_keeps_newer_input_uncommitted,
            ),
            (
                "manual_save_and_dirty_navigation_choices",
                manual_save_and_dirty_navigation_choices,
            ),
            (
                "save_failure_can_be_retried_or_edited",
                save_failure_can_be_retried_or_edited,
            ),
            (
                "cancel_waits_for_publication_and_preserves_confirmed_data",
                cancel_waits_for_publication_and_preserves_confirmed_data,
            ),
            (
                "lock_during_save_reconciles_the_committed_draft",
                lock_during_save_reconciles_the_committed_draft,
            ),
            (
                "recent_databases_survive_restart",
                recent_databases_survive_restart,
            ),
            (
                "inspector_reveal_can_be_hidden_and_revoked",
                inspector_reveal_can_be_hidden_and_revoked,
            ),
            (
                "zoom_and_edit_preserve_entry_identity",
                zoom_and_edit_preserve_entry_identity,
            ),
            (
                "creation_and_editing_survive_reopening",
                creation_and_editing_survive_reopening,
            ),
            (
                "locking_automatically_resumes_the_encrypted_draft",
                locking_automatically_resumes_the_encrypted_draft,
            ),
            (
                "two_devices_join_and_exchange",
                two_devices_join_and_exchange,
            ),
        ];
        let mut passed = 0;
        for (name, scenario) in scenarios {
            if !filters.is_empty() && !filters.iter().any(|filter| name.contains(filter)) {
                continue;
            }
            println!("running {name}");
            scenario();
            println!("passed {name}");
            passed += 1;
        }
        assert!(passed > 0, "no matching UI scenarios");
        println!("UI scenarios: {passed} passed");
    }
}
