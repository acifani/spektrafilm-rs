//! Repository path checks for reference output.
//!
//! Provisional references must stay outside the repository. These helpers
//! resolve paths without requiring the output directory to exist yet, so the
//! render command can refuse an in-repository destination before writing
//! anything.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Root of the current git worktree.
pub fn repository_root() -> Result<PathBuf> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("running git rev-parse --show-toplevel")?;
    if !output.status.success() {
        bail!(
            "git rev-parse --show-toplevel failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let root = String::from_utf8(output.stdout).context("git printed non-UTF-8 output")?;
    let root = root.trim();
    if root.is_empty() {
        bail!("git rev-parse --show-toplevel printed nothing");
    }
    Path::new(root)
        .canonicalize()
        .with_context(|| format!("resolving repository root {root}"))
}

/// Resolve a possibly non-existent path to an absolute form, following
/// symlinks in the part that exists.
pub fn resolve_path(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .context("getting current directory")?
            .join(path)
    };
    let mut existing = absolute.as_path();
    let mut suffix = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .with_context(|| format!("cannot resolve {}", path.display()))?
            .to_os_string();
        suffix.push(name);
        existing = existing
            .parent()
            .with_context(|| format!("cannot resolve {}", path.display()))?;
    }
    let mut resolved = existing
        .canonicalize()
        .with_context(|| format!("resolving {}", existing.display()))?;
    for part in suffix.iter().rev() {
        resolved.push(part);
    }
    Ok(normalize_lexically(&resolved))
}

/// True when `path` is `root` or is below `root`.
pub fn path_is_within(root: &Path, path: &Path) -> bool {
    path.starts_with(root)
}

/// Refuse an output directory that is inside the repository.
///
/// Both paths are resolved before comparison. The production caller passes a
/// canonical repository root, but callers and tests may hold a symlinked or
/// short/long-form path (for example `/var/...` versus `/private/var/...` on
/// macOS, or a Windows 8.3 path).
pub fn ensure_outside_repository(output: &Path, repository: &Path) -> Result<()> {
    let output = resolve_path(output)?;
    let repository = resolve_path(repository)?;
    if path_is_within(&repository, &output) {
        bail!(
            "refusing to write references inside the repository: {} (repository root {})",
            output.display(),
            repository.display()
        );
    }
    Ok(())
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                result.push(component.as_os_str());
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "spektrafilm-refs-repo-{}-{}-{name}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).expect("create temp root");
        path
    }

    #[test]
    fn containment_uses_path_components() {
        let root = Path::new("/tmp/example/repo");
        assert!(path_is_within(root, Path::new("/tmp/example/repo")));
        assert!(path_is_within(root, Path::new("/tmp/example/repo/out")));
        assert!(path_is_within(root, Path::new("/tmp/example/repo/a/b/c")));
        assert!(!path_is_within(root, Path::new("/tmp/example/repository")));
        assert!(!path_is_within(root, Path::new("/tmp/example/repo-extra")));
        assert!(!path_is_within(root, Path::new("/tmp/example")));
    }

    #[test]
    fn non_existent_output_inside_repository_is_refused() {
        let base = temp_root("inside");
        let repository = base.join("repo");
        std::fs::create_dir_all(&repository).expect("create repo dir");
        let output = repository.join("refs").join("provisional");
        let error = ensure_outside_repository(&output, &repository).expect_err("inside repo");
        assert!(error.to_string().contains("inside the repository"));
        std::fs::remove_dir_all(&base).expect("remove temp root");
    }

    #[test]
    fn outside_output_is_allowed_and_parent_components_are_resolved() {
        let base = temp_root("outside");
        let repository = base.join("repo");
        std::fs::create_dir_all(&repository).expect("create repo dir");
        let output = base.join("refs").join("provisional");
        ensure_outside_repository(&output, &repository).expect("outside repo");
        let sneaky = repository.join("..").join("outside");
        ensure_outside_repository(&sneaky, &repository).expect("resolved outside repo");
        std::fs::remove_dir_all(&base).expect("remove temp root");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_repository_and_output_are_canonicalized() {
        use std::os::unix::fs::symlink;

        let base = temp_root("symlink");
        let real_repository = base.join("real-repository");
        let real_refs = real_repository.join("refs");
        std::fs::create_dir_all(&real_refs).expect("create real repository");

        let repository_link = base.join("repository-link");
        symlink(&real_repository, &repository_link).expect("create repository symlink");
        let output = real_refs.join("provisional");
        let error =
            ensure_outside_repository(&output, &repository_link).expect_err("linked repository");
        assert!(error.to_string().contains("inside the repository"));

        let output_link = base.join("output-link");
        symlink(&real_refs, &output_link).expect("create output symlink");
        let linked_output = output_link.join("provisional");
        let error =
            ensure_outside_repository(&linked_output, &real_repository).expect_err("linked output");
        assert!(error.to_string().contains("inside the repository"));

        std::fs::remove_dir_all(&base).expect("remove temp root");
    }
}
