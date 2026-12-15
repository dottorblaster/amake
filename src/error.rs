use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "Amakefile not found — create an Amakefile or amake.toml in your project, or specify one with -f"
    )]
    ConfigNotFound,

    #[error("failed to read {path}: {source}")]
    ConfigRead {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("failed to parse {path}: {source}")]
    ConfigParse {
        path: PathBuf,
        source: toml::de::Error,
    },

    #[error("unknown task {0:?} — run `amake list` to see available tasks")]
    UnknownTask(String),

    #[error(
        "no tool specified for task {0:?} and no default tool set — add `tool` to the task or set [defaults] tool"
    )]
    NoTool(String),

    #[error("dependency cycle detected: {0}")]
    DependencyCycle(String),

    #[error("task {task:?} references {{{{tasks.{dependency}.stdout}}}} but {reason}")]
    InvalidTaskReference {
        task: String,
        dependency: String,
        reason: String,
    },

    #[error("unresolved variable {{{{{variable}}}}} in task {task:?} — {hint}")]
    UnresolvedVariable {
        task: String,
        variable: String,
        hint: String,
    },

    #[error("{}", format_task_failed(.task, .code, *.attempts, .command, .stderr_tail))]
    TaskFailed {
        task: String,
        code: i32,
        attempts: u32,
        command: Option<String>,
        stderr_tail: Option<String>,
    },

    #[error("{}", format_task_signaled(.task, *.attempts, .command, .stderr_tail))]
    TaskSignaled {
        task: String,
        attempts: u32,
        command: Option<String>,
        stderr_tail: Option<String>,
    },

    #[error("{}", format_task_timeout(.task, *.timeout_secs, *.attempts, .command, .stderr_tail))]
    TaskTimeout {
        task: String,
        timeout_secs: u64,
        attempts: u32,
        command: Option<String>,
        stderr_tail: Option<String>,
    },

    #[error("{}", format_task_idle_killed(.task, *.idle_secs, *.idle_kill_secs, *.attempts, .command, .stderr_tail))]
    TaskIdleKilled {
        task: String,
        idle_secs: u64,
        idle_kill_secs: u64,
        attempts: u32,
        command: Option<String>,
        stderr_tail: Option<String>,
    },

    #[error("invalid retry config for {task:?}: {reason}")]
    InvalidRetryConfig { task: String, reason: String },

    #[error("task {task:?} has cache = true but input file {path} does not exist")]
    CacheInputMissing { task: String, path: PathBuf },

    #[error("editor failed: {reason}")]
    EditorFailed { reason: String },

    #[error(
        "variable {name:?}: command substitution failed (exit {status})\n  command: {command}\n  stderr: {stderr}"
    )]
    VarCommandFailed {
        name: String,
        command: String,
        status: i32,
        stderr: String,
    },

    #[error("variable {name:?}: unclosed $( in value")]
    VarCommandUnclosed { name: String },

    #[error(
        "clampdown not found — install it from https://github.com/89luca89/clampdown or disable sandbox with --no-sandbox"
    )]
    ClampdownNotFound,

    #[error("{0}")]
    Io(#[from] std::io::Error),
}

fn format_task_failed(
    task: &str,
    code: &i32,
    attempts: u32,
    command: &Option<String>,
    stderr_tail: &Option<String>,
) -> String {
    let mut msg = if attempts > 1 {
        format!("task {task:?} failed with exit code {code} after {attempts} attempts")
    } else {
        format!("task {task:?} failed with exit code {code}")
    };
    if let Some(cmd) = command {
        msg.push_str(&format!("\n  command: {cmd}"));
    }
    if let Some(stderr) = stderr_tail
        && !stderr.is_empty()
    {
        msg.push_str(&format!(
            "\n  stderr:\n    {}",
            stderr.replace('\n', "\n    ")
        ));
    }
    msg
}

fn format_task_signaled(
    task: &str,
    attempts: u32,
    command: &Option<String>,
    stderr_tail: &Option<String>,
) -> String {
    let mut msg = if attempts > 1 {
        format!("task {task:?} was terminated by a signal after {attempts} attempts")
    } else {
        format!("task {task:?} was terminated by a signal")
    };
    if let Some(cmd) = command {
        msg.push_str(&format!("\n  command: {cmd}"));
    }
    if let Some(stderr) = stderr_tail
        && !stderr.is_empty()
    {
        msg.push_str(&format!(
            "\n  stderr:\n    {}",
            stderr.replace('\n', "\n    ")
        ));
    }
    msg
}

fn format_task_timeout(
    task: &str,
    timeout_secs: u64,
    attempts: u32,
    command: &Option<String>,
    stderr_tail: &Option<String>,
) -> String {
    let mut msg = if attempts > 1 {
        format!("task {task:?} timed out after {timeout_secs}s on each of {attempts} attempts")
    } else {
        format!("task {task:?} timed out after {timeout_secs}s")
    };
    if let Some(cmd) = command {
        msg.push_str(&format!("\n  command: {cmd}"));
    }
    if let Some(stderr) = stderr_tail
        && !stderr.is_empty()
    {
        msg.push_str(&format!(
            "\n  stderr:\n    {}",
            stderr.replace('\n', "\n    ")
        ));
    }
    msg
}

fn format_task_idle_killed(
    task: &str,
    idle_secs: u64,
    idle_kill_secs: u64,
    attempts: u32,
    command: &Option<String>,
    stderr_tail: &Option<String>,
) -> String {
    let mut msg = if attempts > 1 {
        format!(
            "task {task:?} killed after {idle_secs}s of silence (idle limit {idle_kill_secs}s) on each of {attempts} attempts"
        )
    } else {
        format!("task {task:?} killed after {idle_secs}s of silence (idle limit {idle_kill_secs}s)")
    };
    if let Some(cmd) = command {
        msg.push_str(&format!("\n  command: {cmd}"));
    }
    if let Some(stderr) = stderr_tail
        && !stderr.is_empty()
    {
        msg.push_str(&format!(
            "\n  stderr:\n    {}",
            stderr.replace('\n', "\n    ")
        ));
    }
    msg
}
