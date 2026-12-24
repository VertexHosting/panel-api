use super::{Event, InstanceService, Method, Value, is_valid_remote_id, json};
use axum::body::Body;
use futures_util::StreamExt;

pub(super) struct RemoteChange {
    data: Value,
    file_event: Option<Event>,
}

impl RemoteChange {
    pub(super) fn new(instance_id: i64, vnode_id: i64) -> Self {
        Self {
            data: json!({"instance_id": instance_id.to_string(), "vnode_id": vnode_id.to_string()}),
            file_event: None,
        }
    }

    pub(super) fn file_field(&mut self, field: &str, value: &str) {
        match field {
            "path" | "destination" if value.len() <= 4096 => self.data[field] = json!(value),
            "application_id" if is_valid_remote_id(value) => self.data[field] = json!(value),
            _ => {}
        }
    }

    pub(super) fn file_operation(&mut self, request: &Value) {
        for field in ["path", "destination", "application_id"] {
            if let Some(value) = request[field].as_str() {
                self.file_field(field, value);
            }
        }
        self.file_event = match request["action"].as_str() {
            Some("create") => Some(Event::FileCreated),
            Some("mkdir") => Some(Event::FileFolderCreated),
            Some("delete") => Some(Event::FileDeleted),
            Some("copy") => Some(Event::FileCopied),
            Some("move") => Some(Event::FileMoved),
            Some("compress") => Some(Event::FileCompressed),
            Some("extract") => Some(Event::FileExtracted),
            Some("chmod") => Some(Event::FilePermissionsChanged),
            _ => None,
        };
    }

    pub(super) async fn notify(self, service: &InstanceService, event: Event) {
        service
            .webhooks
            .after_remote_change(service.context.pool(), event, self.data)
            .await;
    }

    pub(super) async fn confirm(
        mut self,
        service: &InstanceService,
        method: &Method,
        path: &str,
        response: &Value,
    ) {
        use Event::*;
        let parts: Vec<_> = path.split('/').collect();
        let event = match parts.as_slice() {
            ["start"] => InstanceStarted,
            ["stop"] => InstanceStopped,
            ["force-stop"] => InstanceForceStopped,
            ["resources"] => InstanceResized,
            ["reinstall"] => InstanceReinstallAccepted,
            ["exec"] => InstanceCommandExecuted,
            ["agent", "install"] => InstanceAgentInstalled,
            ["agent", "update"] => InstanceAgentUpdated,
            ["agent", "repair"] => InstanceAgentRepaired,
            ["agent"] => InstanceAgentRemoved,
            ["applications"] => {
                let Some(id) = response["id"].as_str().filter(|id| is_valid_remote_id(id)) else {
                    return;
                };
                self.data["application_id"] = json!(id);
                ApplicationCreated
            }
            ["applications", id, rest @ ..] => {
                self.data["application_id"] = json!(id);
                match (method.as_str(), rest) {
                    ("PUT", []) => ApplicationUpdated,
                    ("DELETE", []) => ApplicationDeleted,
                    ("POST", ["start"]) => ApplicationStarted,
                    ("POST", ["stop"]) => ApplicationStopped,
                    ("POST", ["restart"]) => ApplicationRestarted,
                    ("POST", ["kill"]) => ApplicationKilled,
                    _ => return,
                }
            }
            ["files", "text"] => FileUpdated,
            ["files", "upload"] if response["bytes"].is_u64() => FileUploaded,
            ["files"] if response["state"] == "complete" => {
                let Some(event) = self.file_event else { return };
                event
            }
            ["networking", "interfaces"] => InstanceInterfaceAttached,
            ["networking", "interfaces", _] => InstanceInterfaceDetached,
            ["networking", "ports"] => InstancePortForwarded,
            ["networking", "ports", _] => InstancePortReleased,
            ["backups"] => BackupCreationAccepted,
            ["backups", "slots"] => BackupSlotCreated,
            ["backups", "slots", _] if *method == Method::PUT => BackupSlotUpdated,
            ["backups", "slots", _] => BackupSlotDeleted,
            ["backups", _, "restore"] => BackupRestoreAccepted,
            ["backups", _] => BackupDeleted,
            _ => return,
        };
        self.notify(service, event).await;
    }

    // A streamed response can still fail after HTTP 200. Only the terminal
    // NDJSON frame confirms success. Pass every original chunk on unchanged.
    pub(super) fn file_stream(self, service: &InstanceService, result: reqwest::Response) -> Body {
        let mut pending = self.file_event.map(|event| {
            (
                service.webhooks.clone(),
                service.context.pool().clone(),
                event,
                self.data,
            )
        });
        let mut line = Vec::new();
        Body::from_stream(result.bytes_stream().then(move |chunk| {
            let mut confirmed = None;
            if let Ok(bytes) = &chunk {
                for &byte in bytes {
                    if pending.is_none() {
                        break;
                    }
                    if byte != b'\n' {
                        if line.len() >= 65536 {
                            pending = None;
                            break;
                        }
                        line.push(byte);
                        continue;
                    }
                    if !line.is_empty() {
                        match serde_json::from_slice::<Value>(&line) {
                            Ok(frame)
                                if frame["status"] == 200
                                    && frame["data"]["state"] == "complete" =>
                            {
                                confirmed = pending.take()
                            }
                            Ok(frame) if frame["status"].as_u64().is_some_and(|s| s < 400) => {}
                            _ => pending = None,
                        }
                        line.clear();
                    }
                }
            }
            async move {
                if let Some((publisher, pool, event, data)) = confirmed {
                    publisher.after_remote_change(&pool, event, data).await;
                }
                chunk
            }
        }))
    }
}
