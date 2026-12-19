pub(crate) mod placement;

use super::{Scope, Summary, menus::DefaultMenus, name, valid_id};
use crate::types::id::Snowflake;
use crate::{
    db::{instances, vnodes::credentials},
    permissions::Permission,
    services::{
        access::Actor,
        context::{Change, Error},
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
    vnode_id: Option<Snowflake>,
    location_id: Option<Snowflake>,
    expected_vnode_id: Option<Snowflake>,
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
    #[serde(skip)]
    pub(crate) menus: DefaultMenus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    remote_id: String,
    name: String,
}

pub enum Registration {
    New(Box<Create>),
    Existing(Import),
}

impl Create {
    fn authorize(&self, actor: &Actor) -> Result<(), Error> {
        actor.require(Permission::AdminAccess)?;
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::InstancesCreate)?;
        actor.require(Permission::VNodesView)?;
        if self.location_id.is_some() {
            actor.require(Permission::LocationsView)?;
            actor.require(Permission::VNodesReport)?;
        }
        if self.provisioning.is_some() {
            actor.require(Permission::InstancesReinstall)?;
        }
        self.menus.authorize(actor)?;
        if self.networking.get("interfaces").is_some() {
            actor.require(Permission::InstancesInterfaces)?;
        }
        if self.networking.get("ports").is_some() {
            super::require_port_access(actor)?;
        }
        Ok(())
    }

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

    fn validate(&self) -> Result<(), Error> {
        if !matches!(self.kind.as_str(), "container" | "virtual-machine")
            || self.image.is_empty()
            || self.image.len() > 128
            || !self
                .image
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
            || !self.networking.is_object()
        {
            return Err(Error::Validation(
                "Check the instance image, type and networking",
            ));
        }
        Ok(())
    }

    // Construct the Incus input here. Never forward arbitrary profiles, raw
    // configuration, image servers or host device paths from the browser.
    fn payload(&self) -> Value {
        json!({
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
        })
    }
}

impl VNodeService {
    pub async fn register_instance(
        &self,
        actor: Actor,
        path_node: Option<i64>,
        mut input: Registration,
    ) -> Result<Summary, Error> {
        let (permission, requested_name) = match &input {
            Registration::New(request) => (Permission::InstancesCreate, &request.name),
            Registration::Existing(import) => (Permission::InstancesImport, &import.name),
        };
        let name = name::validate(requested_name)?.to_owned();

        let mut placement = None;
        let node = match &mut input {
            Registration::Existing(_) => {
                path_node.ok_or(Error::Validation("Choose a vNode to import from"))?
            }
            Registration::New(request) => {
                request.authorize(&actor)?;
                request.validate()?;
                match (
                    path_node,
                    &request.vnode_id,
                    &request.location_id,
                    &request.expected_vnode_id,
                ) {
                    (Some(id), None, None, None) => id,
                    (None, Some(id), None, None) => id.0,
                    (None, None, Some(_), _) => {
                        let mut selected = self.select_placement(request).await?;
                        let id = selected.node.id;
                        request.networking = selected.take_networking();
                        placement = Some(selected);
                        id
                    }
                    _ => return Err(Error::Validation("Choose either a vNode or a location")),
                }
            }
        };

        // Ranking is read-only. Recheck permissions and claim the selected node
        // in a short transaction before sending a single create request.
        let (mut tx, actor) = self.context.begin(&actor.principal, permission).await?;
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::VNodesView)?;
        let id = self.context.next_id()?;
        let vnode = self.node_in(&mut tx, node).await?;
        if let Registration::New(request) = &input {
            if vnode.maintenance_mode {
                return Err(Error::Conflict("This vNode is under maintenance"));
            }
            if !vnode.location_accepts_deployments {
                return Err(Error::Conflict(
                    "New deployments are paused for this location",
                ));
            }
            if !vnode.accepts_deployments {
                return Err(Error::Conflict("New deployments are paused for this vNode"));
            }
            request.authorize(&actor)?;
            if let Some(selected) = &placement {
                selected.reserve(&mut tx, &vnode, id).await?;
            }
        }
        let credentials = credentials::lock(&mut tx, node)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        let event = |action| Change {
            actor: actor.principal,
            resource: "instance",
            resource_id: id,
            action,
            details: json!({
                "vnode_id":node.to_string(), "permission":permission as u16,
                "placement":placement.as_ref().map(|p|json!({
                    "location_id":p.node.location_id.to_string(), "score":p.score
                }))
            }),
        };
        self.context
            .record(&mut tx, event("instance.registration_requested"))
            .await?;
        tx.commit().await?;

        let preflight = async {
            let connection = self.connect(&credentials).await?;
            if let Registration::New(request) = &input {
                request.validate_bridges(&connection).await?;
                super::ports::validate(&connection, &request.networking).await?;
            }
            Ok::<_, Error>(connection)
        }
        .await;
        // A preflight failure is the only point where we can still prove
        // that no create request was sent to vNode.
        if preflight.is_err() && placement.is_some() {
            crate::db::vnodes::placement::release(self.context.pool(), node, id).await?;
        }
        let connection = preflight?;
        let (remote, kind, menus) = match input {
            Registration::New(request) => {
                let payload = request.payload();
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
                (remote.to_owned(), Some(request.kind), request.menus)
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
                (
                    import.remote_id,
                    result["instance"]["type"].as_str().map(str::to_owned),
                    DefaultMenus::default(),
                )
            }
        };
        let saved = async {
            let mut tx = self.context.pool().begin().await?;
            let current = self.node_in(&mut tx, node).await?;
            if current.endpoint != credentials.endpoint {
                return Err(Error::Conflict(
                    "vNode endpoint changed during registration. Inspect its inventory.",
                ));
            }
            if !instances::insert(&mut tx, id, node, &remote, &name, kind.as_deref()).await? {
                return Err(Error::Conflict("Instance is already registered"));
            }
            menus
                .insert(&self.context, &mut tx, id, &remote, actor.principal)
                .await?;
            self.context
                .record(&mut tx, event("instance.registered"))
                .await?;
            tx.commit().await?;
            self.instance(&actor, Scope::Admin, id).await
        }
        .await;
        if saved.is_err() {
            tracing::warn!(node,%remote,"Check vNode inventory before retrying registration");
        }
        Summary::new(saved?, Scope::Admin, &actor)
    }
}
