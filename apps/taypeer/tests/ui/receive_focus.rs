pub(super) fn receive_password_accepts_pointer_focus() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "receive-pointer-focus");
    click(&mut app, "welcome-receive");
    wait_receive_ready(&mut app);
    fill(&mut app, "invitation-password", PASSWORD);
    app.update(|window, _| {
        assert_eq!(window.find("invitation-password").focused(), Some(true));
    });
}
