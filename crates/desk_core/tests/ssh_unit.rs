//! Cases CASE-SSH-01 to 09 of `docs/test-cases-ssh.md`: arguments, endpoints and the error words. No process is started.

use desk_core::ssh::*;
use desk_model::ErrorCode;
use std::path::{Path, PathBuf};

fn golden(name: &str) -> (String, Option<i32>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/golden/ssh")
        .join(format!("{name}.txt"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let (body, last) = text.trim_end().rsplit_once('\n').expect("an exit line");
    let code = last.strip_prefix("exit ").expect("exit N").parse().unwrap();
    (body.to_string(), Some(code))
}

fn options_with_dir(dir: &str) -> SshOptions {
    SshOptions {
        control_dir: Some(PathBuf::from(dir)),
        ..SshOptions::default()
    }
}

#[test]
fn case_ssh_01_arguments_use_batch_mode_and_control_master() {
    let endpoint = SshEndpoint::parse("dev@box.example:2222").unwrap();
    let args = build_args(&endpoint, &options_with_dir("/tmp/cdesk"));
    assert_eq!(
        args,
        [
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "ControlMaster=auto",
            "-o",
            "ControlPath=/tmp/cdesk/cm-%C",
            "-o",
            "ControlPersist=60",
            "-p",
            "2222",
            "dev@box.example",
            "docker",
            "system",
            "dial-stdio"
        ]
    );
}

#[test]
fn case_ssh_02_custom_socket_and_netcat_fallback() {
    let endpoint = SshEndpoint::parse("box")
        .unwrap()
        .with_socket("/run/user/1000/docker.sock");
    let args = build_args(&endpoint, &SshOptions::default());
    assert_eq!(
        &args[args.len() - 5..],
        [
            "docker",
            "--host",
            "unix:///run/user/1000/docker.sock",
            "system",
            "dial-stdio"
        ]
    );
    let nc = SshOptions {
        remote: RemoteCommand::NetcatSocket,
        ..SshOptions::default()
    };
    let args = build_args(&endpoint, &nc);
    assert_eq!(
        &args[args.len() - 4..],
        ["box", "nc", "-U", "/run/user/1000/docker.sock"]
    );
    let default_socket = build_args(&SshEndpoint::parse("box").unwrap(), &nc);
    assert_eq!(default_socket.last().unwrap(), "/var/run/docker.sock");
}

#[test]
fn case_ssh_03_endpoints_parse() {
    let e = SshEndpoint::parse("prod").unwrap();
    assert_eq!(
        (e.destination.as_str(), e.port, e.socket.clone()),
        ("prod", None, None)
    );
    let e = SshEndpoint::parse("user@host:22").unwrap();
    assert_eq!((e.destination.as_str(), e.port), ("user@host", Some(22)));
    assert_eq!(e.host(), "host");
    let e = SshEndpoint::parse("ssh://u@h:2200/run/docker.sock").unwrap();
    assert_eq!(
        (e.destination.as_str(), e.port, e.socket.as_deref()),
        ("u@h", Some(2200), Some("/run/docker.sock"))
    );
    assert_eq!(e.describe(), "ssh://u@h:2200/run/docker.sock");
    let e = SshEndpoint::parse("[::1]:2222").unwrap();
    assert_eq!((e.destination.as_str(), e.port), ("::1", Some(2222)));
    let e = SshEndpoint::parse("::1").unwrap();
    assert_eq!((e.destination.as_str(), e.port), ("::1", None));
}

#[test]
fn case_ssh_04_bad_endpoints_are_refused() {
    for bad in [
        "-oProxyCommand=x",
        "a b",
        "",
        "  ",
        "host:0",
        "host:99999",
        "user@",
        "ssh://",
        "host:x",
    ] {
        let error = SshEndpoint::parse(bad).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{bad:?}");
        assert!(error.recovery.is_some());
    }
}

#[test]
fn case_ssh_05_deep_control_dir_turns_multiplexing_off() {
    let endpoint = SshEndpoint::parse("box").unwrap();
    let deep = format!(
        "/Users/someone/Library/Application Support/{}",
        "x".repeat(60)
    );
    for options in [options_with_dir(&deep), SshOptions::default()] {
        let args = build_args(&endpoint, &options);
        assert!(!args
            .iter()
            .any(|a| a.contains("ControlMaster") || a.contains("ControlPath")));
        assert!(args.contains(&"BatchMode=yes".to_string()));
    }
    // A path with a space is not safe in the option either.
    assert!(control_path(Path::new("/a b")).is_none());
    assert!(control_path(Path::new("/tmp/cdesk")).is_some());
}

#[test]
fn case_ssh_06_never_accepts_a_host_key_for_the_person() {
    for text in ["h", "u@h:22", "ssh://u@h/run/docker.sock"] {
        let endpoint = SshEndpoint::parse(text).unwrap();
        for options in [SshOptions::default(), options_with_dir("/tmp/cdesk")] {
            let args = build_args(&endpoint, &options);
            assert!(args.contains(&"BatchMode=yes".to_string()));
            assert!(!args
                .iter()
                .any(|a| a.contains("StrictHostKeyChecking") || a.contains("UserKnownHostsFile")));
        }
    }
}

#[test]
fn case_ssh_07_terminal_command_for_the_host_key() {
    assert_eq!(
        terminal_command(&SshEndpoint::parse("user@host").unwrap()),
        "ssh user@host"
    );
    assert_eq!(
        terminal_command(&SshEndpoint::parse("user@host:2222").unwrap()),
        "ssh -p 2222 user@host"
    );
}

fn code_of(name: &str) -> (ErrorCode, String) {
    let (text, exit) = golden(name);
    let error = classify(&SshEndpoint::parse("dev@box").unwrap(), &text, exit);
    assert!(
        !error.message.is_empty() && !error.message.ends_with('.'),
        "{name}: {}",
        error.message
    );
    (
        error.code,
        format!("{} | {}", error.message, error.recovery.unwrap_or_default()),
    )
}

#[test]
fn case_ssh_08_real_ssh_errors_map_to_codes() {
    let (code, words) = code_of("unknown-hostkey");
    assert_eq!(code, ErrorCode::HostKeyUnknown);
    assert!(
        words.contains("ssh dev@box") && words.contains("accept the host key yourself"),
        "{words}"
    );
    assert_eq!(code_of("auth-failed").0, ErrorCode::AuthFailed);
    assert_eq!(code_of("refused").0, ErrorCode::HostUnreachable);
    assert_eq!(code_of("resolve").0, ErrorCode::HostUnreachable);
    assert_eq!(code_of("timeout").0, ErrorCode::Timeout);
    assert_eq!(code_of("docker-missing-zsh").0, ErrorCode::DockerMissing);
    // The message names the cause in ssh's words.
    assert!(code_of("refused").1.contains("Connection refused"));
}

#[test]
fn case_ssh_09_other_errors_map_to_codes() {
    assert_eq!(code_of("changed-key").0, ErrorCode::HostKeyUnknown);
    assert!(code_of("changed-key").1.contains("changed"));
    assert_eq!(code_of("docker-missing-bash").0, ErrorCode::DockerMissing);
    assert_eq!(code_of("docker-missing-sh").0, ErrorCode::DockerMissing);
    assert_eq!(
        code_of("docker-permission-denied").0,
        ErrorCode::PermissionDenied
    );
    assert_eq!(
        code_of("docker-daemon-down").0,
        ErrorCode::DockerUnreachable
    );
    assert_eq!(code_of("closed-by-host").0, ErrorCode::HostUnreachable);
    // Unknown words keep ssh's own line; nothing at all is a closed connection.
    let endpoint = SshEndpoint::parse("box").unwrap();
    let odd = classify(&endpoint, "ssh: something new happened\n", Some(255));
    assert_eq!(odd.code, ErrorCode::CommandFailed);
    assert!(odd.message.contains("something new happened"));
    assert_eq!(
        classify(&endpoint, "", Some(255)).code,
        ErrorCode::HostUnreachable
    );
}
