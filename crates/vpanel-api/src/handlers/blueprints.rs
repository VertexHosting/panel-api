pub mod editor;

use super::instances::blueprint;
use crate::{
    db::blueprints::Summary,
    extractors::{pagination::Pagination, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::{
    extract::{Query, Request, State, rejection::QueryRejection},
    http::header,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

type Viewer = Require<{ Permission::BlueprintsView as u16 }>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    before: Option<String>,
    limit: Option<i64>,
    q: Option<String>,
}

#[derive(Serialize)]
pub struct Directory {
    blueprints: Vec<Summary>,
    next_cursor: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    _: Viewer,
    query: Result<Query<Search>, QueryRejection>,
) -> Result<ApiResponse<Directory>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::BadRequest("Invalid blueprint search"))?;
    let page = Pagination::new(query.before.as_deref(), query.limit)?;
    let search = query.q.as_deref().unwrap_or("").trim();
    if search.chars().count() > 255 {
        return Err(ApiError::BadRequest(
            "Search must be at most 255 characters",
        ));
    }

    let mut blueprints = state
        .services
        .blueprints
        .list(page.before, page.limit + 1, search)
        .await?;
    let next_cursor = if blueprints.len() as i64 > page.limit {
        blueprints.pop();
        blueprints.last().map(|item| item.id.clone())
    } else {
        None
    };
    Ok(ApiResponse::ok(Directory {
        blueprints,
        next_cursor,
    }))
}

pub async fn upload(
    State(state): State<AppState>,
    viewer: Viewer,
    request: Request,
) -> Result<ApiResponse<Summary>, ApiError> {
    viewer.actor.require(Permission::BlueprintsUpload)?;
    let (info, filename, package) = blueprint::for_storage(request).await?;
    let item = state
        .services
        .blueprints
        .save(&viewer.actor.principal, &info, &filename, &package)
        .await?;
    Ok(ApiResponse::created(item))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    expected_sha256: String,
}

pub async fn replace(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
    revision: Result<Query<Revision>, QueryRejection>,
    request: Request,
) -> Result<ApiResponse<Summary>, ApiError> {
    viewer.actor.require(Permission::BlueprintsUpdate)?;
    viewer.actor.require(Permission::BlueprintsDownload)?;
    viewer.actor.require(Permission::BlueprintsUpload)?;
    let Query(revision) =
        revision.map_err(|_| ApiError::BadRequest("Provide the original package checksum"))?;
    if revision.expected_sha256.len() != 64
        || !revision
            .expected_sha256
            .bytes()
            .all(|c| c.is_ascii_hexdigit())
    {
        return Err(ApiError::BadRequest("Invalid package checksum"));
    }

    let (info, filename, package) = blueprint::for_storage(request).await?;
    let item = state
        .services
        .blueprints
        .replace(
            &viewer.actor.principal,
            id,
            &revision.expected_sha256,
            &info,
            &filename,
            &package,
        )
        .await?;
    Ok(ApiResponse::ok(item))
}

pub async fn preview(
    State(state): State<AppState>,
    _: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Value>, ApiError> {
    Ok(ApiResponse::ok(
        blueprint::preview(&state.services.blueprints, id).await?,
    ))
}

pub async fn download(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    viewer.actor.require(Permission::BlueprintsDownload)?;
    let file = state.services.blueprints.file(id).await?;
    let filename = url::form_urlencoded::byte_serialize(file.filename.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let disposition =
        format!("attachment; filename=\"blueprint.vbp\"; filename*=UTF-8''{filename}");
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        file.package,
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .blueprints
        .delete(&viewer.actor.principal, id)
        .await?;
    Ok(ApiResponse::ok(()))
}
