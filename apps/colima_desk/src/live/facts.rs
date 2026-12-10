// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! What a Docker engine says about itself: its version facts (`/version`, `/info`) and its disk use (`/system/df`).

use desk_core::docker::http::DockerEngine;
use desk_model::{DeskResult, DiskUsage, EngineInfo};
use serde::Deserialize;

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct Version {
    #[serde(default)]
    api_version: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
struct Info {
    #[serde(default)]
    server_version: String,
    #[serde(default)]
    kernel_version: String,
    #[serde(default)]
    operating_system: String,
    #[serde(default)]
    containers: u32,
    #[serde(default)]
    containers_running: u32,
    #[serde(default)]
    images: u32,
}

pub async fn engine_info(engine: &DockerEngine) -> DeskResult<EngineInfo> {
    let version: Version = engine.get_json("/version").await?;
    let info: Info = engine.get_json("/info").await.unwrap_or_default();
    Ok(EngineInfo {
        version: info.server_version,
        api_version: version.api_version,
        os: info.operating_system,
        kernel: info.kernel_version,
        containers: info.containers,
        running: info.containers_running,
        images: info.images,
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Df {
    layers_size: i64,
    images: Vec<DfImage>,
    containers: Vec<DfContainer>,
    volumes: Vec<DfVolume>,
    build_cache: Vec<DfCache>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DfImage {
    size: i64,
    shared_size: i64,
    containers: i64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DfContainer {
    size_rw: i64,
    state: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DfVolume {
    usage_data: Option<DfUsage>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DfUsage {
    size: i64,
    ref_count: i64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct DfCache {
    size: i64,
    in_use: bool,
}

pub async fn disk_usage(engine: &DockerEngine) -> DeskResult<DiskUsage> {
    let df: Df = engine.get_json("/system/df").await?;
    Ok(usage_from(&df))
}

fn usage_from(df: &Df) -> DiskUsage {
    let positive = |n: i64| n.max(0);
    let images_bytes = if df.layers_size > 0 {
        df.layers_size
    } else {
        df.images
            .iter()
            .map(|i| positive(i.size) - positive(i.shared_size))
            .sum::<i64>()
            .max(0)
    };
    let containers_bytes = df.containers.iter().map(|c| positive(c.size_rw)).sum();
    let volumes_bytes = df
        .volumes
        .iter()
        .filter_map(|v| v.usage_data.as_ref())
        .map(|u| positive(u.size))
        .sum();
    let build_cache_bytes = df.build_cache.iter().map(|c| positive(c.size)).sum();
    // What a prune would give back: images no container uses, stopped containers' layers, volumes nobody mounts, idle build cache.
    let reclaimable_bytes = df
        .images
        .iter()
        .filter(|i| i.containers == 0)
        .map(|i| positive(i.size) - positive(i.shared_size))
        .sum::<i64>()
        + df.containers
            .iter()
            .filter(|c| c.state != "running")
            .map(|c| positive(c.size_rw))
            .sum::<i64>()
        + df.volumes
            .iter()
            .filter_map(|v| v.usage_data.as_ref())
            .filter(|u| u.ref_count == 0)
            .map(|u| positive(u.size))
            .sum::<i64>()
        + df.build_cache
            .iter()
            .filter(|c| !c.in_use)
            .map(|c| positive(c.size))
            .sum::<i64>();
    DiskUsage {
        images_bytes,
        containers_bytes,
        volumes_bytes,
        build_cache_bytes,
        reclaimable_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_wire_20_disk_use_adds_up_and_counts_what_a_prune_would_free() {
        let df: Df = serde_json::from_str(
            r#"{"LayersSize": 1000,
                "Images":[{"Size":600,"SharedSize":100,"Containers":0},{"Size":500,"SharedSize":0,"Containers":2}],
                "Containers":[{"SizeRw":10,"State":"exited"},{"SizeRw":5,"State":"running"}],
                "Volumes":[{"UsageData":{"Size":40,"RefCount":0}},{"UsageData":{"Size":-1,"RefCount":1}}],
                "BuildCache":[{"Size":30,"InUse":false},{"Size":20,"InUse":true}]}"#,
        )
        .unwrap();
        let u = usage_from(&df);
        assert_eq!(
            (
                u.images_bytes,
                u.containers_bytes,
                u.volumes_bytes,
                u.build_cache_bytes
            ),
            (1000, 15, 40, 50)
        );
        assert_eq!(u.reclaimable_bytes, 500 + 10 + 40 + 30);
    }
}
