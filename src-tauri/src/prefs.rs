//! Settings kept between runs in the app's settings folder (prefs.json): the DSpace login
//! (with the password, if the person chose to remember it) and the Crossref settings.
//! The file is plain JSON, readable only by the person's own account (mode 600 on Linux
//! and macOS; on Windows the user profile is private by default).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct DSpacePrefs {
    pub base: String,
    pub user: String,
    pub password: String,
    pub remember: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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

impl Default for CrossrefPrefs {
    fn default() -> Self {
        CrossrefPrefs {
            // nothing institution-specific: the "Université du Burundi" preset fills stem and institution
            live: false, prefix: String::new(), stem: String::new(), user: String::new(), password: String::new(),
            depositor_name: String::new(), email: String::new(), institution: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub dspace: DSpacePrefs,
    pub crossref: CrossrefPrefs,
}

fn path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("prefs.json"))
}

/// The app's data folder (ledgers, reports, Crossref batches), created if needed.
pub fn data_dir(app: &tauri::AppHandle, sub: &str) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?.join(sub);
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    Ok(d)
}

pub fn load(app: &tauri::AppHandle) -> Prefs {
    path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &tauri::AppHandle, prefs: &Prefs) -> Result<(), String> {
    let p = path(app)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut prefs = prefs.clone();
    if !prefs.dspace.remember {
        prefs.dspace.password.clear();
    }
    let text = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
