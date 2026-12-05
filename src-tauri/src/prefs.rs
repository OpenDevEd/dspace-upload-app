//! Settings kept between runs in the app's settings folder (prefs.json): the DSpace login
//! and the Crossref settings, with their passwords only if the person ticked "Remember the
//! password" (otherwise the Crossref password is kept in memory until the app closes).
//! The file is plain JSON, readable only by the person's own account: created with mode 600
//! on Linux and macOS, and on Windows kept in the local (not roaming) AppData folder, which
//! is private to the user and not copied to a server with a roaming profile. It is written
//! to a temporary file first and then moved into place, so it is never left half-written;
//! a file that cannot be read is kept aside (prefs.json.unreadable) rather than overwritten.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

/// The Crossref password while the app runs, when it is not to be remembered on disk.
static CROSSREF_PASSWORD: Mutex<String> = Mutex::new(String::new());

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct DSpacePrefs {
    pub base: String,
    pub user: String,
    pub password: String,
    pub remember: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct CrossrefPrefs {
    /// false: Crossref's test system (test.crossref.org); true: the live system
    pub live: bool,
    /// e.g. 10.12345
    pub prefix: String,
    /// start of the suffix: 10.12345/<stem>.<handle number>
    pub stem: String,
    pub user: String,
    pub password: String,
    pub depositor_name: String,
    pub email: String,
    /// institution_name in dissertation records
    pub institution: String,
}


#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub dspace: DSpacePrefs,
    pub crossref: CrossrefPrefs,
}

/// Where the settings are: the local AppData folder on Windows, the config folder elsewhere.
fn path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = if cfg!(windows) { app.path().app_local_data_dir() } else { app.path().app_config_dir() };
    Ok(dir.map_err(|e| e.to_string())?.join("prefs.json"))
}

/// Where versions up to 0.3.3 kept them (on Windows: the roaming folder).
fn old_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    let p = app.path().app_config_dir().ok()?.join("prefs.json");
    (cfg!(windows) && p.exists()).then_some(p)
}

/// The app's data folder (ledgers, reports, Crossref batches), created if needed.
pub fn data_dir(app: &tauri::AppHandle, sub: &str) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?.join(sub);
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    Ok(d)
}

pub fn load(app: &tauri::AppHandle) -> Prefs {
    let Ok(p) = path(app) else { return Prefs::default() };
    let p = if p.exists() { p } else { old_path(app).unwrap_or(p) };
    let mut prefs: Prefs = match std::fs::read_to_string(&p) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            // keep it for the person to look at, instead of overwriting it with defaults
            let aside = p.with_extension("json.unreadable");
            eprintln!("{}: {e}; kept as {}", p.display(), aside.display());
            let _ = std::fs::rename(&p, &aside);
            Prefs::default()
        }),
        Err(_) => Prefs::default(),
    };
    if prefs.crossref.password.is_empty()
        && let Ok(pw) = CROSSREF_PASSWORD.lock()
    {
        prefs.crossref.password = pw.clone();
    }
    prefs
}

pub fn save(app: &tauri::AppHandle, prefs: &Prefs) -> Result<(), String> {
    let p = path(app)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut prefs = prefs.clone();
    if let Ok(mut pw) = CROSSREF_PASSWORD.lock() {
        *pw = prefs.crossref.password.clone();
    }
    if !prefs.dspace.remember {
        prefs.dspace.password.clear();
        prefs.crossref.password.clear();
    }
    let text = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
    write_private(&p, &text)?;
    if let Some(old) = old_path(app) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Write a file only its owner can read, all at once: a temporary file (mode 600 from the
/// start on Linux and macOS), then moved into place.
fn write_private(p: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let tmp = p.with_extension("json.tmp");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let err = |e: std::io::Error| format!("{}: {e}", p.display());
    let mut f = o.open(&tmp).map_err(err)?;
    #[cfg(unix)]
    {
        // a temporary file left by an older run may have other permissions
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(err)?;
    }
    f.write_all(text.as_bytes()).map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    std::fs::rename(&tmp, p).map_err(err)
}

#[cfg(test)]
mod tests {
    #[test]
    fn private_atomic_write() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tmp/prefs-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("prefs.json");
        super::write_private(&p, "{\"a\": 1}").unwrap();
        super::write_private(&p, "{\"a\": 2}").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"a\": 2}");
        assert!(!p.with_extension("json.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
}
