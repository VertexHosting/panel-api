mod create;
mod credentials;
mod model;
pub mod monitoring;
pub mod networking;
mod update;

use crate::{
    extractors::{path::SnowflakePath, permissions::Require, vnode_query::VNodeQuery},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::monitoring::placement_score,
    state::AppState,
};
use axum::extract::State;
use serde::Serialize;

pub use self::credentials::{change_endpoint, maintenance, rewrap, rotate};
pub use self::{
    create::create,
    model::Output,
    update::{delete, update},
};

#[derive(Serialize)]
pub struct ListOutput {
    vnodes: Vec<Output>,
    next_cursor: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesView as u16 }>,
    query: VNodeQuery,
) -> Result<ApiResponse<ListOutput>, ApiError> {
    let records = state
        .services
        .vnodes
        .list(
            query.pagination.before,
            query.pagination.limit + 1,
            query.location_id,
            query.maintenance_mode,
        )
        .await?;
    let more = records.len() as i64 > query.pagination.limit;
    let can_check = access.actor.require(Permission::VNodesHealth).is_ok();
    let can_report = access.actor.require(Permission::VNodesReport).is_ok();
    let mut output = Vec::new();
    for record in records.into_iter().take(query.pagination.limit as usize) {
        let id = record.id;
        let mut node = Output::from(record);
        if (can_check || can_report)
            && let Some(summary) = state
                .services
                .vnodes
                .last_summary(id, node.updated_at)
                .await
        {
            if can_check {
                node.health = Some(summary.health);
            }
            if can_report {
                node.load_score = summary.load_score;
                node.placement_score = placement_score(
                    node.load_score,
                    node.load_offset,
                    node.maintenance_mode
                        || !node.accepts_deployments
                        || !node.location_accepts_deployments,
                );
            }
        }
        output.push(node);
    }
    let records = output;
    let next_cursor = if more {
        records.last().map(|record| record.id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(ListOutput {
        vnodes: records,
        next_cursor,
    }))
}

pub async fn get(
    State(state): State<AppState>,
    _access: Require<{ Permission::VNodesView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Output>, ApiError> {
    let record = state.services.vnodes.get(id).await?;

    Ok(ApiResponse::ok(record.into()))
}
