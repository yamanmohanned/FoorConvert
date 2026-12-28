//! The short list of recently used project files. It stores paths only, and the
//! application opens a listed path without showing a dialog.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "recent.json";
const LIMIT: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: String,
    pub name: String,
    /// Seconds since the Unix epoch.
    pub opened: u64,
}

fn read(data_dir: &Path) -> Vec<RecentProject> {
    // A missing or damaged list is only a lost convenience.
    fs::read(data_dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Listed projects that still exist, newest first.
pub(crate) fn list(data_dir: &Path) -> Vec<RecentProject> {
    read(data_dir).into_iter().filter(|r| Path::new(&r.path).is_file()).collect()
}

pub(crate) fn remember(data_dir: &Path, project: &Path, now: u64) {
    let path = project.to_string_lossy().into_owned();
    let name = project.file_stem().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    let mut entries = read(data_dir);
    entries.retain(|r| r.path != path);
    entries.insert(0, RecentProject { path, name, opened: now });
    entries.truncate(LIMIT);
    if let Ok(json) = serde_json::to_vec_pretty(&entries) {
        let _ = fs::create_dir_all(data_dir).and_then(|()| fs::write(data_dir.join(FILE), json));
    }
}
