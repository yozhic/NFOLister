//! Where NFOLister.ini lives. Platform independent part: the order of the
//! candidates. Windows calls are in `ini.rs`.

use std::path::{Path, PathBuf};

/// Candidate files in priority order. `exists` and `writable` are callbacks so
/// that the rule can be tested without a file system.
///
/// 1. `<plugin dir>\NFOLister.ini` — if the file exists.
/// 2. `<wincmd.ini dir>\NFOLister.ini` (%COMMANDER_INI%).
///
/// Returns (read order, write target). The write target is the first candidate
/// that can be written. It is read first, so changes made by the plugin win
/// over a read-only file in the plugin folder.
pub fn plan(
    plugin_ini: Option<PathBuf>,
    wincmd_side_ini: Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
    writable: impl Fn(&Path) -> bool,
) -> (Vec<PathBuf>, Option<PathBuf>) {
    let c1 = plugin_ini.filter(|p| exists(p));
    let c2 = wincmd_side_ini;

    let mut read: Vec<PathBuf> = Vec::new();
    for p in [&c1, &c2].into_iter().flatten() {
        if exists(p) && !read.iter().any(|q| same(q, p)) {
            read.push(p.clone());
        }
    }

    let mut target = c1.clone().filter(|p| writable(p));
    if target.is_none() {
        // The second file may not exist yet: it is created on the first write.
        target = c2.filter(|p| !exists(p) || writable(p));
    }

    if let Some(t) = &target {
        read.retain(|q| !same(q, t));
        if exists(t) {
            read.insert(0, t.clone());
        }
    }
    (read, target)
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn plugin_ini_writable_wins() {
        let (read, target) = plan(Some(p("plug.ini")), Some(p("side.ini")), |_| true, |_| true);
        assert_eq!(target, Some(p("plug.ini")));
        assert_eq!(read, vec![p("plug.ini"), p("side.ini")]);
    }

    #[test]
    fn plugin_ini_read_only() {
        let (read, target) =
            plan(Some(p("plug.ini")), Some(p("side.ini")), |_| true, |x| x != Path::new("plug.ini"));
        assert_eq!(target, Some(p("side.ini")));
        assert_eq!(read, vec![p("side.ini"), p("plug.ini")]);
    }

    #[test]
    fn nothing_exists() {
        let (read, target) = plan(Some(p("plug.ini")), Some(p("side.ini")), |_| false, |_| true);
        assert!(read.is_empty());
        assert_eq!(target, Some(p("side.ini")));
    }

    #[test]
    fn no_plugin_ini() {
        let (read, target) = plan(Some(p("plug.ini")), Some(p("side.ini")), |x| x != Path::new("plug.ini"), |_| true);
        assert_eq!(target, Some(p("side.ini")));
        assert_eq!(read, vec![p("side.ini")]);
    }
}
