use desk_model::*;

#[test]
fn target_ids_are_stable_and_readable() {
    assert_eq!(TargetId::colima("default").as_str(), "colima/default");
    let ssh = DockerEndpoint::Ssh {
        destination: SshDestination::alias("prod-1"),
        socket: None,
    };
    assert_eq!(TargetId::docker(&ssh).as_str(), "docker/ssh://prod-1");
    assert_eq!(
        TargetId::kube(DEFAULT_KUBECONFIG, "eks-staging").as_str(),
        "kube/eks-staging"
    );
    assert_eq!(
        TargetId::kube("/tmp/other", "kind-dev").as_str(),
        "kube//tmp/other#kind-dev"
    );
}

#[test]
fn ssh_destinations_parse_and_print() {
    let d = SshDestination::parse("deploy@10.0.0.5:2222").unwrap();
    assert_eq!(
        (d.user.as_deref(), d.host.as_str(), d.port),
        (Some("deploy"), "10.0.0.5", Some(2222))
    );
    assert_eq!(d.to_string(), "deploy@10.0.0.5:2222");
    assert_eq!(
        SshDestination::parse("prod-1").unwrap().to_string(),
        "prod-1"
    );
    assert!(SshDestination::parse("").is_none());
    assert!(SshDestination::parse("a b").is_none());
    assert!(SshDestination::parse("host:notaport").is_none());
}

#[test]
fn connection_round_trips_through_json() {
    let mut c = Connection::new(
        "prod-1",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias("prod-1"),
                socket: None,
            },
        },
    );
    c.tags = vec!["prod".into()];
    let json = serde_json::to_string(&c).unwrap();
    assert!(
        json.contains(r#""kind":"docker""#) && json.contains(r#""transport":"ssh""#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<Connection>(&json).unwrap(), c);
    assert!(c.is_prod());
}

#[test]
fn reachability_and_activity_json_shapes() {
    let r = Reachability::Reachable { latency_ms: 38 };
    assert_eq!(
        serde_json::to_string(&r).unwrap(),
        r#"{"state":"reachable","latency_ms":38}"#
    );
    let u = Reachability::Unreachable {
        error: DeskError::kube_auth_expired("gke-prod"),
        since: "2026-12-01T07:00:00Z".parse().unwrap(),
    };
    let back: Reachability = serde_json::from_str(&serde_json::to_string(&u).unwrap()).unwrap();
    assert_eq!(back, u);
    let a = ActivityEntry {
        time: "2026-12-01T09:00:00Z".parse().unwrap(),
        target: TargetId::new("docker/ssh://prod-1"),
        target_name: "prod-1".into(),
        action: "Stopped container web".into(),
        result: ActivityResult::Failed {
            message: "timeout".into(),
        },
    };
    let back: ActivityEntry = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(back, a);
}

#[test]
fn capabilities_follow_the_kind() {
    let colima = Capabilities::for_kind(&TargetKind::Colima {
        profile: "default".into(),
    });
    let remote = Capabilities::for_kind(&TargetKind::Docker {
        endpoint: DockerEndpoint::Unix {
            path: "/var/run/docker.sock".into(),
        },
    });
    let kube = Capabilities::for_kind(&TargetKind::Kube {
        kubeconfig: DEFAULT_KUBECONFIG.into(),
        context: "kind-dev".into(),
        namespace: None,
    });
    assert!(colima.machine_lifecycle && colima.vm_usage && colima.files);
    assert!(!remote.machine_lifecycle && remote.exec && remote.files);
    assert!(kube.kubernetes && !kube.containers);
}

#[test]
fn settings_from_an_older_file_take_defaults() {
    let s: DeskSettings = serde_json::from_str(r#"{"appearance":"dark"}"#).unwrap();
    assert_eq!(s.appearance, Appearance::Dark);
    assert!(s.confirm_deletes && s.show_menu_bar_icon);
    assert_eq!(s.refresh_seconds, 5.0);
}

#[test]
fn error_text_has_the_hint() {
    let e = DeskError::machine_not_found("work");
    assert_eq!(
        e.plain_text(),
        "No machine named work. Choose another machine or create one"
    );
    assert_eq!(
        serde_json::to_string(&e.code).unwrap(),
        r#""machine-not-found""#
    );
}

#[test]
fn volume_names_follow_dockers_rule() {
    assert_eq!(volume_name_problem("", &[]), None);
    assert_eq!(
        volume_name_problem("a", &[]).as_deref(),
        Some("Use at least two characters")
    );
    assert_eq!(
        volume_name_problem("-ab", &[]).as_deref(),
        Some("Start with a letter or a digit")
    );
    assert_eq!(
        volume_name_problem("a b", &[]).as_deref(),
        Some("Use letters, digits, dot, dash and underscore only")
    );
    assert!(volume_name_problem("data", &["data".into()])
        .unwrap()
        .contains("already exists"));
    assert!(
        NetworkCreateSpec::is_ipv4_cidr("172.20.0.0/16")
            && !NetworkCreateSpec::is_ipv4_cidr("172.20.0/16")
            && !NetworkCreateSpec::is_ipv4_cidr("1.2.3.4/33")
    );
}

#[test]
fn compose_grouping_sorts_projects_and_keeps_loose() {
    let mk = |name: &str, project: Option<&str>| Container {
        id: format!("{name}0000000000000"),
        name: name.into(),
        image: "x".into(),
        state: ContainerState::Running,
        status: "Up".into(),
        created: "2026-12-01T09:00:00Z".parse().unwrap(),
        ports: vec![],
        labels: Default::default(),
        compose_project: project.map(String::from),
        compose_service: None,
        health: ContainerHealth::None,
        restarts: 0,
        networks: vec![],
        mounts: vec![],
    };
    let (projects, loose) = ComposeProject::group(&[
        mk("b1", Some("shop")),
        mk("l", None),
        mk("a1", Some("blog")),
    ]);
    assert_eq!(
        projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["blog", "shop"]
    );
    assert_eq!(loose.len(), 1);
    assert_eq!(loose[0].short_id(), "l00000000000");
}
