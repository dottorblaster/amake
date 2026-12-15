use crate::config::Task;
use crate::error::Error;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const KEY_VERSION: &str = "amake-cache-v1";

#[derive(Debug)]
pub struct CacheKey(String);

impl CacheKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub struct CacheEntry {
    pub key: String,
    pub stdout: Option<String>,
}

pub struct TaskCache {
    root: PathBuf,
}

impl TaskCache {
    pub fn new(amakefile_dir: &Path) -> Self {
        Self {
            root: amakefile_dir.join(".amake").join("cache"),
        }
    }

    pub fn path_for(&self, task_name: &str) -> PathBuf {
        self.root.join(format!("{task_name}.toml"))
    }

    pub fn lookup(&self, task_name: &str, key: &str) -> Option<CacheEntry> {
        let contents = std::fs::read_to_string(self.path_for(task_name)).ok()?;
        let entry: CacheFile = toml::from_str(&contents).ok()?;
        let entry = CacheEntry {
            key: entry.key,
            stdout: entry.stdout,
        };
        (entry.key == key).then_some(entry)
    }

    pub fn store(&self, task_name: &str, key: &str, stdout: Option<&str>) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let entry = CacheFile {
            key: key.to_string(),
            stdout: stdout.map(str::to_string),
        };
        let rendered = toml::to_string(&entry).map_err(std::io::Error::other)?;
        std::fs::write(self.path_for(task_name), rendered)
    }
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    stdout: Option<String>,
}

pub fn compute_key(
    task_name: &str,
    task: &Task,
    tool: &str,
    model: Option<&str>,
    workdir: Option<&Path>,
) -> Result<CacheKey, Error> {
    let cwd = std::env::current_dir()?;
    let base = match workdir {
        Some(dir) if dir.is_absolute() => dir.to_path_buf(),
        Some(dir) => cwd.join(dir),
        None => cwd,
    };
    compute_key_with_base(task_name, task, tool, model, &base)
}

fn compute_key_with_base(
    task_name: &str,
    task: &Task,
    tool: &str,
    model: Option<&str>,
    base: &Path,
) -> Result<CacheKey, Error> {
    let mut hasher = Sha256::new();
    feed_str(&mut hasher, "version", KEY_VERSION);
    feed_str(&mut hasher, "tool", tool);
    feed_str(&mut hasher, "model", model.unwrap_or(""));
    feed_str(&mut hasher, "extra_args", &task.extra_args.join("\0"));
    feed_str(
        &mut hasher,
        "auto_approve",
        if task.auto_approve { "1" } else { "0" },
    );
    feed_str(&mut hasher, "prompt", &task.prompt);

    let resolve = |path: &Path| -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            base.join(path)
        }
    };

    for path in &task.files {
        let resolved = resolve(path);
        let contents = match std::fs::read(&resolved) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::CacheInputMissing {
                    task: task_name.to_string(),
                    path: resolved,
                });
            }
            Err(e) => return Err(Error::Io(e)),
        };
        feed_str(&mut hasher, "file_path", &path.to_string_lossy());
        feed_bytes(&mut hasher, "file_contents", &contents);
    }

    for pattern in &task.inputs {
        feed_str(&mut hasher, "input_pattern", &pattern.to_string_lossy());
        let resolved_pattern = resolve(pattern);
        let pattern_str = resolved_pattern.to_string_lossy().into_owned();
        let mut matches: Vec<PathBuf> = match glob::glob(&pattern_str) {
            Ok(paths) => paths.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        };
        matches.sort();
        for path in matches {
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                continue;
            }
            let contents = std::fs::read(&path)?;
            let shown = path.strip_prefix(base).unwrap_or(&path);
            feed_str(&mut hasher, "input_path", &shown.to_string_lossy());
            feed_bytes(&mut hasher, "input_contents", &contents);
        }
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(CacheKey(hex))
}

fn feed_bytes(hasher: &mut Sha256, tag: &str, bytes: &[u8]) {
    hasher.update((tag.len() as u64).to_le_bytes());
    hasher.update(tag.as_bytes());
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn feed_str(hasher: &mut Sha256, tag: &str, value: &str) {
    feed_bytes(hasher, tag, value.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use tempfile::TempDir;

    fn task_from(toml: &str, name: &str) -> Task {
        Config::from_str(toml, Path::new("Amakefile"))
            .unwrap()
            .tasks[name]
            .clone()
    }

    fn key_for(dir: &TempDir, task: &Task) -> CacheKey {
        compute_key_with_base("t", task, "echo", None, dir.path()).unwrap()
    }

    #[test]
    fn key_is_stable_across_calls() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("input.txt"), "hello").unwrap();
        let task = task_from(
            r#"
[tasks.t]
prompt = "hi"
files = ["input.txt"]
"#,
            "t",
        );
        let first = key_for(&dir, &task);
        let second = key_for(&dir, &task);
        assert_eq!(first.as_str(), second.as_str());
    }

    #[test]
    fn key_changes_when_file_content_changes() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("input.txt"), "hello").unwrap();
        let task = task_from(
            r#"
[tasks.t]
prompt = "hi"
files = ["input.txt"]
"#,
            "t",
        );
        let before = key_for(&dir, &task);
        std::fs::write(dir.path().join("input.txt"), "goodbye").unwrap();
        let after = key_for(&dir, &task);
        assert_ne!(before.as_str(), after.as_str());
    }

    #[test]
    fn key_changes_when_prompt_changes() {
        let dir = TempDir::new().unwrap();
        let task_a = task_from(
            r#"
[tasks.t]
prompt = "first"
"#,
            "t",
        );
        let task_b = task_from(
            r#"
[tasks.t]
prompt = "second"
"#,
            "t",
        );
        assert_ne!(
            key_for(&dir, &task_a).as_str(),
            key_for(&dir, &task_b).as_str()
        );
    }

    #[test]
    fn key_glob_inputs_sorted_and_content_sensitive() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join("docs/a.md"), "a").unwrap();
        std::fs::write(dir.path().join("docs/b.md"), "b").unwrap();
        let task = task_from(
            r#"
[tasks.t]
prompt = "hi"
inputs = ["docs/*.md"]
"#,
            "t",
        );
        let first = key_for(&dir, &task);

        std::fs::remove_file(dir.path().join("docs/a.md")).unwrap();
        std::fs::remove_file(dir.path().join("docs/b.md")).unwrap();
        std::fs::write(dir.path().join("docs/b.md"), "b").unwrap();
        std::fs::write(dir.path().join("docs/a.md"), "a").unwrap();
        let recreated = key_for(&dir, &task);
        assert_eq!(first.as_str(), recreated.as_str());

        std::fs::write(dir.path().join("docs/b.md"), "changed").unwrap();
        let changed = key_for(&dir, &task);
        assert_ne!(first.as_str(), changed.as_str());
    }

    #[test]
    fn key_glob_matching_nothing_is_not_an_error() {
        let dir = TempDir::new().unwrap();
        let task = task_from(
            r#"
[tasks.t]
prompt = "hi"
inputs = ["docs/**/*.md"]
"#,
            "t",
        );
        let key = key_for(&dir, &task);
        assert!(!key.as_str().is_empty());
    }

    #[test]
    fn key_missing_files_entry_errors() {
        let dir = TempDir::new().unwrap();
        let task = task_from(
            r#"
[tasks.t]
prompt = "hi"
files = ["missing.txt"]
"#,
            "t",
        );
        let err = compute_key_with_base("t", &task, "echo", None, dir.path()).unwrap_err();
        assert!(matches!(err, Error::CacheInputMissing { ref task, .. } if task == "t"));
    }

    #[test]
    fn cache_store_lookup_round_trip() {
        let dir = TempDir::new().unwrap();
        let cache = TaskCache::new(dir.path());
        assert!(cache.lookup("t", "abc").is_none());

        cache.store("t", "abc", Some("captured\n")).unwrap();
        let entry = cache.lookup("t", "abc").unwrap();
        assert_eq!(entry.key, "abc");
        assert_eq!(entry.stdout.as_deref(), Some("captured\n"));

        cache.store("t", "abc", None).unwrap();
        let entry = cache.lookup("t", "abc").unwrap();
        assert_eq!(entry.stdout, None);
    }

    #[test]
    fn cache_lookup_key_mismatch_returns_none() {
        let dir = TempDir::new().unwrap();
        let cache = TaskCache::new(dir.path());
        cache.store("t", "abc", None).unwrap();
        assert!(cache.lookup("t", "different").is_none());
    }

    #[test]
    fn cache_lookup_unparseable_returns_none() {
        let dir = TempDir::new().unwrap();
        let cache = TaskCache::new(dir.path());
        std::fs::create_dir_all(dir.path().join(".amake/cache")).unwrap();
        std::fs::write(cache.path_for("t"), "not toml [[[").unwrap();
        assert!(cache.lookup("t", "abc").is_none());
    }
}
