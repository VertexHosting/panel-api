use super::{Scope, authorize, menus::MenuImport, valid_id};
use crate::{
    db::instances::{self, menu_imports},
    permissions::Permission::{self, *},
    response::{ApiError, ApiResponse},
    services::{
        access::Actor,
        context::Error,
        vnodes::{
            VNodeService,
            transport::{Connection, Failure},
        },
    },
};
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::time::Duration;

struct Operation {
    permission: Permission,
    event: &'static str,
}

fn operation(method: &Method, path: &str) -> Result<Operation, ApiError> {
    let parts: Vec<_> = path.split('/').collect();
    let (permission, event) = match (method.as_str(), parts.as_slice()) {
        ("GET", ["status"]) => (InstancesView, "status"),
        ("GET", ["details"]) => (InstancesDetails, "details"),
        ("GET", ["stats"]) => (InstancesStats, "stats"),
        ("POST", ["start"]) => (InstancesStart, "instance.start_requested"),
        ("POST", ["stop"]) => (InstancesStop, "instance.stop_requested"),
        ("DELETE", [""]) => (InstancesDelete, "instance.delete_requested"),
        ("DELETE", ["registration"]) => (InstancesForget, "instance.unregister_requested"),
        ("PATCH", ["resources"]) => (InstancesResources, "instance.resize_requested"),
        ("GET", ["provisioning"]) => (InstancesProvisioning, "provisioning"),
        ("POST", ["reinstall"]) => (InstancesReinstall, "instance.reinstall_requested"),
        ("POST", ["exec"]) => (InstancesExec, "instance.exec_requested"),
        ("GET", ["agent"]) => (InstancesAgentView, "agent"),
        ("POST", ["agent", "install" | "update" | "repair"]) | ("DELETE", ["agent"]) => {
            (InstancesAgentManage, "instance.agent_change_requested")
        }
        ("GET", ["applications"]) => (InstancesAppsView, "apps"),
        ("GET", ["applications", id]) if valid_id(id) => (InstancesAppsView, "app"),
        ("POST", ["applications"]) => (InstancesAppsManage, "instance.app_create_requested"),
        ("PUT" | "DELETE", ["applications", id]) if valid_id(id) => {
            (InstancesAppsManage, "instance.app_change_requested")
        }
        ("POST", ["applications", id, "start" | "stop" | "restart" | "kill"]) if valid_id(id) => {
            (InstancesAppsPower, "instance.app_power_requested")
        }
        ("GET", ["files"] | ["files", "download" | "text"]) => (InstancesFilesRead, "files"),
        ("POST", ["files"]) | ("PUT", ["files", "upload" | "text"]) => {
            (InstancesFilesWrite, "instance.file_change_requested")
        }
        ("GET", ["networking"]) => (InstancesNetworking, "networking"),
        ("POST", ["networking", "interfaces"]) => {
            (InstancesInterfaces, "instance.attach_requested")
        }
        ("POST", ["networking", "ports"]) => (InstancesPorts, "instance.forward_requested"),
        ("DELETE", ["networking", "interfaces", name]) if valid_name(name) => {
            (InstancesInterfaces, "instance.detach_requested")
        }
        ("DELETE", ["networking", "ports", name]) if valid_name(name) => {
            (InstancesPorts, "instance.release_requested")
        }
        _ => return Err(ApiError::NotFound),
    };
    Ok(Operation { permission, event })
}

fn valid_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

impl VNodeService {
    // vNode has separate power endpoints. Check both grants before stopping,
    // then recheck access at each dispatch, including after a long shutdown.
    pub async fn restart(
        &self,
        actor: Actor,
        scope: Scope,
        id: i64,
        request: Request,
    ) -> Result<Response, ApiError> {
        let row = self.instance(&actor, scope, id).await?;
        authorize(&actor, scope, &row, InstancesStart)?;
        self.guest_request(actor.clone(), scope, id, "stop".into(), request, None)
            .await?;
        let mut start = Request::new(Body::empty());
        *start.method_mut() = Method::POST;
        self.guest_request(actor, scope, id, "start".into(), start, None)
            .await
    }

    pub(crate) async fn guest_request(
        &self,
        actor: Actor,
        scope: Scope,
        id: i64,
        path: String,
        request: Request,
        import: Option<MenuImport>,
    ) -> Result<Response, ApiError> {
        let method = request.method().clone();
        let op = operation(&method, &path)?;
        if scope == Scope::Workspace && !crate::permissions::workspaces::supports(op.permission) {
            return Err(ApiError::Forbidden("Administrator access required"));
        }
        let reading = method == Method::GET;
        let (row, node) = if reading {
            let row = self.instance(&actor, scope, id).await?;
            authorize(&actor, scope, &row, op.permission)?;
            let node = self.connect(&self.credentials(row.vnode_id).await?).await?;
            (row, node)
        } else {
            self.dispatch(&actor, scope, id, op.permission, op.event, import.as_ref())
                .await?
        };

        // Only the allowlisted suffix is used. Node, remote ID and credentials
        // always come from the same authorized inventory record.
        let mut target = format!("/instances/{}", row.remote_id);
        if !matches!(path.as_str(), "" | "status" | "registration") {
            target.push('/');
            target.push_str(&path);
        }
        if path == "registration" {
            let result = node
                .request(Method::GET, &target)
                .map_err(ApiError::Node)?
                .send()
                .await
                .map_err(|_| ApiError::Node(Failure::Connection))?;
            if result.status() != StatusCode::NOT_FOUND {
                return Err(ApiError::Conflict(
                    "Only missing vNode records can be unregistered",
                ));
            }
            return self.finish_delete(id).await;
        }
        let mut outgoing = node
            .request(method.clone(), &target)
            .map_err(ApiError::Node)?;
        if path.starts_with("files")
            && let Some(query) = request.uri().query()
        {
            let pairs = url::form_urlencoded::parse(query.as_bytes()).collect::<Vec<_>>();
            outgoing = outgoing.query(&pairs);
        }
        let transfer = matches!(path.as_str(), "files/upload" | "files/download" | "files");
        if path == "files/upload" {
            outgoing = outgoing.body(reqwest::Body::wrap_stream(
                request.into_body().into_data_stream(),
            ));
        } else if !reading && method != Method::DELETE {
            let limit = match path.as_str() {
                "reinstall" => 12 * 1024 * 1024 + 1024,
                "files/text" => 8 * 1024 * 1024,
                _ => 64 * 1024,
            };
            let bytes = to_bytes(request.into_body(), limit)
                .await
                .map_err(|_| ApiError::PayloadTooLarge)?;
            if !bytes.is_empty() {
                let value: Value = serde_json::from_slice(&bytes)
                    .map_err(|_| ApiError::BadRequest("Invalid JSON"))?;
                if !value.is_object() {
                    return Err(ApiError::BadRequest("Expected a JSON object"));
                }
                outgoing = outgoing.json(&value);
            }
        }
        let result = outgoing
            .timeout(Duration::from_secs(if transfer { 1800 } else { 300 }))
            .send()
            .await
            .map_err(|e| {
                ApiError::Node(match (reading, e.is_timeout()) {
                    (true, true) => Failure::Timeout,
                    (true, false) => Failure::Connection,
                    (false, true) => Failure::WriteTimeout,
                    (false, false) => Failure::Unconfirmed,
                })
            })?;
        let status = result.status();
        if status == StatusCode::OK && path == "files/download" {
            let size = result
                .content_length()
                .ok_or(ApiError::Node(Failure::InvalidResponse))?;
            return Ok((
                [
                    (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
                    (header::CONTENT_DISPOSITION, "attachment".to_owned()),
                    (header::CONTENT_LENGTH, size.to_string()),
                ],
                Body::from_stream(result.bytes_stream()),
            )
                .into_response());
        }
        if status == StatusCode::OK
            && path == "files"
            && !reading
            && result
                .headers()
                .get(header::CONTENT_TYPE)
                .is_some_and(|h| h == "application/x-ndjson")
        {
            return Ok((
                [(header::CONTENT_TYPE, "application/x-ndjson")],
                Body::from_stream(result.bytes_stream()),
            )
                .into_response());
        }
        let mut data = decode(result, reading).await?;
        if path.is_empty() {
            if status != StatusCode::NO_CONTENT {
                return Err(ApiError::Node(Failure::Unconfirmed));
            }
            return self.finish_delete(id).await;
        }
        if let Some(import) = import {
            let attempt = data["attempt"]
                .as_str()
                .ok_or(ApiError::Node(Failure::Unconfirmed))?;
            if status != StatusCode::ACCEPTED {
                return Err(ApiError::Node(Failure::Unconfirmed));
            }
            // The reinstall has already started. Do not encourage retrying it if
            // only the panel-side scheduling failed.
            data["menu_import"] = match self
                .queue_menu_import(&actor, scope, id, attempt, import)
                .await
            {
                Ok(()) => json!("pending"),
                Err(error) => {
                    tracing::error!(%error, instance_id = id, "Could not queue blueprint menus");
                    json!("skipped")
                }
            };
        }
        if path == "provisioning"
            && let Some(attempt) = data["attempt"].as_str()
            && let Some(state) = menu_imports::status(self.context.pool(), id, attempt)
                .await
                .map_err(Error::from)?
        {
            data["menu_import"] = json!(state);
        }
        if path == "networking" {
            data = self
                .network_view(row.vnode_id, id, data, scope == Scope::Workspace)
                .await?;
        } else if reading && path == "applications" {
            self.mark_primary(id, &mut data).await?;
        } else if scope == Scope::Workspace && matches!(path.as_str(), "stats" | "status") {
            let fields = data
                .as_object_mut()
                .ok_or(ApiError::Node(Failure::InvalidResponse))?;
            fields.insert("id".into(), json!(id.to_string()));
        }
        Ok(match status {
            StatusCode::CREATED => ApiResponse::created(data),
            StatusCode::ACCEPTED => ApiResponse::accepted(data),
            _ => ApiResponse::ok(data),
        }
        .into_response())
    }

    async fn finish_delete(&self, id: i64) -> Result<Response, ApiError> {
        let mut tx = self.context.pool().begin().await.map_err(Error::from)?;
        instances::remove(&mut tx, id).await.map_err(Error::from)?;
        tx.commit().await.map_err(Error::from)?;
        Ok(ApiResponse::ok(json!({"deleted":true})).into_response())
    }
}

pub(super) async fn decode(response: reqwest::Response, reading: bool) -> Result<Value, Error> {
    let status = response.status();
    match status {
        StatusCode::NO_CONTENT => Ok(json!({"complete":true})),
        StatusCode::OK | StatusCode::CREATED | StatusCode::ACCEPTED => {
            let failure = if reading {
                Failure::InvalidResponse
            } else {
                Failure::Unconfirmed
            };
            Connection::decode::<Value>(response, status)
                .await
                .map_err(|_| failure)?
                .data
                .ok_or(failure.into())
        }
        StatusCode::NOT_FOUND => Err(Error::NotFound("vNode could not find this resource")),
        StatusCode::CONFLICT => Err(Error::Conflict(
            "vNode rejected the change. Check power state, current operations and allocations.",
        )),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => Err(Error::Validation(
            "vNode rejected the settings. Check the supplied values.",
        )),
        StatusCode::PAYLOAD_TOO_LARGE => Err(Error::Validation(
            "The transfer exceeds the vNode size limit",
        )),
        StatusCode::UNAUTHORIZED => Err(Failure::Unauthorized.into()),
        StatusCode::FORBIDDEN => Err(Error::Access(crate::services::access::Error::Forbidden(
            "vNode denied access to this resource",
        ))),
        StatusCode::TOO_MANY_REQUESTS => Err(Error::Busy),
        StatusCode::INSUFFICIENT_STORAGE => {
            Err(Error::Conflict("The guest has insufficient free space"))
        }
        StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => Err(if reading {
            Failure::Timeout
        } else {
            Failure::WriteTimeout
        }
        .into()),
        StatusCode::METHOD_NOT_ALLOWED => Err(Failure::Endpoint.into()),
        _ if reading => Err(Failure::Unavailable.into()),
        _ => Err(Failure::Unconfirmed.into()),
    }
}
