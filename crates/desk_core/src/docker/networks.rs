//! docker::networks: the `Networks` client trait for a Docker target: list (each network inspected, the list leaves out the attached
//! containers on some engines), create, remove, prune.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Networks/DockerNetworks.swift` (words and error handling are the Swift engine's).

use super::containers::{EngineSource, StaticEngines};
use super::http::{decode, escape, DockerEngine};
use super::stats::support::{date, error_message, join_all, natural_cmp, raw};
use async_trait::async_trait;
use desk_model::clients::Networks;
use desk_model::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiIpamConfig {
    #[serde(rename = "Subnet")]
    subnet: Option<String>,
    #[serde(rename = "Gateway")]
    gateway: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiIpam {
    #[serde(rename = "Config")]
    config: Option<Vec<ApiIpamConfig>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiAttached {
    #[serde(rename = "Name")]
    name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiNetwork {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Driver")]
    driver: Option<String>,
    #[serde(rename = "Scope")]
    scope: Option<String>,
    #[serde(rename = "Created")]
    created: Option<String>,
    #[serde(rename = "Internal")]
    internal: Option<bool>,
    #[serde(rename = "IPAM")]
    ipam: Option<ApiIpam>,
    #[serde(rename = "Containers")]
    containers: Option<BTreeMap<String, ApiAttached>>,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
}

impl ApiNetwork {
    fn into_domain(self) -> Network {
        // IPv4 first: the subnet people recognise.
        let configs = self.ipam.and_then(|i| i.config).unwrap_or_default();
        let first = configs
            .iter()
            .position(|c| c.subnet.as_deref().is_some_and(|s| s.contains('.')))
            .or(if configs.is_empty() { None } else { Some(0) })
            .map(|i| &configs[i]);
        let mut containers: Vec<String> = self
            .containers
            .unwrap_or_default()
            .into_values()
            .filter_map(|c| c.name)
            .collect();
        containers.sort();
        Network {
            id: self.id,
            name: self.name,
            driver: self.driver.unwrap_or_else(|| "bridge".into()),
            scope: self.scope.unwrap_or_else(|| "local".into()),
            subnet: first.and_then(|c| c.subnet.clone()),
            gateway: first.and_then(|c| c.gateway.clone()),
            is_internal: self.internal.unwrap_or(false),
            containers,
            created: date(self.created.as_deref()),
            labels: self.labels.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPrune {
    #[serde(rename = "NetworksDeleted")]
    networks_deleted: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Created {
    #[serde(rename = "Id")]
    id: String,
}

/// The body of `POST /networks/create`: `EnableIPv6` always sent; `IPAM.Config[0].Subnet` only when a subnet is given (else Docker
/// picks one).
pub fn create_body(spec: &NetworkCreateSpec) -> serde_json::Value {
    let mut body = serde_json::json!({
        "Name": spec.name,
        "Driver": if spec.driver.is_empty() { "bridge" } else { spec.driver.as_str() },
        "EnableIPv6": spec.ipv6,
    });
    if let Some(subnet) = &spec.subnet {
        body["IPAM"] = serde_json::json!({ "Config": [{ "Subnet": subnet }] });
    }
    body
}

/// "Network shop_default is in use by shop-web-1, shop-db-1 and 3 more" (a name list is cut after three).
pub fn in_use_sentence(name: &str, users: &[String]) -> String {
    let mut sorted: Vec<&String> = users.iter().collect();
    sorted.sort_by(|a, b| natural_cmp(a, b));
    match sorted.len() {
        0 => format!("Network {name} is in use by a container"),
        1..=3 => format!(
            "Network {name} is in use by {}",
            sorted
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        n => format!(
            "Network {name} is in use by {} and {} more",
            sorted[..3]
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            n - 3
        ),
    }
}

fn built_in(name: &str) -> DeskError {
    DeskError::new(
        ErrorCode::InvalidInput,
        format!("\"{name}\" comes with Docker and cannot be removed"),
    )
}

/// Networks of the Docker targets.
#[derive(Clone)]
pub struct DockerNetworks {
    engines: Arc<dyn EngineSource>,
}

impl DockerNetworks {
    pub fn new(engines: Arc<dyn EngineSource>) -> Self {
        Self { engines }
    }

    pub fn with_static(engines: StaticEngines) -> Self {
        Self::new(Arc::new(engines))
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }
}

/// One network by id, name or id prefix.
async fn inspect(engine: &DockerEngine, id_or_name: &str) -> DeskResult<Network> {
    let suffix = format!("/networks/{}", escape(id_or_name));
    let response = raw(engine, "GET", &suffix, None, None).await?;
    match response.head.status {
        200 => Ok(decode::<ApiNetwork>(&response.body, &suffix)?.into_domain()),
        404 => Err(DeskError::new(
            ErrorCode::NetworkNotFound,
            format!("Network {id_or_name} not found"),
        )
        .with_recovery("Check the name in the list of networks")),
        status => Err(super::errors::docker_api(status, &error_message(&response))),
    }
}

#[async_trait]
impl Networks for DockerNetworks {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>> {
        let engine = self.engine(target)?;
        let rows: Vec<ApiNetwork> = engine.get_json("/networks").await?;
        let engine = &*engine;
        let inspected = join_all(
            rows.iter()
                .map(|row| {
                    Box::pin(async move {
                        match inspect(engine, &row.id).await {
                            Ok(network) => Ok(Some(network)),
                            // Removed between the list and the inspect.
                            Err(e) if e.code == ErrorCode::NetworkNotFound => Ok(None),
                            Err(e) => Err(e),
                        }
                    })
                        as Pin<
                            Box<
                                dyn std::future::Future<Output = DeskResult<Option<Network>>>
                                    + Send,
                            >,
                        >
                })
                .collect(),
        )
        .await;
        let mut networks = Vec::new();
        for result in inspected {
            if let Some(network) = result? {
                networks.push(network);
            }
        }
        networks.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        Ok(networks)
    }

    async fn create(&self, target: &TargetId, spec: NetworkCreateSpec) -> DeskResult<Network> {
        let engine = self.engine(target)?;
        let response = engine
            .post_json("/networks/create", &create_body(&spec), &[201])
            .await?;
        let created: Created = decode(&response.body, "/networks/create")?;
        inspect(&engine, &created.id).await
    }

    async fn remove(&self, target: &TargetId, id: &str) -> DeskResult<()> {
        let engine = self.engine(target)?;
        if ["bridge", "host", "none"].contains(&id) {
            return Err(built_in(id));
        }
        let network = inspect(&engine, id).await?;
        if network.is_built_in() {
            return Err(built_in(&network.name));
        }
        let response = raw(
            &engine,
            "DELETE",
            &format!("/networks/{}", escape(&network.id)),
            None,
            None,
        )
        .await?;
        let message = error_message(&response);
        match response.head.status {
            204 => Ok(()),
            // The engine answers 403 for a network with containers attached; in product words that is "in use", naming the
            // containers (never the engine's text with its 64-character id).
            _ if message.contains("active endpoints") => {
                let users = match inspect(&engine, &network.id).await {
                    Ok(now) => now.containers,
                    Err(_) => network.containers.clone(),
                };
                Err(
                    DeskError::new(ErrorCode::InUse, in_use_sentence(&network.name, &users))
                        .with_recovery("Stop or disconnect the containers on this network first"),
                )
            }
            404 => Err(DeskError::new(
                ErrorCode::NetworkNotFound,
                format!("Network {id} not found"),
            )
            .with_recovery("Check the name in the list of networks")),
            status => Err(super::errors::docker_api(status, &message)),
        }
    }

    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let engine = self.engine(target)?;
        let response = engine
            .send("POST", "/networks/prune", None, &[200], None)
            .await?;
        let result: ApiPrune = decode(&response.body, "/networks/prune")?;
        Ok(PruneResult {
            deleted: result.networks_deleted.unwrap_or_default(),
            reclaimed_bytes: 0,
        })
    }
}
