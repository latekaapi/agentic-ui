//! Drives two profiles side by side (the engine's own and one with its own
//! sign-ins): what a page stores in one never shows in the other, stays across
//! a relaunch, and goes with `forget_profile`. Run from inside an app bundle
//! that carries CEF, twice: `profiles set`, then `profiles check`. Serves its
//! own page on 127.0.0.1:47613 (a fixed port: storage is kept per origin) and
//! keeps its profiles in `$TMPDIR/aui-cef-profiles`.
use std::io::{Read, Write};
use std::time::{Duration, Instant};

use aui_webview::WebBackend;
use gpui::{div, prelude::*, px, rgb, size, Bounds, Context, WindowBounds, WindowOptions};

const ADDR: &str = "127.0.0.1:47613";
const OWN: &str = "Agents-1";

struct Blank;
impl Render for Blank {
    fn render(&mut self, _w: &mut gpui::Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0x1b1d22))
    }
}

fn serve() {
    let listener = std::net::TcpListener::bind(ADDR).expect("the port is free");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let _ = stream.read(&mut [0u8; 4096]);
                let body = "<title>profiles</title>ok";
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
}

/// Runs `script` in the page once it is loaded; the JSON text it answers.
async fn ask(page: &mut aui_cef::CefBackend, id: u64, script: &str, ex: &gpui::BackgroundExecutor) -> String {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut asked = None;
    while Instant::now() < deadline {
        ex.timer(Duration::from_millis(100)).await;
        let _ = page.poll_events();
        if asked.is_none_or(|at: Instant| at.elapsed() > Duration::from_secs(2)) {
            page.eval_with_result(id, &format!("if (document.title !== 'profiles') throw 'not yet'; {script}"));
            asked = Some(Instant::now());
        }
        if let Some(answer) = page.take_eval_results().into_iter().filter(|(got, _)| *got == id).find_map(|(_, answer)| answer.ok()) {
            return answer;
        }
    }
    "no answer".into()
}

const READ: &str = "return (localStorage.getItem('who') || '-') + '|' + (document.cookie || '-');";

fn main() {
    let check = std::env::args().nth(1).as_deref() == Some("check");
    assert!(aui_cef::preload(), "run from a bundle that carries CEF");
    let root = std::env::temp_dir().join("aui-cef-profiles");
    if !check {
        let _ = std::fs::remove_dir_all(&root);
    }
    aui_cef::configure(aui_cef::Config { cache_dir: root.clone(), mock_keychain: true, log_file: Some(std::env::temp_dir().join("aui-cef-profiles.log")) });
    serve();
    gpui_platform::application().run(move |cx: &mut gpui::App| {
        let bounds = Bounds::centered(None, size(px(700.), px(300.)), cx);
        let win = cx
            .open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), focus: false, ..Default::default() }, |_, cx| cx.new(|_| Blank))
            .unwrap();
        cx.spawn(async move |cx| {
            let ex = cx.background_executor().clone();
            ex.timer(Duration::from_millis(500)).await;
            let open = |profile: Option<&'static str>, x: f32| {
                cx.update(|cx| {
                    win.update(cx, |_, window, _| aui_cef::CefBackend::new_at_in(&*window, &format!("http://{ADDR}/"), (x, 0.0), (300.0, 300.0), (255, 255, 255, 255), profile))
                })
                .unwrap()
                .unwrap()
            };
            let mut shared = open(None, 0.0);
            let mut own = open(Some(OWN), 320.0);
            let mut failed = false;
            let mut expect = |what: &str, got: String, want: &str| {
                let ok = got.trim_matches('"') == want;
                failed |= !ok;
                println!("PROBE {} {what}: {got}", if ok { "PASS" } else { "FAIL" });
            };
            if check {
                expect("the profile is on disk", root.join(OWN).join("Preferences").exists().to_string(), "true");
                expect("its own storage and cookies outlive the run", ask(&mut own, 1, READ, &ex).await, "own|kept=own; session=own");
                expect("and the engine's own profile keeps its", ask(&mut shared, 2, READ, &ex).await, "shared|-");
                drop(own);
                ex.timer(Duration::from_secs(2)).await;
                own = open(Some(OWN), 320.0);
                expect("it opens again after its last page closed", ask(&mut own, 5, READ, &ex).await, "own|kept=own; session=own");
                drop(own);
                aui_cef::forget_profile(OWN);
                own = open(Some("Agents-2"), 320.0);
                expect("the next profile starts empty", ask(&mut own, 3, READ, &ex).await, "-|-");
                // As Baaz does: the old folder goes while Chromium still runs.
                ex.timer(Duration::from_secs(2)).await;
                expect("the old folder deletes", std::fs::remove_dir_all(root.join(OWN)).is_ok().to_string(), "true");
                ex.timer(Duration::from_secs(2)).await;
                expect("the engine's own is untouched", ask(&mut shared, 4, READ, &ex).await, "shared|-");
            } else {
                let write = format!("localStorage.setItem('who', 'own'); document.cookie = 'kept=own; max-age=86400'; document.cookie = 'session=own'; {READ}");
                expect("a page in its own profile opens and stores", ask(&mut own, 1, &write, &ex).await, "own|kept=own; session=own");
                expect("the engine's own profile sees none of it", ask(&mut shared, 2, READ, &ex).await, "-|-");
                expect("and stores its own", ask(&mut shared, 3, &format!("localStorage.setItem('who', 'shared'); {READ}"), &ex).await, "shared|-");
                expect("apart from the first", ask(&mut own, 4, READ, &ex).await, "own|kept=own; session=own");
            }
            drop((own, shared));
            aui_cef::shutdown(Duration::from_secs(5));
            println!("PROBE {}", if failed { "FAILED" } else { "ALL PASS" });
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
