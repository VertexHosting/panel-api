mod notifications;

use self::notifications::RemoteChange;
use super::{InstanceScope, is_valid_remote_id, menus::MenuImport};
use crate::webhooks::events::Event;
use crate::{
    db::instances::{self, menu_imports},
    permissions::Permission::{self, *},
    response::{ApiError, ApiResponse},
    services::{
        access::Actor,
        context::ServiceError,
        instances::InstanceService,
        vnodes::transport::{Connection, Failure},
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

struct InstanceOperation {
    permission: Permission,
    event: &'static str,
}

impl InstanceOperation {
    fn from_request(method: &Method, path: &str) -> Result<Self, ApiError> {
        let parts: Vec<_> = path.split('/').collect();
        let (permission, event) = match (method.as_str(), parts.as_slice()) {
            ("GET", ["status"]) => (InstancesView, "status"),
            ("GET", ["details"]) => (InstancesDetails, "details"),
            ("GET", ["stats"]) => (InstancesStats, "stats"),
            ("GET", ["backups"]) => (InstancesBackupsView, "backups"),
            ("POST", ["backups"]) => (InstancesBackupsCreate, "instance.backup_requested"),
            ("POST", ["backups", "slots"]) => (
                InstancesBackupSlots,
                "instance.backup_slot_create_requested",
            ),
            ("PUT", ["backups", "slots", slot]) if is_valid_remote_id(slot) => (
                InstancesBackupSlots,
                "instance.backup_slot_update_requested",
            ),
            ("DELETE", ["backups", "slots", slot]) if is_valid_remote_id(slot) => (
                InstancesBackupSlots,
                "instance.backup_slot_delete_requested",
            ),
            ("GET", ["backups", key, "download"]) if is_valid_remote_id(key) => (
                InstancesBackupsDownload,
                "instance.backup_download_requested",
            ),
            ("POST", ["backups", key, "restore"]) if is_valid_remote_id(key) => {
                (InstancesBackupsRestore, "instance.backup_restore_requested")
            }
            ("DELETE", ["backups", key]) if is_valid_remote_id(key) => {
                (InstancesBackupsDelete, "instance.backup_delete_requested")
            }
            ("POST", ["start"]) => (InstancesStart, "instance.start_requested"),
            ("POST", ["stop"]) => (InstancesStop, "instance.stop_requested"),
            ("POST", ["force-stop"]) => (InstancesForceStop, "instance.force_stop_requested"),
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
            ("GET", ["applications", id]) if is_valid_remote_id(id) => (InstancesAppsView, "app"),
            ("POST", ["applications"]) => (InstancesAppsManage, "instance.app_create_requested"),
            ("PUT" | "DELETE", ["applications", id]) if is_valid_remote_id(id) => {
                (InstancesAppsManage, "instance.app_change_requested")
            }
            ("POST", ["applications", id, "start" | "stop" | "restart" | "kill"])
                if is_valid_remote_id(id) =>
            {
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
        Ok(Self { permission, event })
    }
}

impl InstanceService {
    // vNode has separate power endpoints. Check both grants before stopping,
    // then recheck access at each dispatch, including after a long shutdown.
    pub async fn restart_instance(
        &self,
        actor: Actor,
        scope: InstanceScope,
        id: i64,
        request: Request,
    ) -> Result<Response, ApiError> {
        let row = self.get_instance(&actor, scope, id).await?;
        scope.require_instance_permission(&actor, &row, InstancesStart)?;
        self.forward_instance_request(actor.clone(), scope, id, "stop".into(), request, None)
            .await?;
        let mut start = Request::new(Body::empty());
        *start.method_mut() = Method::POST;
        let response = self
            .forward_instance_request(actor, scope, id, "start".into(), start, None)
            .await?;
        self.webhooks
            .after_remote_change(
                self.context.pool(),
                Event::InstanceRestarted,
                json!({
                    "instance_id": id.to_string(), "vnode_id": row.vnode_id.to_string()
                }),
            )
            .await;
        Ok(response)
    }

    pub(crate) async fn forward_instance_request(
        &self,
        actor: Actor,
        scope: InstanceScope,
        id: i64,
        path: String,
        request: Request,
        import: Option<MenuImport>,
    ) -> Result<Response, ApiError> {
        let method = request.method().clone();
        let op = InstanceOperation::from_request(&method, &path)?;
        if scope == InstanceScope::Workspace
            && !crate::permissions::workspaces::supports(op.permission)
        {
            return Err(ApiError::Forbidden("Administrator access required"));
        }
        let reading = method == Method::GET;
        // Downloading a historical archive is sensitive. Audit it with the other changes.
        let backup_download = matches!(op.permission, InstancesBackupsDownload);
        let (row, node) = if reading && !backup_download {
            let row = self.get_instance(&actor, scope, id).await?;
            scope.require_instance_permission(&actor, &row, op.permission)?;
            let node = self
                .vnodes
                .connect(&self.vnodes.credentials(row.vnode_id).await?)
                .await?;
            (row, node)
        } else {
            self.prepare_instance_request(
                &actor,
                scope,
                id,
                op.permission,
                Some(op.event),
                import.as_ref(),
            )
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
            return self
                .finish_delete(id, row.vnode_id, Event::InstanceUnregistered)
                .await;
        }
        let mut change = RemoteChange::new(id, row.vnode_id);
        let mut outgoing = node
            .request(method.clone(), &target)
            .map_err(ApiError::Node)?;
        if path.starts_with("files")
            && let Some(query) = request.uri().query()
        {
            let pairs = url::form_urlencoded::parse(query.as_bytes()).collect::<Vec<_>>();
            if !reading && path != "files" {
                for (field, value) in &pairs {
                    change.file_field(field, value);
                }
            }
            outgoing = outgoing.query(&pairs);
        }
        let transfer =
            backup_download || matches!(path.as_str(), "files/upload" | "files/download" | "files");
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
                if path == "files" {
                    change.file_operation(&value);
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
        if path.is_empty() && status == StatusCode::CONFLICT {
            let reason = Connection::decode::<Value>(result, status)
                .await
                .ok()
                .and_then(|v| v.data);
            return Err(ApiError::Conflict(
                if reason.as_ref().and_then(|data| data["reason"].as_str())
                    == Some("backups_present")
                {
                    "Download any backups you want to keep, then delete them before deleting this instance."
                } else {
                    "Stop the instance and wait for any active operations before deleting it."
                },
            ));
        }
        if path == "backups" || path.starts_with("backups/") {
            backup_status(&method, &path, status)?;
        }
        if path == "force-stop" {
            if matches!(
                status,
                StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
            ) {
                return Err(ApiError::ResourceNotFound(
                    "Check that the instance exists and the installed vNode version supports force stop.",
                ));
            }
            if status.is_success() && status != StatusCode::NO_CONTENT {
                return Err(ApiError::Node(Failure::Unconfirmed));
            }
        }
        if status == StatusCode::OK && (path == "files/download" || backup_download) {
            if backup_download
                && !result
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|h| h == "application/gzip")
            {
                return Err(ApiError::Node(Failure::InvalidResponse));
            }
            let size = result
                .content_length()
                .ok_or(ApiError::Node(Failure::InvalidResponse))?;
            let disposition = if backup_download {
                change.notify(self, Event::BackupDownloadStarted).await;
                let key = path.split('/').nth(1).ok_or(ApiError::NotFound)?;
                format!("attachment; filename=backup-{key}.tar.gz")
            } else {
                "attachment".to_owned()
            };
            return Ok((
                [
                    (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
                    (header::CONTENT_DISPOSITION, disposition),
                    (header::CACHE_CONTROL, "private, no-store".to_owned()),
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
                change.file_stream(self, result),
            )
                .into_response());
        }
        let mut data = decode(result, reading).await?;
        if path.is_empty() {
            if status != StatusCode::NO_CONTENT {
                return Err(ApiError::Node(Failure::Unconfirmed));
            }
            return self
                .finish_delete(id, row.vnode_id, Event::InstanceDeleted)
                .await;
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
        if !reading {
            change.confirm(self, &method, &path, &data).await;
        }
        if path == "provisioning"
            && let Some(attempt) = data["attempt"].as_str()
            && let Some(state) =
                menu_imports::get_menu_import_status(self.context.pool(), id, attempt)
                    .await
                    .map_err(ServiceError::from)?
        {
            data["menu_import"] = json!(state);
        }
        if path == "networking" {
            data = self
                .vnodes
                .network_view(row.vnode_id, id, data, scope == InstanceScope::Workspace)
                .await?;
        } else if reading && path == "applications" {
            self.mark_primary_application_in_response(id, &mut data)
                .await?;
        } else if scope == InstanceScope::Workspace && matches!(path.as_str(), "stats" | "status") {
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

    async fn finish_delete(
        &self,
        id: i64,
        vnode_id: i64,
        event: Event,
    ) -> Result<Response, ApiError> {
        let mut tx = self
            .context
            .pool()
            .begin()
            .await
            .map_err(ServiceError::from)?;
        if instances::remove_instance(&mut tx, id)
            .await
            .map_err(ServiceError::from)?
        {
            self.webhooks
                .instance_event(&mut tx, event, id, vnode_id)
                .await
                .map_err(ServiceError::from)?;
        }
        tx.commit().await.map_err(ServiceError::from)?;
        Ok(ApiResponse::ok(json!({"deleted":true})).into_response())
    }
}

pub(super) async fn decode(
    response: reqwest::Response,
    reading: bool,
) -> Result<Value, ServiceError> {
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
        StatusCode::NOT_FOUND => Err(ServiceError::NotFound("vNode could not find this resource")),
        StatusCode::CONFLICT => Err(ServiceError::Conflict(
            "vNode rejected the change. Check power state, current operations and allocations.",
        )),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => Err(
            ServiceError::Validation("vNode rejected the settings. Check the supplied values."),
        ),
        StatusCode::PAYLOAD_TOO_LARGE => Err(ServiceError::Validation(
            "The transfer exceeds the vNode size limit",
        )),
        StatusCode::UNAUTHORIZED => Err(Failure::Unauthorized.into()),
        StatusCode::FORBIDDEN => Err(ServiceError::Access(
            crate::services::access::AccessError::Forbidden("vNode denied access to this resource"),
        )),
        StatusCode::TOO_MANY_REQUESTS => Err(ServiceError::Busy),
        StatusCode::INSUFFICIENT_STORAGE => Err(ServiceError::Conflict(
            "The guest has insufficient free space",
        )),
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

fn valid_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn backup_status(method: &Method, path: &str, status: StatusCode) -> Result<(), ApiError> {
    use StatusCode as S;
    match status {
        S::NOT_FOUND | S::METHOD_NOT_ALLOWED => {
            return Err(ApiError::ResourceNotFound(
                "Backup unavailable. Check that the instance and backup exist and vNode supports backups.",
            ));
        }
        S::CONFLICT if path.starts_with("backups/slots") => {
            return Err(ApiError::Conflict(
                "Only empty slots can be changed. Each instance can have up to 100 slots.",
            ));
        }
        S::CONFLICT => {
            return Err(ApiError::Conflict(
                "Check the slot and wait for active jobs to finish. Creating or restoring a backup needs a running instance.",
            ));
        }
        S::BAD_REQUEST | S::UNPROCESSABLE_ENTITY => {
            return Err(ApiError::BadRequest(
                "Check the backup name, size and file selection.",
            ));
        }
        S::INTERNAL_SERVER_ERROR | S::SERVICE_UNAVAILABLE => {
            return Err(ApiError::Conflict(
                "vNode could not access the backup. Check backup storage on the node.",
            ));
        }
        _ => {}
    }
    let expected = match (method.as_str(), path) {
        ("POST", "backups/slots") => S::CREATED,
        ("POST", _) => S::ACCEPTED,
        ("DELETE", _) => S::NO_CONTENT,
        _ => S::OK,
    };
    if status.is_success() && status != expected {
        return Err(ApiError::Node(Failure::Unconfirmed));
    }
    Ok(())
}
