//! The process-wide CEF lifecycle.
//!
//! 1. [`preload`] at the very top of `main()`: maps the framework when the app
//!    bundle carries it (Chromium's allocator shim must own the malloc zone
//!    before the app allocates in earnest — cmux's finding) and does nothing
//!    otherwise, so a `cargo run` binary or a bundle without CEF simply stays
//!    on WebKit.
//! 2. [`configure`] once the host knows where the profile lives.
//! 3. [`ensure_initialized`] on the first page: `CefInitialize` after the
//!    app's run loop has started, driven by an external message pump on the
//!    main run loop (spike S1: 182 ms; the non-pump variant crashes).
//! 4. [`shutdown`] from the host's quit hook: close every page, pump until
//!    they are gone (bounded), then `CefShutdown`.
//!
//! Everything here runs on the main thread, which is CEF's UI thread under an
//! external pump.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cef::*;

unsafe extern "C" {
    fn aui_cef_install_app_conformance() -> i32;
    fn aui_cef_pump_start(work: extern "C" fn());
    fn aui_cef_pump_schedule(delay_ms: i64);
    fn aui_cef_pump_stop();
    fn aui_cef_pump_set_max(seconds: f64);
}

/// Where the runtime is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// No framework in the bundle (or [`preload`] not called): use WebKit.
    Unavailable,
    /// The framework is mapped; `CefInitialize` has not run.
    Loaded,
    /// Initialised and pumping.
    Ready,
    /// `CefInitialize` returned false; pages fall back.
    Failed,
    /// [`shutdown`] ran. CEF cannot be initialised twice in one process.
    ShutDown,
}

/// The profile root CEF was configured with. A profile with its own sign-ins
/// is a folder directly in it, as Chromium requires.
pub(crate) fn cache_root() -> Option<PathBuf> {
    CONFIG.with(|slot| slot.borrow().as_ref().map(|config| real_path(&config.cache_dir)))
}

/// `dir`, made if missing, with no symlink in its path. CEF resolves a
/// profile's folder but not the root, and refuses a folder that then does not
/// sit under it (`/private/var/…` under `/var/…`), giving that profile an
/// in-memory one instead.
fn real_path(dir: &Path) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    dir.canonicalize().unwrap_or_else(|_| dir.to_owned())
}

/// What the host decides before the first page.
#[derive(Clone, Debug)]
pub struct Config {
    /// The profile root (cookies, storage, cache, passwords).
    pub cache_dir: PathBuf,
    /// Use Chromium's mock keychain instead of a "<App> Safe Storage" item.
    /// For ad-hoc signed development builds, where every re-sign would
    /// re-prompt; passwords saved with it are not protected by the keychain.
    pub mock_keychain: bool,
    /// Where CEF writes its own log, if anywhere.
    pub log_file: Option<PathBuf>,
}

thread_local! {
    static LOADER: RefCell<Option<library_loader::LibraryLoader>> = const { RefCell::new(None) };
    static STATE: Cell<State> = const { Cell::new(State::Unavailable) };
    static CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
}

/// The framework binary inside a bundle whose executable is `exe`
/// (`App.app/Contents/MacOS/App` → `App.app/Contents/Frameworks/…`).
pub(crate) fn framework_path(exe: &Path) -> PathBuf {
    exe.parent()
        .unwrap_or(Path::new("."))
        .join("../Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework")
}

/// Maps the CEF framework if the bundle carries it. Call first thing in
/// `main()`. Returns whether CEF is available. `AUI_CEF_DISABLE=1` forces
/// WebKit.
pub fn preload() -> bool {
    if std::env::var_os("AUI_CEF_DISABLE").is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    // `LibraryLoader::new` unwraps a canonicalize: check first, or a bundle
    // without the framework panics instead of falling back.
    if !framework_path(&exe).exists() {
        return false;
    }
    let loader = library_loader::LibraryLoader::new(&exe, false);
    if !loader.load() {
        eprintln!("aui-cef: the framework is in the bundle but did not load");
        return false;
    }
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    // Kept for the process's life: dropping the loader unloads the framework.
    LOADER.with(|slot| *slot.borrow_mut() = Some(loader));
    STATE.set(State::Loaded);
    true
}

/// Records where the profile lives. Call before the first page.
pub fn configure(config: Config) {
    CONFIG.with(|slot| *slot.borrow_mut() = Some(config));
}

/// Where the runtime is.
pub(crate) fn state() -> State {
    STATE.get()
}

/// Whether a page can be created on CEF now or after a lazy init.
pub fn available() -> bool {
    matches!(state(), State::Loaded | State::Ready)
}

/// How long the safety pump may sleep with no page open: CEF schedules its
/// own work, and nothing on screen needs the 30 Hz safety net.
const IDLE_PUMP_SECONDS: f64 = 1.0;

extern "C" fn pump_work() {
    do_message_loop_work();
    let max = if crate::backend::open_count() == 0 { IDLE_PUMP_SECONDS } else { 0.0 };
    // SAFETY: the pump runs on the main run loop, where the shim keeps its timer.
    unsafe { aui_cef_pump_set_max(max) };
}

/// Chromium features every Baaz page runs without (see
/// `on_before_command_line_processing`): the macOS media-key and Now
/// Playing integrations that trigger the Apple Music privacy prompt.
pub(crate) const DISABLED_FEATURES: &str = "HardwareMediaKeyHandling";

/// `existing` (a comma list) with every name in `add` appended once, order
/// kept, blanks dropped.
pub(crate) fn merge_features(existing: &str, add: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    for name in std::iter::once(existing).chain(add.iter().copied()).flat_map(|list| list.split(',')) {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
    }
    out.join(",")
}

wrap_app! {
    struct AuiApp {
        mock_keychain: bool,
    }

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(AuiBrowserProcess::new(()))
        }

        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            if let Some(command_line) = command_line {
                // The shared pages are always `Default`'s. Without this Chromium
                // starts on the profile used LAST, so after a run that showed
                // a page with its own sign-ins the shared pages opened in that
                // one (found by `examples/profiles.rs`).
                command_line.append_switch_with_value(Some(&CefString::from("profile-directory")), Some(&CefString::from("Default")));
                if self.mock_keychain {
                    command_line.append_switch(Some(&CefString::from("use-mock-keychain")));
                }
                // Always off: Chromium's hardware media keys and its media
                // session (Now Playing) go through macOS's MediaPlayer
                // framework, which macOS treats as Apple Music / media-library
                // access — a TCC prompt ("would like to access Apple Music…")
                // that an ad-hoc-signed build re-asks after every rebuild.
                // `AUI_CEF_DISABLE_FEATURES=A,B` adds more (a diagnosis aid for
                // Chromium UI features, no rebuild).
                // MERGED into whatever list CEF already passes, never replacing
                // it: CEF disables features of its own (seen live:
                // AutofillActorMode, GlicActorUi, KillOnInvalidNavigationHeaders,
                // LensOverlay), and a second switch that replaced that list
                // re-enabled them and crashed window creation, 3 runs of 3.
                let key = CefString::from("disable-features");
                let existing = if command_line.has_switch(Some(&key)) != 0 {
                    CefString::from(&command_line.switch_value(Some(&key))).to_string()
                } else {
                    String::new()
                };
                let extra = std::env::var("AUI_CEF_DISABLE_FEATURES").unwrap_or_default();
                let features = merge_features(&existing, &[DISABLED_FEATURES, extra.trim()]);
                if !features.is_empty() {
                    command_line.append_switch_with_value(Some(&key), Some(&CefString::from(features.as_str())));
                }
            }
        }
    }
}

wrap_browser_process_handler! {
    struct AuiBrowserProcess {
        _unit: (),
    }

    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            // SAFETY: the shim takes a plain integer from any thread and hops to the
            // main run loop itself.
            unsafe { aui_cef_pump_schedule(delay_ms) };
        }
    }
}

/// Asks the pump to run CEF's work now (after posting a task).
pub(crate) fn kick_pump() {
    // SAFETY: the shim takes a plain integer from any thread and hops to the
    // main run loop itself.
    unsafe { aui_cef_pump_schedule(0) };
}

/// Removes Chromium's own session-restore data from every profile before CEF
/// starts. The host restores its tabs itself; Chromium's copy is never wanted.
/// Found live (2026-10-06): an unclean exit leaves `exit_type: Crashed`, and
/// at the next launch Chrome-style CEF reopened every saved page from
/// `Default/Sessions` as its OWN standalone browser windows (one visible
/// "about:blank" window with a toolbar, the rest hidden) outside the host.
/// A profile is `Default` or a folder in the root with a `Preferences` file.
/// Returns the paths it removed.
pub(crate) fn discard_chromium_session(cache_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut profiles = vec![cache_dir.join("Default")];
    if let Ok(entries) = std::fs::read_dir(cache_dir) {
        profiles.extend(entries.flatten().map(|e| e.path()).filter(|p| !p.ends_with("Default") && p.join("Preferences").is_file()));
    }
    let mut removed = Vec::new();
    for profile in profiles {
        for name in ["Sessions", "Current Session", "Current Tabs", "Last Session", "Last Tabs"] {
            let path = profile.join(name);
            let gone = if path.is_dir() {
                std::fs::remove_dir_all(&path).is_ok()
            } else if path.exists() {
                std::fs::remove_file(&path).is_ok()
            } else {
                false
            };
            if gone {
                removed.push(path);
            }
        }
    }
    removed
}

/// Initialises CEF once, lazily. Must run on the main thread after the app's
/// run loop has started.
pub(crate) fn ensure_initialized() -> Result<(), String> {
    match state() {
        State::Ready => return Ok(()),
        State::Loaded => {}
        other => return Err(format!("CEF is not available ({other:?})")),
    }
    let config = CONFIG
        .with(|slot| slot.borrow().clone())
        .ok_or_else(|| String::from("aui-cef: configure() was not called"))?;
    let started = Instant::now();
    // SAFETY: installs the NSApplication conformance once, on the main thread,
    // before CEF starts; it takes no arguments.
    let conformance = unsafe { aui_cef_install_app_conformance() };
    // SAFETY: `pump_work` is a plain `extern "C"` function that lives for the
    // program; the shim calls it on the main run loop.
    unsafe { aui_cef_pump_start(pump_work) };
    discard_chromium_session(&config.cache_dir);
    let cache = real_path(&config.cache_dir).to_string_lossy().into_owned();
    let log = config.log_file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let settings = Settings {
        external_message_pump: 1,
        no_sandbox: 0,
        // The host's own argv (its flags) is never Chromium's.
        command_line_args_disabled: 1,
        root_cache_path: CefString::from(cache.as_str()),
        // An empty cache_path would make the global context incognito.
        cache_path: CefString::from(cache.as_str()),
        persist_session_cookies: 1,
        log_severity: LogSeverity::WARNING,
        log_file: CefString::from(log.as_str()),
        ..Default::default()
    };
    let args = cef::args::Args::new();
    let mut app = AuiApp::new(config.mock_keychain);
    let ok = initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), std::ptr::null_mut());
    if ok == 1 {
        STATE.set(State::Ready);
        eprintln!(
            "aui-cef: initialised in {} ms (app conformance {conformance:#b}, profile {cache})",
            started.elapsed().as_millis()
        );
        Ok(())
    } else {
        // SAFETY: stops the timer `aui_cef_pump_start` installed above, main thread.
        unsafe { aui_cef_pump_stop() };
        STATE.set(State::Failed);
        Err(String::from("CefInitialize returned false"))
    }
}

/// Starts CEF on the main queue's next turn, outside whatever host update is
/// running. Call once the app's window is up: a page opened later finds CEF
/// ready, so `CefInitialize` never runs inside a host update (inside one it
/// lost that update live — the pane asking for the page closed).
pub fn warm_up_soon() {
    if state() != State::Loaded {
        return;
    }
    crate::backend::defer(|| {
        if let Err(error) = ensure_initialized() {
            eprintln!("aui-cef: warm-up failed: {error}");
        }
    });
}

/// The longest [`shutdown`] waits for pages, however steadily they close.
const CLOSE_CAP: Duration = Duration::from_secs(15);

/// Closes every page, pumps until they are gone, then shuts CEF down. It gives
/// up when no page has closed for `budget`, or after 15 s in all.
///
/// `false` when pages were still open then: shutting CEF down under a live
/// page reads freed memory (129 pages, live, 3 Dec 2026), so it is left
/// running and the host must end the process at once, with `_exit`, not by
/// returning. `true` when CEF shut down, or never started.
pub fn shutdown(budget: Duration) -> bool {
    if state() != State::Ready {
        return true;
    }
    let started = Instant::now();
    crate::backend::close_all();
    let (mut open, mut closed_at) = (crate::backend::open_count(), started);
    while open > 0 && closed_at.elapsed() < budget && started.elapsed() < CLOSE_CAP {
        do_message_loop_work();
        std::thread::sleep(Duration::from_millis(10));
        let left = crate::backend::open_count();
        if left < open {
            closed_at = Instant::now();
        }
        open = left;
    }
    if open > 0 {
        eprintln!("aui-cef: {open} pages still open after {} ms; not shutting CEF down", started.elapsed().as_millis());
        return false;
    }
    // Before the settle, so Chromium still runs while the profiles go.
    crate::backend::release_profiles();
    // A short settle: Chrome-style browsers outlive their CEF browsers by a
    // few tasks, and shutting down inside that window CHECK-crashed for cmux.
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        do_message_loop_work();
        std::thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: stops the pump timer before CEF shuts down, main thread.
    unsafe { aui_cef_pump_stop() };
    cef::shutdown();
    STATE.set(State::ShutDown);
    eprintln!("aui-cef: shut down in {} ms", started.elapsed().as_millis());
    true
}

/// Entry point for the helper executable CEF launches for its renderer, GPU,
/// network and other processes. Returns the process exit code.
pub fn run_helper() -> i32 {
    let args = cef::args::Args::new();
    let _sandbox = {
        let mut sandbox = cef::sandbox::Sandbox::new();
        sandbox.initialize(args.as_main_args());
        sandbox
    };
    let Ok(exe) = std::env::current_exe() else { return 1 };
    let loader = library_loader::LibraryLoader::new(&exe, true);
    if !loader.load() {
        eprintln!("aui-cef helper: the framework did not load");
        return 1;
    }
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let code = execute_process(Some(args.as_main_args()), None::<&mut App>, std::ptr::null_mut());
    drop(loader);
    code
}

#[cfg(test)]
mod session_tests {
    use super::discard_chromium_session;

    #[test]
    fn chromium_session_data_is_removed_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("aui-cef-session-{}", std::process::id()));
        let profile = root.join("Default");
        std::fs::create_dir_all(profile.join("Sessions")).unwrap();
        std::fs::write(profile.join("Sessions/Session_1"), b"x").unwrap();
        std::fs::write(profile.join("Current Session"), b"x").unwrap();
        std::fs::write(profile.join("Preferences"), b"{}").unwrap();
        std::fs::create_dir_all(profile.join("Local Storage")).unwrap();
        let removed = discard_chromium_session(&root);
        assert_eq!(removed.len(), 2, "{removed:?}");
        assert!(!profile.join("Sessions").exists());
        assert!(!profile.join("Current Session").exists());
        assert!(profile.join("Preferences").exists(), "settings are kept");
        assert!(profile.join("Local Storage").exists(), "site data is kept");
        // A profile with its own sign-ins restores nothing either; a folder
        // that is no profile is left alone.
        let own = root.join("Space-work");
        std::fs::create_dir_all(own.join("Sessions")).unwrap();
        std::fs::write(own.join("Preferences"), b"{}").unwrap();
        std::fs::write(own.join("Cookies"), b"x").unwrap();
        std::fs::create_dir_all(root.join("Safe Browsing/Sessions")).unwrap();
        discard_chromium_session(&root);
        assert!(!own.join("Sessions").exists(), "nor does a second profile's");
        assert!(own.join("Cookies").exists() && root.join("Safe Browsing/Sessions").exists());
        assert!(discard_chromium_session(&root).is_empty(), "a second run finds nothing");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod root_tests {
    /// Found by `examples/profiles.rs`: a root through a symlink lost every
    /// own profile to an in-memory one.
    #[test]
    fn the_root_is_made_and_holds_no_symlink() {
        let base = std::env::temp_dir().join(format!("aui-cef-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("real")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
        let root = super::real_path(&base.join("link/Chromium"));
        assert!(root.is_dir());
        assert_eq!(root, base.canonicalize().unwrap().join("real/Chromium"));
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod feature_merge_tests {
    use super::merge_features;

    #[test]
    fn merge_keeps_cefs_list_and_appends_ours_once() {
        assert_eq!(merge_features("LensOverlay,GlicActorUi", &["HardwareMediaKeyHandling", ""]), "LensOverlay,GlicActorUi,HardwareMediaKeyHandling");
        assert_eq!(merge_features("A", &["A,B", " B , C "]), "A,B,C");
        assert_eq!(merge_features("", &["", ""]), "");
    }
}
