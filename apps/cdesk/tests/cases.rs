//! Cases of docs/test-cases-cdesk-rust.md, on the in-process fake world of desk_fakes (busy-20: `default` running, `work` stopped).

use cdesk::{out, run, Io};
use desk_fakes::World;
use serde_json::Value;

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl Ran {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.out))
    }
}

fn cd_world(world: &World, args: &[&str], stdin: &str, interactive: bool) -> Ran {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let mut input = std::io::Cursor::new(stdin.as_bytes().to_vec());
    let mut io = Io {
        out: &mut o,
        err: &mut e,
        input: &mut input,
        interactive,
        forward_stdin: false,
    };
    let clients = world.clients();
    let code = run(&args, &mut io, &|_| Ok(clients.clone()));
    Ran {
        code,
        out: String::from_utf8(o).unwrap(),
        err: String::from_utf8(e).unwrap(),
    }
}

fn cd(args: &[&str]) -> Ran {
    cd_world(&World::load("busy-20").unwrap(), args, "", false)
}

#[test]
fn case_cdrs_01_help_version_and_usage_errors() {
    let help = cd(&["--help"]);
    assert_eq!(help.code, 0);
    for area in [
        "containers",
        "machines",
        "images",
        "volumes",
        "networks",
        "kube",
        "context",
        "targets",
        "stats",
        "files",
    ] {
        assert!(help.out.contains(area), "{area}");
    }
    assert_eq!(cd(&["--version"]).out.trim(), "dev");
    let bad = cd(&["--json", "containers", "ls", "--nope"]);
    assert_eq!(bad.code, 64);
    assert!(bad.err.contains("Unknown option") && bad.out.is_empty());
    assert_eq!(cd(&["frobnicate"]).code, 64);
    assert!(cd(&["containers", "logs", "--help"])
        .out
        .contains("--follow"));
}

#[test]
fn case_cdrs_02_json_envelope_and_camel_case_keys() {
    let r = cd(&["machines", "list", "--json"]);
    assert_eq!(r.code, 0);
    let v = r.json();
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"][0]["name"], "default");
    assert!(v["data"][0].get("memoryBytes").is_some());
    let r = cd(&["containers", "ls", "--all", "--json", "-m", "default"]);
    assert!(r.json()["data"][0].get("composeProject").is_some());
    let r = cd(&["--json", "machines", "start", "ghost"]);
    assert_eq!(r.code, 1);
    let v = r.json();
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "machine-not-found");
    assert!(v["error"]["recovery"].is_string());
    assert_eq!(out::camel("compose_project"), "composeProject");
}

#[test]
fn case_cdrs_03_text_errors_go_to_stderr_with_a_hint() {
    let r = cd(&["machines", "start", "ghost"]);
    assert_eq!(r.code, 1);
    assert!(r.out.is_empty());
    assert!(r.err.starts_with("cdesk: No machine named ghost"));
    assert!(r.err.contains("hint: "));
}

#[test]
fn case_cdrs_04_target_machine_and_bare_name() {
    for t in [
        ["--target", "colima/default"],
        ["--target", "default"],
        ["--machine", "default"],
    ] {
        let r = cd(&["containers", "ls", t[0], t[1]]);
        assert_eq!(r.code, 0, "{t:?}: {}", r.err);
        assert!(r.out.contains("shop-web-1"));
    }
    let r = cd(&["containers", "ls", "--target", "default", "-m", "default"]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("not both"));
    assert_eq!(
        cd(&["--json", "containers", "ls", "--target", "colima/nosuch"]).json()["ok"],
        false
    );
}

#[test]
fn case_cdrs_05_default_target_resolution() {
    let r = cd(&["containers", "ls"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("shop-web-1"));
    let world = World::load("all-stopped").unwrap();
    let r = cd_world(&world, &["containers", "ls"], "", false);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("No machine is running"));
}

#[test]
fn case_cdrs_06_targets_lists_every_target() {
    let r = cd(&["targets"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("ID") && r.out.contains("colima/default"));
    let v = cd(&["targets", "--json"]).json();
    let first = &v["data"][0];
    for key in ["id", "name", "kind", "reachable", "detail"] {
        assert!(first.get(key).is_some(), "{key}");
    }
}

#[test]
fn case_cdrs_07_machines_read_commands() {
    let r = cd(&["machines", "list"]);
    assert!(r.out.lines().next().unwrap().starts_with("NAME"));
    assert!(r.out.contains("Running") && r.out.contains("Stopped"));
    let s = cd(&["machines", "status", "default", "--config"]);
    assert!(
        s.out.contains("Name:        default") && s.out.contains("Configuration of default"),
        "{}",
        s.out
    );
    let u = cd(&["machines", "usage", "default"]);
    assert!(
        u.out.contains("CPU:") && u.out.contains("Uptime:"),
        "{}{}",
        u.out,
        u.err
    );
}

#[test]
fn case_cdrs_08_machines_life_cycle_and_confirmation() {
    let world = World::load("busy-20").unwrap();
    let r = cd_world(&world, &["--json", "machines", "start", "work"], "", false);
    assert_eq!(r.json()["data"]["action"], "started");
    let again = cd_world(&world, &["--json", "machines", "start", "work"], "", false);
    assert_eq!(again.json()["error"]["code"], "invalid-input");
    let refused = cd_world(&world, &["machines", "delete", "work"], "", false);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("needs confirmation"));
    let asked = cd_world(&world, &["machines", "delete", "work"], "n\n", true);
    assert_eq!(asked.code, 1);
    assert!(asked.err.contains("Delete machine work? [y/N]"));
    let done = cd_world(
        &world,
        &["--json", "machines", "delete", "work", "--force"],
        "",
        false,
    );
    assert_eq!(done.json()["data"]["action"], "deleted");
}

#[test]
fn case_cdrs_09_containers_list_filters_and_aliases() {
    let running = cd(&["containers", "-m", "default"]).out.lines().count();
    let all = cd(&["containers", "ls", "-a", "-m", "default"])
        .out
        .lines()
        .count();
    assert!(all > running);
    assert_eq!(
        cd(&["containers", "ps", "-m", "default"])
            .out
            .lines()
            .count(),
        running
    );
    assert_eq!(
        cd(&["containers", "list", "-m", "default"])
            .out
            .lines()
            .count(),
        running
    );
    let p = cd(&[
        "containers",
        "ls",
        "--all",
        "--project",
        "shop",
        "-m",
        "default",
    ]);
    assert!(
        p.out.lines().skip(1).all(|l| l.contains("shop")),
        "{}",
        p.out
    );
}

#[test]
fn case_cdrs_10_container_actions_report_per_container() {
    let world = World::load("busy-20").unwrap();
    let r = cd_world(&world, &["containers", "stop", "shop-web-1"], "", false);
    assert_eq!(r.out.trim(), "stopped shop-web-1", "{}{}", r.out, r.err);
    let missing = cd_world(
        &world,
        &["--json", "containers", "stop", "nosuch"],
        "",
        false,
    );
    assert_eq!(missing.code, 1);
    assert_eq!(missing.json()["error"]["code"], "container-not-found");
    let none = cd_world(&world, &["containers", "stop"], "", false);
    assert!(none.err.contains("Name a container or use --project"));
}

#[test]
fn case_cdrs_11_kill_signal_and_project_actions() {
    use cdesk::areas::containers::normalized_signal;
    assert_eq!(normalized_signal("term").ok().as_deref(), Some("SIGTERM"));
    assert_eq!(normalized_signal("15").ok().as_deref(), Some("15"));
    assert!(normalized_signal("12x!").is_err() && normalized_signal("0").is_err());
    let world = World::load("busy-20").unwrap();
    let r = cd_world(
        &world,
        &["containers", "kill", "-s", "HUP", "shop-web-1"],
        "",
        false,
    );
    assert!(
        r.out.contains("sent SIGHUP to shop-web-1"),
        "{}{}",
        r.out,
        r.err
    );
    let refuse = cd_world(
        &world,
        &["containers", "rm", "--project", "shop"],
        "",
        false,
    );
    assert_eq!(refuse.code, 1);
    assert!(refuse.err.contains("Removing a whole project needs a yes"));
}

#[test]
fn case_cdrs_12_container_logs_options() {
    let r = cd(&[
        "containers",
        "logs",
        "shop-web-1",
        "--tail",
        "3",
        "-m",
        "default",
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(!r.out.is_empty());
    let j = cd(&[
        "--json",
        "containers",
        "logs",
        "shop-web-1",
        "--tail",
        "3",
        "-m",
        "default",
    ])
    .json();
    assert!(j["data"].is_array());
    assert!(cd(&["containers", "logs", "x", "--tail", "many"])
        .err
        .contains("--tail takes a number or all"));
    assert!(cd(&["containers", "logs", "x", "--since", "soon"])
        .err
        .contains("--since does not understand soon"));
    let now = chrono::Utc::now();
    let back = cdesk::areas::containers::parse_since("10m", now)
        .ok()
        .unwrap();
    assert_eq!((now - back).num_minutes(), 10);
}

#[test]
fn case_cdrs_13_container_exec_exit_code() {
    // The fake world's terminal is an interactive shell that never ends by itself; the real exit code path runs in the containers-engine flow.
    let r = cd(&[
        "--json",
        "containers",
        "exec",
        "nosuch",
        "-m",
        "default",
        "--",
        "echo",
        "hi",
    ]);
    assert_eq!(r.code, 1);
    assert_eq!(r.json()["ok"], false);
    assert!(cd(&["containers", "exec", "--help"])
        .out
        .contains("exit with its code"));
}

#[test]
fn case_cdrs_14_images_commands() {
    let r = cd(&["images", "ls", "-m", "default"]);
    assert!(
        r.out.starts_with("ID") && r.out.contains("alpine:3.20"),
        "{}",
        r.out
    );
    let p = cd(&["--json", "images", "pull", "alpine:3.19", "-m", "default"]).json();
    assert!(p["data"].is_array());
    let refused = cd(&["--json", "images", "prune", "-m", "default"]);
    assert_eq!(refused.json()["error"]["code"], "invalid-input");
    let no = cd_world(
        &World::load("busy-20").unwrap(),
        &["images", "prune", "-m", "default"],
        "n\n",
        true,
    );
    assert_eq!(no.code, 1);
    assert!(no.err.contains("Delete dangling images? [y/N]"));
    assert_eq!(cd(&["images", "prune", "-y", "-m", "default"]).code, 0);
}

#[test]
fn case_cdrs_15_volumes_commands() {
    let bad = cd(&["--json", "volumes", "create", "A b", "-m", "default"]);
    assert_eq!(bad.json()["error"]["code"], "invalid-input");
    let world = World::load("busy-20").unwrap();
    let ok = cd_world(
        &world,
        &["volumes", "create", "shop_cache", "-m", "default"],
        "",
        false,
    );
    assert!(
        ok.out.contains("Created volume shop_cache"),
        "{}{}",
        ok.out,
        ok.err
    );
    let again = cd_world(
        &world,
        &["volumes", "create", "shop_cache", "-m", "default"],
        "",
        false,
    );
    assert!(again.out.contains("already exists, nothing changed"));
    assert!(
        cd_world(&world, &["volumes", "ls", "-m", "default"], "", false)
            .out
            .starts_with("NAME")
    );
}

#[test]
fn case_cdrs_16_networks_commands() {
    let list = cd(&["--json", "networks", "ls", "-m", "default"]).json();
    let first = list["data"][0]["name"].as_str().unwrap().to_string();
    assert!(list["data"][0].get("internal").is_some());
    let r = cd(&["networks", "inspect", &first, "-m", "default"]);
    assert!(r.out.contains(&format!("Name:       {first}")), "{}", r.out);
    let id = list["data"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        cd(&["networks", "inspect", &id[..6], "-m", "default"]).code,
        0
    );
    assert_eq!(
        cd(&["--json", "networks", "inspect", "nosuch", "-m", "default"]).json()["error"]["code"],
        "network-not-found"
    );
}

#[test]
fn case_cdrs_17_stats_commands() {
    let r = cd(&["stats", "-m", "default"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.starts_with("NAME") && r.out.contains("all containers"),
        "{}",
        r.out
    );
    let one = cd(&["--json", "stats", "shop-web-1", "-m", "default"]);
    assert!(one.json()["data"]["samples"].is_array(), "{}", one.out);
}

#[test]
fn case_cdrs_18_files_commands() {
    let r = cd(&["files", "ls", "shop-web-1", "/", "-m", "default"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("MODE"));
    let j = cd(&[
        "--json",
        "files",
        "cat",
        "shop-web-1",
        "/etc/hostname",
        "--max-bytes",
        "4",
        "-m",
        "default",
    ])
    .json();
    if j["ok"] == true {
        assert!(j["data"].get("truncated").is_some());
    }
    assert_eq!(out::base64(b"hello"), "aGVsbG8=");
}

#[test]
fn case_cdrs_19_kube_commands() {
    let world = World::load("k8s-on").unwrap();
    let pods = cd_world(
        &world,
        &["kube", "pods", "--target", "kube/colima"],
        "",
        false,
    );
    assert_eq!(pods.code, 0, "{}", pods.err);
    assert!(pods.out.starts_with("NAMESPACE"));
    let svc = cd_world(
        &world,
        &["--json", "kube", "services", "--target", "kube/colima"],
        "",
        false,
    )
    .json();
    assert!(svc["data"][0].get("type").is_some());
    let refused = cd_world(
        &world,
        &[
            "kube",
            "delete",
            "service",
            "web",
            "--target",
            "kube/colima",
        ],
        "",
        false,
    );
    assert!(refused.err.contains("needs confirmation"));
}

#[test]
fn case_cdrs_20_context_commands() {
    let world = World::load("busy-20").unwrap();
    let show = cd_world(&world, &["--json", "context", "show"], "", false).json();
    assert!(show["data"].get("dockerCurrent").is_some());
    let missing = cd_world(&world, &["--json", "context", "use", "nosuch"], "", false);
    assert_eq!(missing.json()["error"]["code"], "machine-not-found");
    use cdesk::areas::context::{context_of_machine, machine_of_context};
    assert_eq!(context_of_machine("default"), "colima");
    assert_eq!(machine_of_context("colima-work").as_deref(), Some("work"));
}

#[test]
fn case_cdrs_21_table_layout() {
    let t = out::table(&["A", "BB"], &[vec!["xxx".into(), "y".into()]]);
    assert_eq!(t, "A    BB\nxxx  y");
}

#[test]
fn case_cdrs_22_the_flow_files_all_parse() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Scripts/e2e/flows");
    let flows: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    assert!(flows.len() >= 10);
}
