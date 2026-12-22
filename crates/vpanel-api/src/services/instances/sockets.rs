use super::{InstanceScope, is_valid_remote_id};
use crate::{
    db::instances,
    permissions::Permission::{self, *},
    response::ApiError,
    services::{
        access::Actor, instances::InstanceService, sessions::Principal, vnodes::transport::Failure,
    },
};
use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    http::{Method, StatusCode, header},
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::time::{interval, timeout};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message as Frame,
        handshake::{client::generate_key, derive_accept_key},
        protocol::{Role, WebSocketConfig},
    },
};

struct Access {
    service: InstanceService,
    principal: Principal,
    scope: InstanceScope,
    id: i64,
    permission: Permission,
}

impl Access {
    async fn active(&self) -> Result<bool, ApiError> {
        let mut tx = self
            .service
            .context
            .pool()
            .begin()
            .await
            .map_err(|_| ApiError::Unavailable)?;
        let actor = self
            .service
            .context
            .access
            .reload_actor(&mut tx, &self.principal)
            .await?;
        let owner = self.scope.viewer(&actor)?;
        let row = instances::get_instance(&mut *tx, self.id, owner)
            .await
            .map_err(|_| ApiError::Unavailable)?;
        tx.commit().await.map_err(|_| ApiError::Unavailable)?;
        Ok(row.is_some_and(|r| {
            self.scope
                .require_instance_permission(&actor, &r, self.permission)
                .is_ok()
        }))
    }
}

impl InstanceService {
    pub async fn open_instance_socket(
        &self,
        actor: Actor,
        scope: InstanceScope,
        id: i64,
        path: String,
        query: String,
        upgrade: WebSocketUpgrade,
    ) -> Result<Response, ApiError> {
        let permission = channel(&path).ok_or(ApiError::NotFound)?;
        // The overview auto-connects to application output. Only a terminal opens a root shell.
        let action =
            matches!(permission, InstancesTerminal).then_some("instance.terminal_requested");
        let (row, node) = self
            .prepare_instance_request(&actor, scope, id, permission, action, None)
            .await?;
        let key = generate_key();
        let expected = derive_accept_key(key.as_bytes());
        let target = format!("/instances/{}/{path}", row.remote_id);
        let pairs = url::form_urlencoded::parse(query.as_bytes()).collect::<Vec<_>>();
        let response = node
            .request(Method::GET, &target)
            .map_err(ApiError::Node)?
            .version(reqwest::Version::HTTP_11)
            .query(&pairs)
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::SEC_WEBSOCKET_VERSION, "13")
            .header(header::SEC_WEBSOCKET_KEY, key)
            .send()
            .await
            .map_err(|_| ApiError::Node(Failure::Connection))?;
        if response.status() != StatusCode::SWITCHING_PROTOCOLS
            || response
                .headers()
                .get(header::SEC_WEBSOCKET_ACCEPT)
                .is_none_or(|v| v != expected.as_str())
        {
            return Err(ApiError::Conflict(
                "Console unavailable. Check guest and application state.",
            ));
        }
        let remote = response
            .upgrade()
            .await
            .map_err(|_| ApiError::Node(Failure::Connection))?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(1024 * 1024))
            .max_frame_size(Some(1024 * 1024));
        let socket = WebSocketStream::from_raw_socket(remote, Role::Client, Some(config)).await;
        let access = Access {
            service: self.clone(),
            principal: actor.principal,
            scope,
            id,
            permission,
        };
        Ok(upgrade
            .max_message_size(65536)
            .max_frame_size(65536)
            .on_upgrade(move |client| relay(client, socket, access)))
    }
}

pub fn channel(path: &str) -> Option<Permission> {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["terminal"] => Some(InstancesTerminal),
        ["logs"] => Some(InstancesLogs),
        ["applications", id, "console"] if is_valid_remote_id(id) => Some(InstancesAppsConsole),
        _ => None,
    }
}

async fn relay(
    mut client: WebSocket,
    mut node: WebSocketStream<reqwest::Upgraded>,
    access: Access,
) {
    let mut verify = interval(Duration::from_secs(5));
    let wait = Duration::from_secs(5);
    loop {
        tokio::select! {
            _=verify.tick()=>if !matches!(timeout(wait,access.active()).await,Ok(Ok(true))){break},
            message = client.recv() => {
                let frame = match message {
                    Some(Ok(Message::Binary(data))) => Frame::Binary(data),
                    Some(Ok(Message::Text(text))) => Frame::Text(text.to_string().into()),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    _ => break,
                };
                // A suspension can land between the periodic permission checks.
                if access.scope == InstanceScope::Workspace {
                    let suspended = instances::is_instance_suspended(access.service.context.pool(), access.id);
                    if !matches!(timeout(wait, suspended).await, Ok(Ok(Some(false)))) {
                        break;
                    }
                }
                if !matches!(timeout(wait, node.send(frame)).await, Ok(Ok(()))) {
                    break;
                }
            }
            message=node.next()=>{
                let frame=match message {
                    Some(Ok(Frame::Binary(data)))=>Message::Binary(data),
                    Some(Ok(Frame::Text(text)))=>Message::Text(text.to_string().into()),
                    Some(Ok(Frame::Ping(_)))=>{
                        if !matches!(timeout(wait,node.flush()).await,Ok(Ok(()))){break;}
                        continue;
                    }
                    Some(Ok(Frame::Pong(_)))=>continue,
                    _=>break,
                };
                if !matches!(timeout(wait,client.send(frame)).await,Ok(Ok(()))){break;}
            }
        }
    }
    let _ = timeout(wait, client.send(Message::Close(None))).await;
}
