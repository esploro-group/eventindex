//! `eventindex-api` start-up checks: authentication modes, the loopback-only
//! rule without authentication, and CORS origins.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

fn server() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_eventindex-api"));
    for var in [
        "API_HOST",
        "API_PORT",
        "EVENTINDEX_EVENTS",
        "EVENTINDEX_API_AUTH",
        "EVENTINDEX_API_TOKEN",
        "EVENTINDEX_API_TOKEN_FILE",
        "EVENTINDEX_API_CORS_ORIGINS",
        "EVENTINDEX_API_INSECURE_ALLOW_NO_AUTH",
    ] {
        cmd.env_remove(var);
    }
    cmd.env("NO_COLOR", "1").env("RUST_LOG", "info");
    cmd
}

/// Run a command that is expected to exit on its own, killing it if it starts
/// serving instead.
fn run_to_exit(mut cmd: Command) -> Output {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    panic!(
        "eventindex-api kept running: {:?}",
        child.wait_with_output()
    );
}

fn refused(cmd: Command) -> String {
    let out = run_to_exit(cmd);
    assert!(!out.status.success(), "{out:?}");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains(KEY), "the key was printed: {all}");
    all
}

#[test]
fn a_non_loopback_bind_without_auth_is_refused() {
    for host in ["0.0.0.0", "::"] {
        let mut cmd = server();
        cmd.args(["--host", host, "--port", "0"]);
        let err = refused(cmd);
        assert!(err.contains("refusing to serve"), "{err}");
        assert!(err.contains("--insecure-allow-no-auth"), "{err}");
    }

    // Demo tokens are public, so they do not count as authentication.
    let mut cmd = server();
    cmd.args(["--host", "0.0.0.0", "--port", "0", "--auth", "demo"]);
    assert!(refused(cmd).contains("refusing to serve"));
}

#[test]
fn static_token_mode_needs_a_key() {
    let mut cmd = server();
    cmd.args(["--port", "0", "--auth", "static-token"]);
    assert!(refused(cmd).contains("needs EVENTINDEX_API_TOKEN or --token-file"));

    let mut cmd = server();
    cmd.args(["--port", "0"])
        .env("EVENTINDEX_API_TOKEN", "short");
    assert!(refused(cmd).contains("at least 32 characters"));

    let mut cmd = server();
    cmd.args(["--port", "0", "--token-file", "/nonexistent/tokens.toml"]);
    assert!(refused(cmd).contains("cannot read token file"));
}

#[test]
fn auth_none_with_a_key_set_is_an_error() {
    let mut cmd = server();
    cmd.args(["--port", "0", "--auth", "none"])
        .env("EVENTINDEX_API_TOKEN", KEY);
    assert!(refused(cmd).contains("ignores EVENTINDEX_API_TOKEN"));
}

#[test]
fn a_wildcard_cors_origin_is_refused() {
    let mut cmd = server();
    cmd.args(["--port", "0", "--cors-origin", "*"]);
    assert!(refused(cmd).contains("`*` is not allowed"));

    let mut cmd = server();
    cmd.args(["--port", "0"])
        .env("EVENTINDEX_API_CORS_ORIGINS", "https://a.example,*");
    assert!(refused(cmd).contains("`*` is not allowed"));
}

struct Running(Child, String);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(mut cmd: Command) -> Running {
    let child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Killed and reaped on drop, including when this function panics.
    let mut running = Running(child, String::new());
    let stdout = BufReader::new(running.0.stdout.take().unwrap());
    let mut log = String::new();
    for line in stdout.lines() {
        let line = line.unwrap();
        log.push_str(&line);
        log.push('\n');
        if let Some(rest) = line.split("listening on ").nth(1) {
            assert!(!log.contains(KEY), "the key was logged: {log}");
            running.1 = rest.trim().to_string();
            return running;
        }
    }
    panic!("eventindex-api exited: {log}");
}

#[tokio::test]
async fn the_env_token_is_required_on_every_route_but_health() {
    let mut cmd = server();
    cmd.args(["--port", "0"]).env("EVENTINDEX_API_TOKEN", KEY);
    let server = start(cmd);
    let base = &server.1;
    let client = reqwest::Client::new();

    let r = client.get(format!("{base}/health")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let summary = format!("{base}/api/v1/portfolio/HEDGE-PHARMA-001/summary");
    let r = client.get(&summary).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let r = client.get(&summary).bearer_auth(KEY).send().await.unwrap();
    assert_eq!(r.status(), 200);
}

#[tokio::test]
async fn the_insecure_flag_allows_an_unauthenticated_network_bind() {
    let mut cmd = server();
    cmd.args([
        "--host",
        "0.0.0.0",
        "--port",
        "0",
        "--insecure-allow-no-auth",
    ]);
    let server = start(cmd);
    let port = server.1.rsplit(':').next().unwrap();
    let r = reqwest::get(format!("http://127.0.0.1:{port}/api/v1/hedgers"))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}
