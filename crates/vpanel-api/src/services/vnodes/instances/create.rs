use super::{Scope, Summary, valid_id};
use crate::{
    db::{instances, vnodes::credentials},
    permissions::Permission,
    services::{
        access::Actor,
        inventory::{Change, Error},
        vnodes::{
            VNodeService,
            metrics::Bridge,
            transport::{Connection, Failure},
        },
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::num::NonZeroU32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    name: String,
    description: Option<String>,
    kind: String,
    image: String,
    architecture: Option<String>,
    start: bool,
    cpu: NonZeroU32,
    memory_mib: NonZeroU32,
    disk_mib: NonZeroU32,
    networking: Value,
    pub(crate) provisioning: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    remote_id: String,
}

pub enum Registration {
    New(Create),
    Existing(Import),
}

impl Create {
    // vNode applies explicit interfaces after creating the guest. Catch stale
    // bridge selections before that can leave a partially provisioned instance.
    async fn validate_bridges(&self, node: &Connection) -> Result<(), Error> {
        let Some(interfaces) = self.networking.get("interfaces") else {
            return Ok(());
        };
        let interfaces = interfaces
            .as_array()
            .ok_or(Error::Validation("Expected a list of network interfaces"))?;
        if interfaces.is_empty() {
            return Ok(());
        }

        let bridges: Vec<Bridge> = node.get("/networks").await?;
        for interface in interfaces {
            let name = interface["network"]
                .as_str()
                .ok_or(Error::Validation("Choose a bridge for each interface"))?;
            if !bridges.iter().any(|bridge| bridge.can_attach(name)) {
                return Err(Error::Validation(
                    "Choose an active bridge managed by this vNode or use automatic networking",
                ));
            }
        }
        Ok(())
    }

    // Construct the Incus input here. Never forward arbitrary profiles, raw
    // configuration, image servers or host device paths from the browser.
    fn payload(&self) -> Result<Value, Error> {
        if !(1..=100).contains(&self.name.trim().chars().count())
            || self.name.chars().any(char::is_control)
            || !matches!(self.kind.as_str(), "container" | "virtual-machine")
            || self.image.is_empty()
            || self.image.len() > 128
            || !self
                .image
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
            || !self.networking.is_object()
        {
            return Err(Error::Validation(
                "Check the instance name, image, type and networking",
            ));
        }
        Ok(json!({
            "name": self.name.trim(),
            "type": self.kind,
            "start": self.start,
            "description": self.description,
            "architecture": self.architecture,
            "source": {
                "type": "image",
                "alias": self.image,
                "server": "https://images.linuxcontainers.org",
                "protocol": "simplestreams",
                "mode": "pull",
                "certificate": "",
                "allow_inconsistent": false
            },
            "config": {
                "limits.cpu": self.cpu.to_string(),
                "limits.memory": format!("{}MiB", self.memory_mib)
            },
            "devices": {
                "root": { "type": "disk", "path": "/", "size": format!("{}MiB", self.disk_mib) }
            },
            "networking": self.networking,
            "provisioning": self.provisioning
        }))
    }
}

impl VNodeService {
    pub async fn register_instance(
        &self,
        actor: Actor,
        node: i64,
        input: Registration,
    ) -> Result<Summary, Error> {
        let permission = if matches!(input, Registration::New(_)) {
            Permission::InstancesCreate
        } else {
            Permission::InstancesImport
        };
        let (mut tx, actor) = self.inventory.begin(&actor.principal, permission).await?;
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::VNodesView)?;
        let vnode = self.node_in(&mut tx, node).await?;
        if let Registration::New(request) = &input {
            if vnode.maintenance_mode {
                return Err(Error::Conflict("This vNode is under maintenance"));
            }
            if request.provisioning.is_some() {
                actor.require(Permission::InstancesReinstall)?;
            }
            if request.networking.get("interfaces").is_some() {
                actor.require(Permission::InstancesInterfaces)?;
            }
            if request.networking.get("ports").is_some() {
                super::require_port_access(&actor)?;
            }
        }
        let credentials = credentials::lock(&mut tx, node)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        let id = self.inventory.next_id()?;
        let event = |action| Change {
            actor_id: actor.principal.user_id,
            resource: "instance",
            resource_id: id,
            action,
            details: json!({"vnode_id":node.to_string(),"permission":permission as u16}),
        };
        self.inventory
            .record(&mut tx, event("instance.registration_requested"))
            .await?;
        tx.commit().await?;

        let connection = self.connect(&credentials).await?;
        let (remote, name, kind) = match input {
            Registration::New(request) => {
                let payload = request.payload()?;
                request.validate_bridges(&connection).await?;
                super::ports::validate(&connection, &request.networking).await?;
                let result = connection
                    .request(reqwest::Method::POST, "/instances")?
                    .timeout(std::time::Duration::from_secs(90))
                    .json(&payload)
                    .send()
                    .await
                    .map_err(|_| Failure::Unconfirmed)?;
                let result = super::gateway::decode(result, false).await?;
                let remote = result["id"]
                    .as_str()
                    .filter(|s| valid_id(s))
                    .ok_or(Failure::Unconfirmed)?;
                (
                    remote.to_owned(),
                    request.name.trim().to_owned(),
                    Some(request.kind),
                )
            }
            Registration::Existing(import) => {
                if !valid_id(&import.remote_id) {
                    return Err(Error::Validation("Invalid vNode instance ID"));
                }
                let details = connection
                    .request(
                        reqwest::Method::GET,
                        &format!("/instances/{}/details", import.remote_id),
                    )?
                    .send()
                    .await
                    .map_err(|_| Failure::Connection)?;
                let result = super::gateway::decode(details, true).await?;
                if result["id"] != import.remote_id {
                    return Err(Failure::InvalidResponse.into());
                }
                let name = result["name"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&import.remote_id)
                    .chars()
                    .take(100)
                    .collect();
                (
                    import.remote_id,
                    name,
                    result["instance"]["type"].as_str().map(str::to_owned),
                )
            }
        };
        let saved = async {
            let mut tx = self.inventory.pool().begin().await?;
            let current = self.node_in(&mut tx, node).await?;
            if current.endpoint != credentials.endpoint {
                return Err(Error::Conflict(
                    "vNode endpoint changed during registration. Inspect its inventory.",
                ));
            }
            if !instances::insert(&mut tx, id, node, &remote, &name, kind.as_deref()).await? {
                return Err(Error::Conflict("Instance is already registered"));
            }
            self.inventory
                .record(&mut tx, event("instance.registered"))
                .await?;
            tx.commit().await?;
            self.instance(&actor, Scope::Admin, id).await
        }
        .await;
        if saved.is_err() {
            tracing::warn!(node,%remote,"Check vNode inventory before retrying registration");
        }
        Summary::new(saved?, Scope::Admin, actor.principal.user_id)
    }
}
