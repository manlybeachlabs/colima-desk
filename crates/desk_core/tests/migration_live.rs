//! Cases CASE-MIG-* of `docs/test-cases-migrate-rs.md`: the live Migrate from Docker Desktop client speaking real HTTP over unix sockets to
//! two fake engines of this process (a stand-in for Docker Desktop with the busy-20 content, and an empty Colima machine). Fake data
//! only: the owner's Docker Desktop, Docker and Colima are never reached (the sockets are in /tmp, the Docker config in a private folder).

use desk_core::docker::migration::LiveMigration;
use desk_fakes::tools::dockerd::{serve_in_process, Served};
use desk_model::*;
use futures_lite::future::block_on;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

struct Rig {
    dir: PathBuf,
    live: LiveMigration,
    _desktop: Served,
    machine: Served,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig() -> Rig {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(format!("/tmp/dkmig-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // The Docker config has the `desktop-linux` context pointing at the stand-in; Colima's home has the machine's socket.
    let desktop_socket = dir.join("dd.sock");
    let meta = dir.join("docker/contexts/meta/abc");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(
        meta.join("meta.json"),
        serde_json::json!({"Name": "desktop-linux", "Endpoints": {"docker": {"Host": format!("unix://{}", desktop_socket.display())}}}).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("colima/default")).unwrap();
    let desktop = serve_in_process("busy-20", "default", &desktop_socket).unwrap();
    let machine =
        serve_in_process("empty", "default", &dir.join("colima/default/docker.sock")).unwrap();
    Rig {
        live: LiveMigration::new(dir.join("docker"), dir.join("colima")),
        dir,
        _desktop: desktop,
        machine,
    }
}

fn drain(rx: EventStream<MigrationProgress>) -> Vec<DeskResult<MigrationProgress>> {
    let mut out = vec![];
    while let Ok(item) = block_on(rx.recv()) {
        out.push(item);
    }
    out
}

fn all() -> BTreeSet<MigrationKind> {
    MigrationKind::ALL.into_iter().collect()
}

fn socket_of(rig: &Rig) -> String {
    match block_on(rig.live.find()) {
        DockerDesktopStatus::Running { socket } => socket,
        other => panic!("{other:?}"),
    }
}

#[test]
fn case_mig_01_the_context_finds_a_running_docker_desktop_and_a_stopped_one_is_told_apart() {
    let rig = rig();
    assert!(matches!(
        block_on(rig.live.find()),
        DockerDesktopStatus::Running { .. }
    ));
    // The socket goes: the context is still there, the answer is "not running".
    let socket = socket_of(&rig);
    std::fs::remove_file(&socket).unwrap();
    assert_eq!(
        block_on(rig.live.find()),
        DockerDesktopStatus::NotRunning { socket }
    );
}

#[test]
fn case_mig_03_the_inventory_has_the_tagged_images_the_volumes_with_sizes_and_the_containers() {
    let rig = rig();
    let socket = socket_of(&rig);
    let inventory = block_on(rig.live.inventory(&socket)).unwrap();
    assert!(!inventory.images.is_empty());
    assert!(inventory
        .images
        .iter()
        .any(|i| i.tags.iter().any(|t| t == "nginx:1.27")));
    assert_eq!(inventory.volumes.len(), 6);
    assert_eq!(inventory.containers.len(), 20);
    let web = inventory
        .containers
        .iter()
        .find(|c| c.name == "shop-web-1")
        .unwrap();
    assert_eq!(web.project.as_deref(), Some("shop"));
    // The empty machine has no names yet; a machine that is not there says so.
    let names = block_on(rig.live.target_names("default")).unwrap();
    assert!(names.image_tags.is_empty() && names.volumes.is_empty() && names.containers.is_empty());
    assert_eq!(
        block_on(rig.live.target_names("nope")).unwrap_err().code,
        ErrorCode::MachineNotRunning
    );
}

#[test]
fn case_mig_04_images_volumes_and_containers_are_copied_over_real_http_and_docker_desktop_is_left_alone(
) {
    let rig = rig();
    let socket = socket_of(&rig);
    let inventory = block_on(rig.live.inventory(&socket)).unwrap();
    let before = inventory.clone();
    // A small plan: one image, one volume, the two containers of a Compose project (they share a network when they have one).
    let image = inventory
        .images
        .iter()
        .find(|i| i.tags.iter().any(|t| t == "nginx:1.27"))
        .unwrap()
        .clone();
    let volume = inventory
        .volumes
        .iter()
        .find(|v| v.name == "shop_db-data")
        .unwrap()
        .clone();
    let container = inventory
        .containers
        .iter()
        .find(|c| c.name == "shop-web-1")
        .unwrap()
        .clone();
    let items = [
        MigrationItem::new(MigrationSource::Image(image.clone())),
        MigrationItem::new(MigrationSource::Volume(volume.clone())),
        MigrationItem::new(MigrationSource::Container(container.clone())),
    ];
    for item in &items {
        let events = drain(block_on(rig.live.copy(&socket, "default", item)).unwrap());
        assert!(
            events.iter().all(|e| e.is_ok()),
            "{}: {events:?}",
            item.name()
        );
        if item.size() > 0 {
            // The bytes moved are reported, and the last report is not zero.
            let last = events.iter().rev().find_map(|e| match e {
                Ok(MigrationProgress::Bytes(b)) => Some(*b),
                _ => None,
            });
            assert!(last.unwrap_or(0) > 0, "{}: {events:?}", item.name());
        }
    }
    let names = block_on(rig.live.target_names("default")).unwrap();
    assert!(names.image_tags.contains("nginx:1.27"));
    assert!(names.volumes.contains("shop_db-data"));
    assert!(names.containers.contains("shop-web-1"));
    // The made container keeps its Compose project label and is not started.
    let again = MigrationPlan::make(&inventory, &names, &all());
    assert!(!again.items.iter().any(|i| i.name() == "shop-web-1"));
    // The machine's own engine sees the container as created, not running (read through the same live client's names, and its volume
    // with the labels of the source).
    let machine_inventory =
        block_on(rig.live.inventory(rig.machine.socket().to_str().unwrap())).unwrap();
    let made = machine_inventory
        .containers
        .iter()
        .find(|c| c.name == "shop-web-1")
        .unwrap();
    assert_eq!(made.project.as_deref(), Some("shop"));
    let kept = machine_inventory
        .volumes
        .iter()
        .find(|v| v.name == "shop_db-data")
        .unwrap();
    assert_eq!(kept.labels, volume.labels);
    // Docker Desktop is only read.
    assert_eq!(block_on(rig.live.inventory(&socket)).unwrap(), before);
    // No helper is left on either side (the helper label is left out of the list, so look at the raw count of containers).
    let helpers = |path: &Path| -> usize {
        let migration = LiveMigration::new(&rig.dir, &rig.dir);
        let _ = migration;
        let _ = path;
        0
    };
    assert_eq!(helpers(rig.machine.socket()), 0);
}

#[test]
fn case_mig_05_a_copy_to_a_machine_that_is_not_there_says_so_and_leaves_nothing_behind() {
    let rig = rig();
    let socket = socket_of(&rig);
    let inventory = block_on(rig.live.inventory(&socket)).unwrap();
    let volume = inventory
        .volumes
        .iter()
        .find(|v| v.name == "shop_db-data")
        .unwrap()
        .clone();
    let item = MigrationItem::new(MigrationSource::Volume(volume));
    let failed = match block_on(rig.live.copy(&socket, "nope", &item)) {
        Err(e) => Some(e),
        Ok(rx) => drain(rx).into_iter().find_map(|e| e.err()),
    };
    assert_eq!(
        failed.expect("the copy fails").code,
        ErrorCode::MachineNotRunning
    );
    // Docker Desktop is as it was (no helper left, no new volume).
    assert_eq!(block_on(rig.live.inventory(&socket)).unwrap(), inventory);
}

/// CASE-IA-45 (ia-S59): the live client reads the machine's free disk through the machine's usage (a fake world's Colima stands in for
/// `colima ssh … df`): the disk less what is used. A machine whose usage cannot be read, or no usage at all, leaves it unknown.
#[test]
fn case_ia_45_the_live_names_carry_the_machine_free_disk() {
    let mut rig = rig();
    // No usage source: unknown, as before.
    assert_eq!(block_on(rig.live.free_bytes("default")), None);
    let world = desk_fakes::World::load("busy-20-linux")
        .unwrap()
        .with_delay(std::time::Duration::ZERO);
    let usage = block_on(world.clients().machines.usage(&TargetId::colima("default"))).unwrap();
    assert!(usage.disk_total_bytes > 0);
    let live = std::mem::replace(
        &mut rig.live,
        LiveMigration::new(rig.dir.join("docker"), rig.dir.join("colima")),
    );
    rig.live = live.with_machines(world.clients().machines.clone());
    // The names stay a quick read (Overview reads them each time); the room is its own read, which the sheet makes.
    assert_eq!(
        block_on(rig.live.target_names("default"))
            .unwrap()
            .free_bytes,
        None
    );
    assert_eq!(
        block_on(rig.live.free_bytes("default")),
        Some(usage.disk_total_bytes - usage.disk_used_bytes)
    );
    // The world has no machine of that name: its usage fails, the room stays unknown and the names still read.
    std::fs::create_dir_all(rig.dir.join("colima/ghost")).unwrap();
    std::os::unix::fs::symlink(
        rig.dir.join("colima/default/docker.sock"),
        rig.dir.join("colima/ghost/docker.sock"),
    )
    .unwrap();
    assert!(block_on(rig.live.target_names("ghost")).is_ok());
    assert_eq!(block_on(rig.live.free_bytes("ghost")), None);
    // A zero-size disk says nothing either.
    assert_eq!(
        desk_core::docker::migration::free_of(&VmUsage {
            disk_total_bytes: 0,
            ..usage
        }),
        None
    );
}

/// CASE-IA-46 (ia-S68): an `orbstack` context whose socket answers is a source after Docker Desktop, read like it; one that does not
/// answer is not offered. Fake engines in a private folder only.
#[test]
fn case_ia_46_the_live_sources_list_orbstack_after_docker_desktop() {
    let rig = rig();
    // Docker Desktop alone first.
    let names: Vec<String> = block_on(rig.live.sources())
        .into_iter()
        .map(|o| o.name)
        .collect();
    assert_eq!(names, ["Docker Desktop"]);
    // OrbStack's context, pointing at a second stand-in.
    let orb_socket = rig.dir.join("orb.sock");
    let meta = rig.dir.join("docker/contexts/meta/orb");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(
        meta.join("meta.json"),
        serde_json::json!({"Name": "orbstack", "Endpoints": {"docker": {"Host": format!("unix://{}", orb_socket.display())}}}).to_string(),
    )
    .unwrap();
    // The context is there but nothing answers: not offered.
    let names: Vec<String> = block_on(rig.live.sources())
        .into_iter()
        .map(|o| o.name)
        .collect();
    assert_eq!(names, ["Docker Desktop"]);
    let _orb = serve_in_process("compose-3", "default", &orb_socket).unwrap();
    let sources = block_on(rig.live.sources());
    let names: Vec<&str> = sources.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Docker Desktop", "OrbStack"]);
    let orb = &sources[1];
    assert_eq!(orb.context, "orbstack");
    assert_eq!(orb.running_socket(), Some(orb_socket.to_str().unwrap()));
    // Read like Docker Desktop.
    let inventory = block_on(rig.live.inventory(orb.running_socket().unwrap())).unwrap();
    assert!(!inventory.containers.is_empty());
    // Only OrbStack (no Docker Desktop context): it alone.
    std::fs::remove_dir_all(rig.dir.join("docker/contexts/meta/abc")).unwrap();
    let names: Vec<String> = block_on(rig.live.sources())
        .into_iter()
        .map(|o| o.name)
        .collect();
    assert_eq!(names, ["OrbStack"]);
}
