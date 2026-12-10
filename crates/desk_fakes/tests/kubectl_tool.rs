// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-kubectl` as a program: the Rust port of the Swift fake answers as the Swift one did (cases case_fkk_*).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("fkk-{}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("config"),
        "apiVersion: v1\nkind: Config\ncurrent-context: colima\ncontexts:\n- context:\n    cluster: c\n    user: u\n  name: colima\n- context:\n    cluster: c\n    user: u\n  name: eks-staging\n",
    )
    .unwrap();
    path
}

fn kubectl(dir: &std::path::Path, scenario: &str, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_fake-kubectl"));
    c.args(args)
        .env_clear()
        .env("KUBECONFIG", dir.join("config"))
        .env("FAKE_KUBE_SCENARIO", scenario);
    c
}

fn run(dir: &std::path::Path, scenario: &str, args: &[&str]) -> (i32, String, String) {
    let out = kubectl(dir, scenario, args).output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn case_fkk_01_pods_of_the_world_as_a_table() {
    let d = dir("pods");
    let (code, out, _) = run(&d, "k8s-on", &["get", "pods", "-n", "default"]);
    assert_eq!(code, 0);
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("NAME"), "{out}");
    assert!(
        lines[0].contains("READY") && lines[0].contains("RESTARTS"),
        "{out}"
    );
    assert_eq!(lines.len(), 5, "{out}");
    assert!(out.contains("web-7d4b9c8f6d-2xkqj"), "{out}");
    let api = lines.iter().find(|l| l.starts_with("api-")).unwrap();
    assert!(
        api.contains("0/1") && api.contains("CrashLoopBackOff") && api.contains(" 4 "),
        "{api}"
    );
    let (_, all, _) = run(&d, "k8s-on", &["get", "pods", "-A"]);
    assert!(
        all.lines().next().unwrap().starts_with("NAMESPACE"),
        "{all}"
    );
    assert!(
        all.contains("helm-install-traefik") && all.contains("Completed"),
        "{all}"
    );
}

#[test]
fn case_fkk_02_json_names_and_the_empty_cluster() {
    let d = dir("json");
    let (_, out, _) = run(&d, "k8s-on", &["get", "pods", "-A", "-o", "json"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["kind"], "List");
    assert_eq!(v["items"].as_array().unwrap().len(), 10);
    let api = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["metadata"]["name"] == "api-5f6c7b8d9-lm3np")
        .unwrap();
    assert_eq!(
        api["status"]["containerStatuses"][0]["state"]["waiting"]["reason"],
        "CrashLoopBackOff"
    );
    assert_eq!(api["status"]["containerStatuses"][0]["restartCount"], 4);
    let (_, names, _) = run(
        &d,
        "k8s-on",
        &["get", "services", "-n", "kube-system", "-o", "name"],
    );
    assert_eq!(names, "service/kube-dns\nservice/traefik\n");
    let (_, ns, _) = run(&d, "k8s-on", &["get", "namespaces", "-o", "name"]);
    assert_eq!(ns, "namespace/default\nnamespace/kube-system\n");
    let (code, _, err) = run(&d, "empty", &["get", "pods"]);
    assert_eq!(code, 1);
    assert!(err.contains("127.0.0.1:6443 was refused"), "{err}");
    let (code, _, err) = run(&d, "error", &["get", "pods"]);
    assert_eq!(code, 1);
    assert!(err.contains("Unable to connect to the server"), "{err}");
}

#[test]
fn case_fkk_03_delete_a_pod_replaces_it() {
    let d = dir("delete");
    let (code, out, _) = run(
        &d,
        "k8s-on",
        &["delete", "pod", "web-7d4b9c8f6d-2xkqj", "-n", "default"],
    );
    assert_eq!(
        (code, out.as_str()),
        (0, "pod \"web-7d4b9c8f6d-2xkqj\" deleted\n")
    );
    let (_, pods, _) = run(
        &d,
        "k8s-on",
        &["get", "pods", "-n", "default", "-o", "name"],
    );
    assert!(!pods.contains("2xkqj"), "{pods}");
    assert_eq!(
        pods.lines()
            .filter(|l| l.starts_with("pod/web-7d4b9c8f6d-"))
            .count(),
        2,
        "{pods}"
    );
    let (code, _, err) = run(
        &d,
        "k8s-on",
        &["delete", "pod", "web-7d4b9c8f6d-2xkqj", "-n", "default"],
    );
    assert_eq!(code, 1);
    assert!(
        err.contains("(NotFound): pods \"web-7d4b9c8f6d-2xkqj\" not found"),
        "{err}"
    );
    // a StatefulSet's pod keeps its name
    run(&d, "k8s-on", &["delete", "pod", "redis-0", "-n", "default"]);
    let (_, pods, _) = run(
        &d,
        "k8s-on",
        &["get", "pods", "-n", "default", "-o", "name"],
    );
    assert!(pods.contains("pod/redis-0"), "{pods}");
    let (code, out, _) = run(&d, "k8s-on", &["delete", "service", "web", "-n", "default"]);
    assert_eq!((code, out.as_str()), (0, "service \"web\" deleted\n"));
    let (_, svcs, _) = run(&d, "k8s-on", &["get", "svc", "-n", "default", "-o", "name"]);
    assert!(!svcs.contains("service/web\n"), "{svcs}");
}

#[test]
fn case_fkk_04_logs_tail_previous_and_timestamps() {
    let d = dir("logs");
    let (_, out, _) = run(
        &d,
        "k8s-on",
        &[
            "logs",
            "web-7d4b9c8f6d-2xkqj",
            "-n",
            "default",
            "--tail",
            "3",
        ],
    );
    assert_eq!(out.lines().count(), 3, "{out}");
    assert!(out.contains("10:00:19"), "{out}");
    let (_, out, _) = run(
        &d,
        "k8s-on",
        &[
            "logs",
            "api-5f6c7b8d9-lm3np",
            "-n",
            "default",
            "--timestamps",
            "--tail=1",
        ],
    );
    let first = out.split(' ').next().unwrap();
    assert!(first.ends_with('Z') && first.contains('T'), "{out}");
    let (code, _, err) = run(
        &d,
        "k8s-on",
        &["logs", "web-7d4b9c8f6d-2xkqj", "-n", "default", "-p"],
    );
    assert_eq!(code, 1);
    assert!(err.contains("previous terminated container"), "{err}");
    let (code, _, err) = run(&d, "k8s-on", &["logs", "nope", "-n", "default"]);
    assert_eq!(code, 1);
    assert!(err.contains("pods \"nope\" not found"), "{err}");
}

#[test]
fn case_fkk_05_top_needs_the_metrics_switch() {
    let d = dir("top");
    let (code, _, err) = run(&d, "k8s-on", &["top", "pod", "redis-0", "-n", "default"]);
    assert_eq!(code, 1);
    assert!(err.contains("Metrics API not available"), "{err}");
    let out = kubectl(
        &d,
        "k8s-on",
        &["top", "pod", "redis-0", "-n", "default", "--no-headers"],
    )
    .env("FAKE_KUBECTL_METRICS", "1")
    .output()
    .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("redis-0"), "{text}");
    assert!(text.contains('m') && text.contains("Mi"), "{text}");
}

#[test]
fn case_fkk_06_config_and_the_real_kube_is_refused() {
    let d = dir("config");
    let (_, out, _) = run(&d, "k8s-on", &["config", "current-context"]);
    assert_eq!(out, "colima\n");
    let (_, out, _) = run(&d, "k8s-on", &["config", "get-contexts"]);
    assert!(
        out.starts_with("CURRENT") && out.contains("*         colima"),
        "{out}"
    );
    let (code, _, err) = run(&d, "k8s-on", &["get", "pods", "--context", "nope"]);
    assert_eq!(code, 1);
    assert!(err.contains("context \"nope\" does not exist"), "{err}");
    let out = Command::new(env!("CARGO_BIN_EXE_fake-kubectl"))
        .args(["get", "pods"])
        .env_clear()
        .env("FAKE_KUBE_SCENARIO", "k8s-on")
        .env("KUBECONFIG", "/Users/someone/.kube/config")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("refuses to use the real ~/.kube"));
    let out = Command::new(env!("CARGO_BIN_EXE_fake-kubectl"))
        .args(["get", "pods"])
        .env_clear()
        .env("FAKE_KUBE_SCENARIO", "k8s-on")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("localhost:8080 was refused"));
}

#[test]
fn case_fkk_07_a_connection_of_the_world_has_its_own_pods() {
    let d = dir("remote");
    let (_, out, _) = run(
        &d,
        "remote",
        &[
            "get",
            "pods",
            "--context",
            "eks-staging",
            "-A",
            "-o",
            "name",
        ],
    );
    assert!(
        out.contains("pod/worker-5b7c8d9f6-k2m4n") && out.contains("pod/aws-node-h8x2k"),
        "{out}"
    );
    let (_, ns, _) = run(
        &d,
        "remote",
        &["get", "ns", "--context", "eks-staging", "-o", "name"],
    );
    assert_eq!(
        ns,
        "namespace/default\nnamespace/kube-system\nnamespace/staging\n"
    );
}

#[test]
fn case_fkk_08_exec_echoes_and_ends_on_exit() {
    let d = dir("exec");
    let mut child = kubectl(
        &d,
        "k8s-on",
        &["exec", "-it", "redis-0", "-n", "default", "--", "sh"],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"hostname\necho hi\nls\nexit\n")
        .unwrap();
    let mut text = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(text, "/ # redis-0\n/ # hi\n/ # sh: ls: not found\n/ # ");
}

#[test]
fn case_fkk_09_port_forward_serves_a_line() {
    let d = dir("forward");
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = kubectl(
        &d,
        "k8s-on",
        &[
            "port-forward",
            "svc/web",
            &format!("{port}:80"),
            "-n",
            "default",
        ],
    )
    .env("FAKE_KUBECTL_FORWARD_DELAY_MS", "20")
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    lines.read_line(&mut first).unwrap();
    assert_eq!(first, format!("Forwarding from 127.0.0.1:{port} -> 80\n"));
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(
        reply.contains("fake-kubectl port-forward to web"),
        "{reply}"
    );
    let _ = child.kill();
    let _ = child.wait();
    // a service without a selector, and a port the service does not have
    let (code, _, err) = run(
        &d,
        "k8s-on",
        &["port-forward", "svc/kubernetes", "9000:443"],
    );
    assert_eq!(code, 1);
    assert!(err.contains("defined without a selector"), "{err}");
    let (code, _, err) = run(&d, "k8s-on", &["port-forward", "svc/web", "9000:9999"]);
    assert_eq!(code, 1);
    assert!(err.contains("does not have a service port 9999"), "{err}");
}
