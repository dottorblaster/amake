use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn amake() -> Command {
    Command::cargo_bin("amake").unwrap()
}

fn setup_amakefile(dir: &TempDir, content: &str) {
    fs::write(dir.path().join("Amakefile"), content).unwrap();
}

// ── No subcommand ──

#[test]
fn no_subcommand_shows_usage() {
    amake()
        .assert()
        .failure()
        .stderr(predicate::str::contains("Usage"));
}

// ── Help ──

#[test]
fn help_flag() {
    amake()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("A task runner for AI CLI tools"));
}

// ── Adapters subcommand ──

#[test]
fn adapters_lists_builtins() {
    amake().arg("adapters").assert().success().stdout(
        predicate::str::contains("claude-code")
            .and(predicate::str::contains("aider"))
            .and(predicate::str::contains("copilot"))
            .and(predicate::str::contains("pi")),
    );
}

// ── List subcommand ──

#[test]
fn list_no_amakefile_errors() {
    let dir = TempDir::new().unwrap();
    amake()
        .arg("list")
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("Amakefile not found"));
}

#[test]
fn list_shows_tasks() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.hello]
prompt = "Say hello"

[tasks.build]
prompt = "Build the project"
"#,
    );

    amake()
        .args(["list", "-f", dir.path().join("Amakefile").to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("hello").and(predicate::str::contains("build")));
}

#[test]
fn list_empty_amakefile() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(&dir, "");

    amake()
        .args(["list", "-f", dir.path().join("Amakefile").to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("No tasks defined."));
}

// ── Run subcommand ──

#[test]
fn run_no_amakefile_errors() {
    let dir = TempDir::new().unwrap();
    amake()
        .args(["run", "hello"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("Amakefile not found"));
}

#[test]
fn run_unknown_task_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.hello]
prompt = "Hi"
tool = "echo"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "nonexistent",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown task"));
}

#[test]
fn run_no_tool_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.hello]
prompt = "Hi"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "hello",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no tool specified"));
}

#[test]
fn run_missing_task_arg_errors() {
    amake().args(["run"]).assert().failure();
}

#[test]
fn run_dry_run_prints_command() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.greet]
prompt = "Hello world"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("[greet]")
                .and(predicate::str::contains("echo"))
                .and(predicate::str::contains("Hello world")),
        );
}

#[test]
fn run_dry_run_with_vars() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.greet]
prompt = "Hello {{vars.name}}"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--var",
            "name=World",
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello World"));
}

#[test]
fn run_dry_run_missing_var_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.greet]
prompt = "Hello {{vars.name}}"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unresolved variable"));
}

#[test]
fn run_dry_run_dependency_order() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.first]
prompt = "Step 1"

[tasks.second]
prompt = "Step 2"
depends = ["first"]
"#,
    );

    let output = amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "second",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let stdout = String::from_utf8(output).unwrap();
    let first_pos = stdout.find("[first]").expect("first task present");
    let second_pos = stdout.find("[second]").expect("second task present");
    assert!(
        first_pos < second_pos,
        "first should appear before second in dry-run output"
    );
}

#[test]
fn run_dry_run_cycle_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.a]
prompt = "A"
depends = ["b"]

[tasks.b]
prompt = "B"
depends = ["a"]
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "a",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cycle"));
}

#[test]
fn run_executes_echo_tool() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.greet]
tool = "echo"
prompt = "hello from amake"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("hello from amake"));
}

#[test]
fn run_task_failure_exits_nonzero() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.fail]
tool = "false"
prompt = ""
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "fail",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("failed"));
}

#[test]
fn run_keep_going_continues_after_failure() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.fail]
tool = "false"
prompt = ""

[tasks.ok]
tool = "echo"
prompt = "still running"
"#,
    );

    amake()
        .args([
            "run",
            "-k",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "fail",
            "ok",
        ])
        .assert()
        .failure()
        .stdout(predicate::str::contains("still running"))
        .stderr(predicate::str::contains("failed"));
}

// ── Config parsing errors ──

#[test]
fn invalid_toml_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(&dir, "this is not valid toml [[[");

    amake()
        .args(["list", "-f", dir.path().join("Amakefile").to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("failed to parse"));
}

#[test]
fn run_bad_var_format_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "hi"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--var",
            "no-equals-sign",
            "t",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("KEY=VALUE"));
}

// ── File discovery ──

#[test]
fn discovers_amake_toml() {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("amake.toml"),
        r#"
[tasks.hello]
tool = "echo"
prompt = "found it"
"#,
    )
    .unwrap();

    amake()
        .args(["list"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("hello"));
}

#[test]
fn file_flag_overrides_discovery() {
    let dir = TempDir::new().unwrap();
    // Put an Amakefile in the dir (would be found by discovery)
    setup_amakefile(
        &dir,
        r#"
[tasks.discovered]
tool = "echo"
prompt = "wrong"
"#,
    );

    // Put a custom config elsewhere
    let custom = dir.path().join("custom.toml");
    fs::write(
        &custom,
        r#"
[tasks.custom]
tool = "echo"
prompt = "right"
"#,
    )
    .unwrap();

    amake()
        .args(["list", "-f", custom.to_str().unwrap()])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(
            predicate::str::contains("custom").and(predicate::str::contains("discovered").not()),
        );
}

// ── Sandbox flags ──

#[test]
fn sandbox_flag_without_clampdown_errors() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "hi"
"#,
    );

    // Only fails if clampdown is not installed, which is the expected CI case
    let result = amake()
        .args([
            "run",
            "--sandbox",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "t",
        ])
        .assert();

    // If clampdown happens to be installed, the task succeeds; otherwise it errors
    let output = result.get_output();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("clampdown not found"),
            "expected clampdown-not-found error, got: {stderr}"
        );
    }
}

#[test]
fn run_env_variable_interpolation() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.greet]
tool = "echo"
prompt = "Hello {{env.AMAKE_TEST_NAME}}"
"#,
    );

    amake()
        .env("AMAKE_TEST_NAME", "TestUser")
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello TestUser"));
}

#[test]
fn run_amakefile_var_interpolation() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[vars]
who = "world"

[tasks.greet]
tool = "echo"
prompt = "Hello {{vars.who}}"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello world"));
}

#[test]
fn run_amakefile_var_command_substitution() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[vars]
who = "$(echo alice)"

[tasks.greet]
tool = "echo"
prompt = "Hello {{vars.who}}"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello alice"));
}

#[test]
fn run_cli_var_overrides_amakefile_var() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[vars]
who = "world"

[tasks.greet]
tool = "echo"
prompt = "Hello {{vars.who}}"
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--var",
            "who=bob",
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello bob"));
}

// ── Editor variable (--edit-var) ──

/// Helper: create a fake editor script that writes known content to the file it receives.
fn create_fake_editor(dir: &TempDir, content: &str) -> std::path::PathBuf {
    let script = dir.path().join("fake-editor.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ncat > \"$1\" <<'AMAKE_EOF'\n{content}\nAMAKE_EOF\n"),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[test]
fn edit_var_populates_variable() {
    let dir = TempDir::new().unwrap();
    let editor = create_fake_editor(&dir, "world from editor");
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.greet]
prompt = "Hello {{vars.name}}"
"#,
    );

    amake()
        .env("EDITOR", editor.to_str().unwrap())
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--edit-var",
            "name",
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Hello world from editor"));
}

#[test]
fn edit_var_strips_comment_lines() {
    let dir = TempDir::new().unwrap();
    // Editor that preserves the comment header and appends content
    let script = dir.path().join("fake-editor.sh");
    fs::write(
        &script,
        "#!/bin/sh\necho '# this is a comment' >> \"$1\"\necho 'actual value' >> \"$1\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.t]
prompt = "[{{vars.x}}]"
"#,
    );

    amake()
        .env("EDITOR", script.to_str().unwrap())
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--edit-var",
            "x",
            "t",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("[actual value]"));
}

#[test]
fn edit_var_dry_run() {
    let dir = TempDir::new().unwrap();
    let editor = create_fake_editor(&dir, "edited content");
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.t]
prompt = "got: {{vars.msg}}"
"#,
    );

    amake()
        .env("EDITOR", editor.to_str().unwrap())
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--edit-var",
            "msg",
            "t",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("got: edited content"));
}

#[test]
fn edit_var_overrides_inline_var() {
    let dir = TempDir::new().unwrap();
    let editor = create_fake_editor(&dir, "from editor");
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.t]
prompt = "{{vars.x}}"
"#,
    );

    // --var first, then --edit-var should override
    amake()
        .env("EDITOR", editor.to_str().unwrap())
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--var",
            "x=from cli",
            "--edit-var",
            "x",
            "t",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("from editor"));
}

#[test]
fn edit_var_editor_failure_errors() {
    let dir = TempDir::new().unwrap();
    let script = dir.path().join("bad-editor.sh");
    fs::write(&script, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "{{vars.x}}"
"#,
    );

    amake()
        .env("EDITOR", script.to_str().unwrap())
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--edit-var",
            "x",
            "t",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("editor"));
}

#[test]
fn edit_var_multiline_content() {
    let dir = TempDir::new().unwrap();
    let editor = create_fake_editor(&dir, "line one\nline two\nline three");
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "echo"

[tasks.t]
prompt = "{{vars.body}}"
"#,
    );

    amake()
        .env("EDITOR", editor.to_str().unwrap())
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "--edit-var",
            "body",
            "t",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("line one")
                .and(predicate::str::contains("line two"))
                .and(predicate::str::contains("line three")),
        );
}

// ── Timeout / retry ──

#[test]
fn task_timeout_kills_runaway_child() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.slow]
tool = "sleep"
prompt = "10"
timeout = 1
"#,
    );

    let start = std::time::Instant::now();
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "slow",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("timed out"));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "timeout should fire well before the 10s sleep completes"
    );
}

#[test]
fn task_retry_eventually_succeeds() {
    let dir = TempDir::new().unwrap();
    let marker = dir.path().join("marker");
    let script = format!(
        "test -f {marker} || (touch {marker}; exit 1)",
        marker = marker.display()
    );
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.flaky]
tool = "sh"
prompt = ""
extra_args = ["-c", {script:?}]

[tasks.flaky.retry]
attempts = 2
initial_delay = 1
"#,
        ),
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "flaky",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("retrying"));
}

#[test]
fn retry_exhausted_reports_attempt_count() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.always-fails]
tool = "false"
prompt = ""

[tasks.always-fails.retry]
attempts = 2
initial_delay = 1
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "always-fails",
        ])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("after 2 attempts").and(predicate::str::contains("retrying")),
        );
}

#[test]
fn timeout_with_on_timeout_false_does_not_retry() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.slow]
tool = "sleep"
prompt = "10"
timeout = 1

[tasks.slow.retry]
attempts = 3
on_timeout = false
"#,
    );

    let start = std::time::Instant::now();
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "slow",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("timed out"));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "should not retry on timeout (would take 1s + backoff each time)"
    );
}

#[test]
fn dry_run_annotates_timeout_and_retry() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "hi"
timeout = 60

[tasks.t.retry]
attempts = 3
backoff = "exponential"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "t",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("timeout 60s").and(predicate::str::contains("retry 3x")));
}

#[test]
fn rejects_zero_attempts() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "hi"

[tasks.t.retry]
attempts = 0
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "t",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid retry config"));
}

// ── Stall detection / idle thresholds / closed stdin ──

#[test]
fn idle_kill_terminates_stalled_task() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.stalled]
tool = "sh"
prompt = ""
extra_args = ["-c", "echo hi; sleep 60"]
idle_kill = 2
"#,
    );

    let start = std::time::Instant::now();
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "stalled",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("killed after").and(predicate::str::contains("silence")));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(8),
        "idle_kill should fire well before the 60s sleep completes"
    );
}

#[test]
fn idle_warn_only_emits_warning_but_succeeds() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.slowish]
tool = "sh"
prompt = ""
extra_args = ["-c", "echo hi; sleep 3"]
idle_warn = 1
"#,
    );

    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "slowish",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("idle for"));
}

#[test]
fn closed_stdin_makes_cat_exit_immediately() {
    // `cat` with no args reads from stdin. With Stdio::null, the read sees EOF
    // and the process exits cleanly. Without it, this test would hang forever.
    // `sh -c cat ""` invokes cat with no args ($0 set to "" but argv empty).
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.cat]
tool = "sh"
prompt = ""
extra_args = ["-c", "cat"]
"#,
    );

    let start = std::time::Instant::now();
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "cat",
        ])
        .assert()
        .success();
    assert!(
        start.elapsed() < std::time::Duration::from_secs(2),
        "closed stdin should make cat exit immediately on EOF"
    );
}

#[test]
fn no_spinner_when_stderr_is_piped() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.t]
tool = "echo"
prompt = "hi"
"#,
    );

    // assert_cmd captures stderr non-TTY; spinner braille glyphs must not appear.
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "t",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("⠋").not());
}

#[test]
fn idle_kill_triggers_retry_when_on_timeout_true() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.stalled]
tool = "sh"
prompt = ""
extra_args = ["-c", "echo hi; sleep 30"]
idle_kill = 1

[tasks.stalled.retry]
attempts = 2
initial_delay = 1
on_timeout = true
"#,
    );

    let start = std::time::Instant::now();
    amake()
        .args([
            "run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "stalled",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("retrying").and(predicate::str::contains("went idle")));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "two attempts of ~1s idle-kill plus 1s backoff should fit well under 10s"
    );
}

// ── Model flag ──

#[test]
fn dry_run_emits_model_flag() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.greet]
tool = "claude-code"
prompt = "Hello"
model = "sonnet"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("[greet]")
                .and(predicate::str::contains("claude"))
                .and(predicate::str::contains("--model"))
                .and(predicate::str::contains("sonnet")),
        );
}

#[test]
fn dry_run_inherits_default_model() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "claude-code"
model = "opus"

[tasks.greet]
prompt = "Hello"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("--model").and(predicate::str::contains("opus")));
}

#[test]
fn dry_run_task_model_overrides_default() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[defaults]
tool = "claude-code"
model = "opus"

[tasks.greet]
prompt = "Hello"
model = "sonnet"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("sonnet").and(predicate::str::contains("opus").not()));
}

#[test]
fn extra_args_model_overrides_config_model() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.greet]
tool = "claude-code"
prompt = "Hello"
model = "sonnet"
extra_args = ["--model", "opus"]
"#,
    );

    let output = amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let stdout = String::from_utf8(output).unwrap();
    // The extra_args --model should appear later in the rendered command
    // and therefore "win" against the config's --model.
    let sonnet_pos = stdout
        .find("sonnet")
        .expect("expected 'sonnet' to appear in dry-run output");
    let opus_pos = stdout
        .rfind("opus")
        .expect("expected 'opus' to appear in dry-run output");
    let last_model_pos = stdout
        .rfind("--model")
        .expect("expected '--model' to appear");
    // The last --model must be the extra_args one carrying "opus".
    let after_last = &stdout[last_model_pos..];
    assert!(
        after_last.contains("opus"),
        "expected last --model to carry 'opus', got tail: {after_last:?}"
    );
    // 'sonnet' must appear before 'opus' in the rendered command.
    assert!(
        sonnet_pos < opus_pos,
        "expected 'sonnet' to appear before 'opus', got:\n{stdout}"
    );
}

#[test]
fn dry_run_no_model_when_unset() {
    let dir = TempDir::new().unwrap();
    setup_amakefile(
        &dir,
        r#"
[tasks.greet]
tool = "claude-code"
prompt = "Hello"
"#,
    );

    amake()
        .args([
            "run",
            "--dry-run",
            "-f",
            dir.path().join("Amakefile").to_str().unwrap(),
            "greet",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("--model").not());
}

// ── Task cache ──

fn create_fake_tool(
    dir: &TempDir,
    name: &str,
    counter: &Path,
    output: &str,
    exit_code: i32,
) -> PathBuf {
    let script = dir.path().join(name);
    fs::write(
        &script,
        format!(
            "#!/bin/sh\necho run >> '{}'\necho '{}'\nexit {exit_code}\n",
            counter.display(),
            output
        ),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    script
}

fn count_lines(path: &Path) -> usize {
    fs::read_to_string(path)
        .map(|s| s.lines().count())
        .unwrap_or(0)
}

fn run_amake(amakefile: &Path, extra: &[&str], task: &str) -> assert_cmd::assert::Assert {
    let mut cmd = amake();
    cmd.arg("run");
    cmd.args(extra);
    cmd.current_dir(amakefile.parent().unwrap());
    cmd.arg("-f").arg(amakefile);
    cmd.arg(task);
    cmd.assert()
}

#[test]
fn cache_skips_unchanged_task() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "done-from-tool", 0);
    fs::write(dir.path().join("input.txt"), "one").unwrap();
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
files = ["input.txt"]
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached")
        .success()
        .stdout(predicate::str::contains("done-from-tool"));
    assert_eq!(count_lines(&counter), 1);

    run_amake(&amakefile, &[], "cached")
        .success()
        .stderr(predicate::str::contains("skipping task"));
    assert_eq!(count_lines(&counter), 1);
}

#[test]
fn cache_reruns_when_file_content_changes() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    let input = dir.path().join("input.txt");
    fs::write(&input, "one").unwrap();
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
files = ["input.txt"]
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached").success();
    assert_eq!(count_lines(&counter), 1);

    fs::write(&input, "two").unwrap();
    run_amake(&amakefile, &[], "cached")
        .success()
        .stderr(predicate::str::contains("skipping task").not());
    assert_eq!(count_lines(&counter), 2);
}

#[test]
fn cache_reruns_when_var_changes_prompt() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "hello {{{{vars.who}}}}"
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &["--var", "who=alice"], "cached").success();
    assert_eq!(count_lines(&counter), 1);

    run_amake(&amakefile, &["--var", "who=bob"], "cached").success();
    assert_eq!(count_lines(&counter), 2);

    run_amake(&amakefile, &["--var", "who=bob"], "cached")
        .success()
        .stderr(predicate::str::contains("skipping task"));
    assert_eq!(count_lines(&counter), 2);
}

#[test]
fn failed_task_is_not_cached() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 1);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached").failure();
    assert_eq!(count_lines(&counter), 1);

    create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    run_amake(&amakefile, &[], "cached").success();
    assert_eq!(count_lines(&counter), 2);
}

#[test]
fn cached_capture_output_feeds_dependents() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "producer.sh", &counter, "stored-value", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[defaults]
tool = "echo"

[tasks.producer]
tool = {tool:?}
prompt = "produce"
capture = true
cache = true

[tasks.consumer]
prompt = "got: {{{{tasks.producer.stdout}}}}"
depends = ["producer"]
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "consumer")
        .success()
        .stdout(predicate::str::contains("got: stored-value"));
    assert_eq!(count_lines(&counter), 1);

    run_amake(&amakefile, &[], "consumer")
        .success()
        .stdout(predicate::str::contains("got: stored-value"))
        .stderr(predicate::str::contains("skipping task producer"));
    assert_eq!(count_lines(&counter), 1);
}

#[test]
fn task_without_cache_always_runs() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.uncached]
tool = {tool:?}
prompt = "do it"
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "uncached").success();
    run_amake(&amakefile, &[], "uncached")
        .success()
        .stderr(predicate::str::contains("skipping task").not());
    assert_eq!(count_lines(&counter), 2);
}

#[test]
fn force_flag_reruns_and_refreshes_cache() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached").success();
    assert_eq!(count_lines(&counter), 1);

    run_amake(&amakefile, &["-B"], "cached").success();
    assert_eq!(count_lines(&counter), 2);

    run_amake(&amakefile, &[], "cached")
        .success()
        .stderr(predicate::str::contains("skipping task"));
    assert_eq!(count_lines(&counter), 2);
}

#[test]
fn cache_missing_files_entry_errors() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
files = ["missing.txt"]
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached")
        .failure()
        .stderr(predicate::str::contains("does not exist"));
    assert_eq!(count_lines(&counter), 0);
}

#[test]
fn dry_run_annotates_cached_task() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
cache = true
"#
        ),
    );
    let amakefile = dir.path().join("Amakefile");

    run_amake(&amakefile, &[], "cached").success();
    run_amake(&amakefile, &["--dry-run"], "cached")
        .success()
        .stdout(predicate::str::contains("cached, would skip"));
    assert_eq!(count_lines(&counter), 1);
}

#[test]
fn cache_resolves_files_relative_to_cwd_not_amakefile() {
    let dir = TempDir::new().unwrap();
    let counter = dir.path().join("counter");
    let tool = create_fake_tool(&dir, "fake-tool.sh", &counter, "ok", 0);
    setup_amakefile(
        &dir,
        &format!(
            r#"
[tasks.cached]
tool = {tool:?}
prompt = "do it"
files = ["input.txt"]
cache = true
"#
        ),
    );
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("input.txt"), "one").unwrap();

    for _ in 0..2 {
        amake()
            .current_dir(&sub)
            .args([
                "run",
                "-f",
                dir.path().join("Amakefile").to_str().unwrap(),
                "cached",
            ])
            .assert()
            .success();
    }
    assert_eq!(count_lines(&counter), 1);
    assert!(dir.path().join(".amake/cache/cached.toml").is_file());
}
