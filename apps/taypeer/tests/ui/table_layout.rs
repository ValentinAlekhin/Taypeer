fn url_column_visible(window: &gpui_kit::Window) -> bool {
    gpui_kit::base::test_support::snapshots(window).iter().any(|element| {
        element.visible() && element.path().last().is_some_and(|id| {
            matches!(id, gpui_kit::ElementId::Name(name) if name.starts_with("entry-cell-") && name.ends_with("-url"))
        })
    })
}

pub(super) fn resetting_table_layout_keeps_search_and_selection() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = start(directory.path(), "table-layout-reset");
    create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    fill(&mut app, "search", "PUBLIC");
    app.wait("initial username width", |window, _| {
        window
            .try_find(("col-header", 1usize))
            .is_some_and(|header| (f32::from(header.bounds().size.width) - 180.).abs() < 1.)
    });
    app.update(|window, cx| {
        let bounds = window.find(("col-header", 1usize)).bounds();
        let from = gpui_kit::point(
            bounds.origin.x + bounds.size.width - gpui_kit::px(2.),
            bounds.center().y,
        );
        window.drag(
            from,
            from + gpui_kit::point(gpui_kit::px(80.), gpui_kit::px(0.)),
            cx,
        );
    });
    app.pump();
    app.wait("username resized through its real divider", |window, _| {
        f32::from(window.find(("col-header", 1usize)).bounds().size.width) > 240.
    });
    click(&mut app, "columns");
    app.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    app.pump();
    click(&mut app, "columns");
    app.update(|window, cx| window.within("popup-menu").click(2usize, cx));
    app.pump();
    app.wait("URL column enabled", |window, _| url_column_visible(window));
    click(&mut app, "columns");
    app.update(|window, cx| {
        window.press("up", cx);
        window.press("enter", cx);
    });
    app.pump();
    app.wait("layout reset preserves the search result", |window, _| {
        window.try_find("popup-menu").is_none()
            && !url_column_visible(window)
            && title_cell(window).is_some_and(|cell| cell.label() == Some("PUBLIC entry"))
    });
    app.update(|window, _| {
        assert_eq!(observed_input(window, "search").value(), Some("PUBLIC"));
        assert!(window.find("edit-entry").visible());
        for (index, expected) in [200., 180., 240.].into_iter().enumerate() {
            let width = f32::from(window.find(("col-header", index)).bounds().size.width);
            assert!(
                (width - expected).abs() < 1.,
                "default column width restored"
            );
        }
    });
}
