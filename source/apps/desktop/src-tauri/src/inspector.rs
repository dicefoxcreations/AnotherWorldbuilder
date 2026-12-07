//! The web view's inspector: a door through which a program outside runs
//! code inside the app — every command the window may send, with the rights
//! of whoever is signed in.
//!
//! The web view opens it by itself when the app is started with one of its
//! variables (`WEBKIT_INSPECTOR_HTTP_SERVER=127.0.0.1:9333`, WebView2's
//! `--remote-debugging-port`): a port on this device that asks nobody — not
//! even a web page in the browser, which may knock at a loopback address.
//! The test and performance tools (`testdata/tools`) use it.
//!
//! A release build lets it open only where the options allow it — off
//! until switched on, and only from the next start, for the web view reads
//! the variables once, when it is made. Otherwise they are taken away
//! before there is a window. A debug build always lets it open.
//!
//! The setting lies beside `locations.json`, where it can be read before
//! the app knows its profile.

use super::*;
use std::sync::OnceLock;

/// The app's identifier — Tauri's folder for its configuration bears it.
pub(crate) const IDENTIFIER: &str = "com.dicefoxcreations.anotherworldbuilder";
const FILE: &str = "developer.json";
/// WebKitGTK's: each one opens a door of its own kind.
const WEBKIT: [&str; 3] = ["WEBKIT_INSPECTOR_SERVER", "WEBKIT_INSPECTOR_HTTP_SERVER", "WEBKIT_INSPECTOR_PIPE_SERVER"];
/// WebView2's: whatever the Edge engine is told besides — a remote debugger among it.
const WEBVIEW2: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

/// What the configuration keeps.
#[derive(Serialize, Deserialize, Default, Clone, Copy)]
pub struct Settings {
    #[serde(default)]
    pub inspector: bool,
}

/// How this start went: open on which address — or asked for and kept shut.
#[derive(Default, Clone)]
struct AtStart {
    open: Option<String>,
    refused: bool,
}

static AT_START: OnceLock<AtStart> = OnceLock::new();

/// The folder Tauri gives the app's configuration (`app_config_dir`) — found
/// without it: `AW_PROFILE_ROOT` as in `profile::config_dir`, else the
/// system's configuration folder with the identifier.
pub(crate) fn config_dir() -> Option<PathBuf> {
    if let Some(root) = profile::profile_root() {
        return root.is_absolute().then_some(root);
    }
    system_config().map(|d| d.join(IDENTIFIER))
}

#[cfg(target_os = "windows")]
fn system_config() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn system_config() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn system_config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

pub(crate) fn load_from(dir: &Path) -> Settings {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_to(dir: &Path, s: Settings) -> Answer<()> {
    std::fs::create_dir_all(dir)?;
    aw_store::durable::write(&dir.join(FILE), &serde_json::to_vec_pretty(&s)?)?;
    Ok(())
}

/// The variables that ask for a door, with what they ask: a WebView2 line
/// only where it names a remote debugger.
fn asked() -> Vec<(&'static str, String)> {
    let mut asked: Vec<(&'static str, String)> = WEBKIT.iter().filter_map(|v| std::env::var(v).ok().map(|x| (*v, x))).collect();
    if let Ok(args) = std::env::var(WEBVIEW2) {
        if args.contains("remote-debugging") {
            asked.push((WEBVIEW2, args));
        }
    }
    asked
}

/// What becomes of the variables asked for: how the start went, and which
/// of them to take away.
fn decide(allowed: bool, asked: &[(&'static str, String)]) -> (AtStart, Vec<&'static str>) {
    if asked.is_empty() {
        (AtStart::default(), Vec::new())
    } else if allowed {
        let open = asked.iter().map(|(_, x)| x.as_str()).collect::<Vec<_>>().join(", ");
        (AtStart { open: Some(open), refused: false }, Vec::new())
    } else {
        (AtStart { open: None, refused: true }, asked.iter().map(|(name, _)| *name).collect())
    }
}

/// Decides, at start, whether the inspector may open — before any window
/// and before any thread: the variables are changed while nobody else reads
/// them.
pub fn guard() {
    let allowed = cfg!(debug_assertions) || config_dir().is_some_and(|d| load_from(&d).inspector);
    let (at, remove) = decide(allowed, &asked());
    for name in remove {
        std::env::remove_var(name);
    }
    let _ = AT_START.set(at);
}

// --- Commands ---------------------------------------------------------------

/// The switch as the options show it.
#[derive(Serialize)]
pub struct View {
    /// Allowed from the next start.
    pub allowed: bool,
    /// A debug build: always allowed, the switch changes nothing.
    pub always: bool,
    /// Open now — on which address.
    pub open: Option<String>,
    /// Asked for at this start, and kept shut.
    pub refused: bool,
}

fn view() -> View {
    let at = AT_START.get().cloned().unwrap_or_default();
    View {
        allowed: config_dir().is_some_and(|d| load_from(&d).inspector),
        always: cfg!(debug_assertions),
        open: at.open,
        refused: at.refused,
    }
}

#[tauri::command(async)]
pub fn developer_settings() -> Answer<View> {
    Ok(view())
}

#[tauri::command(async)]
pub fn developer_inspector(allowed: bool) -> Answer<View> {
    let dir = config_dir().ok_or_else(|| AppError("There is no folder for the configuration.".into()))?;
    save_to(&dir, Settings { inspector: allowed })?;
    Ok(view())
}

#[cfg(test)]
#[path = "inspector_tests.rs"]
mod tests;
