pub(super) fn password_open_exposes_actual_kdf_separately_from_target() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "policy-details-created");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    drop(app);
    let mut reopened = start(directory.path(), "policy-details-opened");
    open(&mut reopened, &path);
    click(&mut reopened, "settings");
    reopened.wait("device settings are available", |window, _| {
        window
            .try_find("font-size")
            .is_some_and(|control| control.visible())
    });
    select_database_settings_group(&mut reopened, "0-1-1");
    reopened.wait("actual password KDF is available", |window, _| {
        window
            .try_find("actual-kdf")
            .filter(|value| value.visible())
            .and_then(|element| element.label().map(str::to_owned))
            .is_some_and(|label| label.parse::<f64>().is_ok_and(|seconds| seconds > 0.))
    });
    reopened.update(|window, _| {
        assert_eq!(window.find("target-kdf").label(), Some("0.500"));
    });
    reopened.system_lock();
    reopened.wait(
        "KDF projection is revoked with the database",
        |window, _| window.try_find("unlock").is_some() && window.try_find("actual-kdf").is_none(),
    );
}
