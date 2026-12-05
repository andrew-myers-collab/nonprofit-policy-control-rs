//! Path helpers: absolute paths without a file system lookup, compare keys, and relative paths.

use std::path::{Component, Path, PathBuf};

/// Make a path absolute and remove "." and ".." parts. Symbolic links are not resolved.
pub fn absolute(p: &Path) -> PathBuf {
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                let last_is_name = matches!(out.components().next_back(), Some(Component::Normal(_)));
                if last_is_name {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A key to compare two paths. Windows compares without case.
pub fn key(p: &Path) -> String {
    let text = absolute(p).to_string_lossy().to_string();
    if cfg!(windows) {
        text.replace('/', "\\").to_lowercase()
    } else {
        text
    }
}

fn part_key(c: &Component) -> String {
    let text = c.as_os_str().to_string_lossy().to_string();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// The path of `target` relative to the folder `start`, with "/" separators.
/// Give the absolute path when the two have no common root (two drives on Windows).
pub fn relative(target: &Path, start: &Path) -> String {
    let t = absolute(target);
    let s = absolute(start);
    let tc: Vec<Component> = t.components().collect();
    let sc: Vec<Component> = s.components().collect();
    let first_same = match (tc.first(), sc.first()) {
        (Some(a), Some(b)) => part_key(a) == part_key(b),
        _ => false,
    };
    if !first_same {
        return t.to_string_lossy().replace('\\', "/");
    }
    let mut common = 0;
    while common < tc.len() && common < sc.len() && part_key(&tc[common]) == part_key(&sc[common]) {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..sc.len() {
        parts.push("..".to_string());
    }
    for c in &tc[common..] {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Join a folder text and a name the way the original shows paths.
pub fn join_text(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir.ends_with('/') || (cfg!(windows) && dir.ends_with('\\')) {
        format!("{}{}", dir, name)
    } else {
        format!("{}{}{}", dir, std::path::MAIN_SEPARATOR, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths() {
        let base = absolute(Path::new("work"));
        let target = base.join("policies").join("a.md");
        let out = base.join("out");
        assert_eq!(relative(&target, &out), "../policies/a.md");
        assert_eq!(relative(&base, &base), ".");
    }

    #[test]
    fn keys_ignore_dot_parts() {
        assert_eq!(key(Path::new("a/./b/../c.md")), key(Path::new("a/c.md")));
    }
}
