// Explicit PUBLIC loopback downloads exercise the real worker and toast handlers.
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

struct ImageServer {
    url: String,
    requests: Arc<AtomicUsize>,
    slow_started: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl ImageServer {
    fn new(png: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let slow_started = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let request_count = requests.clone();
        let started = slow_started.clone();
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            std::thread::scope(|connections| {
                while !stopped.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            let png = &png;
                            let request_count = &request_count;
                            let started = &started;
                            let stopped = &stopped;
                            connections
                                .spawn(move || serve(socket, png, request_count, started, stopped));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("PUBLIC image fixture accept: {error}"),
                    }
                }
            })
        });
        Self {
            url,
            requests,
            slow_started,
            stop,
            thread: Some(thread),
        }
    }
}
fn serve(
    mut socket: TcpStream,
    png: &[u8],
    requests: &AtomicUsize,
    slow: &AtomicBool,
    stop: &AtomicBool,
) {
    // Accepted Darwin sockets inherit nonblocking mode from the listener.
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    socket
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut header = Vec::new();
    let mut input = BufReader::new(&mut socket);
    while header.len() < 8192 && !header.ends_with(b"\r\n\r\n") {
        if input.read_until(b'\n', &mut header).unwrap_or(0) == 0 {
            return;
        }
    }
    if !header.ends_with(b"\r\n\r\n") {
        return;
    }
    let path = std::str::from_utf8(&header)
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    requests.fetch_add(1, Ordering::Relaxed);
    if path == "/slow.png" {
        slow.store(true, Ordering::Relaxed);
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let (status, mime, body): (&str, &str, &[u8]) = match path {
        "/good.png" | "/slow.png" => ("200 OK", "image/png", png),
        "/page" => (
            "200 OK",
            "text/html",
            b"<link rel=\"icon\" href=\"/good.png\">",
        ),
        _ => ("404 Not Found", "text/plain", b"PUBLIC missing icon"),
    };
    let mut response = format!("HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    response.extend_from_slice(body);
    if let Err(error) = socket.write_all(&response) {
        assert!(
            matches!(
                error.kind(),
                std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
            ),
            "PUBLIC image fixture response failed: {error}"
        );
    }
}
impl Drop for ImageServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}
fn appearance(app: &mut Session) {
    app.update(|window, cx| window.within("entry-tabs").click(2usize, cx));
    app.pump();
    app.wait("image actions are visible", |window, _| {
        window.try_find("image-url").is_some()
    });
}
fn toast(app: &mut Session, success: bool) {
    let id = if success {
        "image-load-success"
    } else {
        "image-load-error"
    };
    app.wait(
        "image acquisition has native toast feedback",
        |window, _| window.try_find(id).is_some_and(|item| item.visible()),
    );
}

pub(super) fn explicit_image_downloads_report_outcomes_and_revoke_late_results() {
    let directory = tempfile::tempdir().unwrap();
    let image_path = directory.path().join("PUBLIC image.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([40, 130, 220, 255]))
        .save(&image_path)
        .unwrap();
    let server = ImageServer::new(std::fs::read(&image_path).unwrap());
    let mut app = start(directory.path(), "image-download-feedback");
    let path = create(&mut app, &directory.path().join("PUBLIC.taypeer"));
    create_entry(&mut app);
    let saved = std::fs::read(&path).unwrap();
    click(&mut app, "edit-entry");
    appearance(&mut app);
    click(&mut app, "image-url");
    fill_nowait(
        &mut app,
        "field-ui.image_url_label",
        &format!("{}/bad", server.url),
    );
    assert_eq!(server.requests.load(Ordering::Relaxed), 0);
    click(&mut app, "dialog-confirm");
    toast(&mut app, false);
    app.wait("failed download stays editable", |window, _| {
        window.try_find("form-error").is_some()
    });
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    fill_nowait(
        &mut app,
        "field-ui.image_url_label",
        &format!("{}/good.png", server.url),
    );
    click(&mut app, "dialog-confirm");
    toast(&mut app, true);
    app.wait("successful URL form closes", |window, _| {
        window.try_find("dialog-confirm").is_none()
    });
    app.wait_idle();
    app.update(|window, _| {
        assert!(
            window
                .within("entry-appearance-preview")
                .find("stored-icon-image")
                .visible()
        );
    });
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_eq!(server.requests.load(Ordering::Relaxed), 2);
    app.wait(
        "completed URL notification expires before the next acquisition",
        |window, _| window.try_find("image-load-success").is_none(),
    );
    app.update(|window, cx| window.within("entry-tabs").click(0usize, cx));
    app.pump();
    fill_nowait(&mut app, "field-url", &format!("{}/page", server.url));
    app.wait_idle();
    assert_eq!(server.requests.load(Ordering::Relaxed), 2);
    click(&mut app, "favicon");
    app.wait("favicon followed the explicitly requested page", |_, _| {
        server.requests.load(Ordering::Relaxed) == 4
    });
    app.wait_idle();
    toast(&mut app, true);
    click(&mut app, "save-entry");
    app.wait("image and URL save durably", |window, _| {
        window.try_find("edit-entry").is_some()
    });
    drop(app);

    let mut app = start(directory.path(), "image-download-reopened");
    open(&mut app, &path);
    app.wait("saved entry is listed", |window, _| {
        title_cell(window).is_some()
    });
    click_title(&mut app);
    click(&mut app, "edit-entry");
    app.wait("saved image is in the editor", |window, _| {
        window.try_find("save-entry").is_some()
    });
    appearance(&mut app);
    app.wait("embedded image survives reopening", |window, _| {
        window
            .within("entry-appearance-preview")
            .try_find("stored-icon-image")
            .is_some_and(|image| image.visible())
    });
    let durable = std::fs::read(&path).unwrap();
    click(&mut app, "image-url");
    fill_nowait(
        &mut app,
        "field-ui.image_url_label",
        &format!("{}/slow.png", server.url),
    );
    app.wait_idle();
    wait_for_stable_control(&mut app, "dialog-confirm");
    app.step("start a real image request before access revocation");
    app.update(|window, cx| {
        assert_ne!(window.find("dialog-confirm").disabled(), Some(true));
        window.click("dialog-confirm", cx);
    });
    // The deterministic GPUI executor runs ticket.wait synchronously; pumping here would
    // wait for the HTTP timeout before the test could deliver its system lock event.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !server.slow_started.load(Ordering::Relaxed) {
        assert!(
            Instant::now() < deadline,
            "real HTTP request must start before access revocation"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    app.system_lock();
    app.wait("lock removes image form and editor", |window, _| {
        window.try_find("unlock").is_some()
    });
    drop(server);
    app.wait_idle();
    app.update(|window, _| {
        assert!(window.try_find("image-load-success").is_none());
        assert!(window.try_find("image-load-error").is_none());
        assert!(window.try_find("field-ui.image_url_label").is_none());
    });
    assert_eq!(std::fs::read(&path).unwrap(), durable);
    app.assert_capture_safe();
}
