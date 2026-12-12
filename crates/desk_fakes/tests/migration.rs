//! The fake Docker Desktop of the `migrate*` worlds (job mac3): what Migrate from Docker Desktop reads and copies in the fake world.
//! Nothing here touches a real Docker Desktop, Docker or Colima.

use desk_fakes::World;
use desk_model::*;
use futures_lite::future::block_on;
use std::collections::BTreeSet;

fn drain(rx: EventStream<MigrationProgress>) -> Vec<DeskResult<MigrationProgress>> {
    let mut out = vec![];
    while let Ok(item) = block_on(rx.recv()) {
        out.push(item);
    }
    out
}

fn running(world: &World) -> String {
    match block_on(world.clients().migration.find()) {
        DockerDesktopStatus::Running { socket } => socket,
        other => panic!("{other:?}"),
    }
}

#[test]
fn case_mig_01_a_world_with_no_docker_desktop_finds_none_and_the_others_say_where_it_stands() {
    let busy = World::load("busy-20").unwrap();
    assert_eq!(
        block_on(busy.clients().migration.find()),
        DockerDesktopStatus::NotInstalled
    );
    let stopped = World::load("migrate-not-running").unwrap();
    assert!(matches!(
        block_on(stopped.clients().migration.find()),
        DockerDesktopStatus::NotRunning { .. }
    ));
    // A stopped Docker Desktop cannot be read.
    let socket = block_on(stopped.clients().migration.find());
    let error = block_on(
        stopped
            .clients()
            .migration
            .inventory(socket.socket().unwrap()),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::DockerUnreachable);
    let live = World::load("migrate").unwrap();
    running(&live);
}

#[test]
fn case_mig_03_the_plan_of_the_migrate_world_skips_what_default_has() {
    let world = World::load("migrate").unwrap();
    let clients = world.clients();
    let socket = running(&world);
    let inventory = block_on(clients.migration.inventory(&socket)).unwrap();
    assert_eq!(inventory.images.len(), 4);
    let names = block_on(clients.migration.target_names("default")).unwrap();
    let kinds: BTreeSet<_> = MigrationKind::ALL.into_iter().collect();
    let plan = MigrationPlan::make(&inventory, &names, &kinds);
    // Three of the four images are on default already; the two volumes and the three containers are new.
    assert_eq!(plan.count(MigrationKind::Images), 1);
    assert_eq!(plan.skipped.len(), 3);
    assert_eq!(plan.count(MigrationKind::Volumes), 2);
    assert_eq!(plan.count(MigrationKind::Containers), 3);
    assert_eq!(plan.warnings.len(), 1);
    // A machine that is not running has no names to give.
    assert!(block_on(clients.migration.target_names("work")).is_err());
}

#[test]
fn case_mig_04_a_copy_streams_the_bytes_and_the_item_arrives_on_the_machine() {
    let world = World::load("migrate").unwrap();
    let clients = world.clients();
    let socket = running(&world);
    let inventory = block_on(clients.migration.inventory(&socket)).unwrap();
    let names = block_on(clients.migration.target_names("default")).unwrap();
    let kinds: BTreeSet<_> = MigrationKind::ALL.into_iter().collect();
    let plan = MigrationPlan::make(&inventory, &names, &kinds);
    for item in &plan.items {
        let rx = block_on(clients.migration.copy(&socket, "default", item)).unwrap();
        let events = drain(rx);
        assert!(
            events.iter().all(|e| e.is_ok()),
            "{}: {events:?}",
            item.name()
        );
        if item.size() > 0 {
            // The last step is the whole item.
            assert_eq!(
                events.last().unwrap().as_ref().unwrap(),
                &MigrationProgress::Bytes(item.size())
            );
        }
    }
    let target = TargetId::colima("default");
    let images = block_on(clients.images.list(&target)).unwrap();
    assert!(images
        .iter()
        .any(|i| i.tags == ["acme/store-api:1.4".to_string()]));
    let volumes = block_on(clients.volumes.list(&target)).unwrap();
    let kept = volumes.iter().find(|v| v.name == "store_db-data").unwrap();
    assert_eq!(kept.compose_project(), Some("store"));
    assert_eq!(kept.used_by, ["store-db-1"]);
    let containers = block_on(clients.containers.list(&target)).unwrap();
    let made = containers.iter().find(|c| c.name == "store-web-1").unwrap();
    // Made, not started; the Compose group shows.
    assert!(!made.state.is_running());
    assert_eq!(made.compose_project.as_deref(), Some("store"));
    // Docker Desktop is only read: it still has everything.
    assert_eq!(
        block_on(clients.migration.inventory(&socket)).unwrap(),
        inventory
    );
    // A second plan finds everything there.
    let names = block_on(clients.migration.target_names("default")).unwrap();
    let again = MigrationPlan::make(&inventory, &names, &kinds);
    assert!(again.items.is_empty(), "{:?}", again.items);
    // Copying a container that is there is refused in words.
    let container = plan
        .items
        .iter()
        .find(|i| i.name() == "store-web-1")
        .unwrap();
    let rx = block_on(clients.migration.copy(&socket, "default", container)).unwrap();
    let last = drain(rx).pop().unwrap().unwrap_err();
    assert_eq!(last.code, ErrorCode::InUse);
}

#[test]
fn case_mig_05_the_volume_that_cannot_be_given_fails_once_and_is_there_after_a_second_try() {
    let world = World::load("migrate-fail-one").unwrap();
    let clients = world.clients();
    let socket = running(&world);
    let inventory = block_on(clients.migration.inventory(&socket)).unwrap();
    let uploads = MigrationItem::new(MigrationSource::Volume(
        inventory
            .volumes
            .iter()
            .find(|v| v.name == "uploads")
            .unwrap()
            .clone(),
    ));
    let first = drain(block_on(clients.migration.copy(&socket, "default", &uploads)).unwrap());
    let error = first.last().unwrap().as_ref().unwrap_err();
    assert_eq!(error.message, "archive/tar: write too long");
    let target = TargetId::colima("default");
    // Nothing half made stays on the machine.
    assert!(!block_on(clients.volumes.list(&target))
        .unwrap()
        .iter()
        .any(|v| v.name == "uploads"));
    let second = drain(block_on(clients.migration.copy(&socket, "default", &uploads)).unwrap());
    assert!(second.iter().all(|e| e.is_ok()));
    assert!(block_on(clients.volumes.list(&target))
        .unwrap()
        .iter()
        .any(|v| v.name == "uploads"));
}

#[test]
fn case_mig_05_dropping_the_stream_stops_the_copy_before_the_item_arrives() {
    let world = World::load("migrate")
        .unwrap()
        .with_delay(std::time::Duration::from_millis(50));
    let clients = world.clients();
    let socket = running(&world);
    let inventory = block_on(clients.migration.inventory(&socket)).unwrap();
    let image = MigrationItem::new(MigrationSource::Image(inventory.images[2].clone()));
    let rx = block_on(clients.migration.copy(&socket, "default", &image)).unwrap();
    // One report, then the person stops it.
    assert!(block_on(rx.recv()).unwrap().is_ok());
    drop(rx);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let images = block_on(clients.images.list(&TargetId::colima("default"))).unwrap();
    assert!(!images
        .iter()
        .any(|i| i.tags == ["acme/store-api:1.4".to_string()]));
}
