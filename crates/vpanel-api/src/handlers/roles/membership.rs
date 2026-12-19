use super::Output;
use crate::{
    extractors::{
        pagination::MemberSearch,
        path::{MemberRolePath, SnowflakePath},
        permissions::{Member, Require},
    },
    permissions::{Bitfield, Permission, role::Kind},
    response::{ApiError, ApiResponse},
    services::access::{Grant, MemberAccess},
    state::AppState,
};
use axum::extract::{Query, State};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct GrantOutput {
    id: String,
    kind: Kind,
    position: i32,
    permissions: Bitfield,
    instance_permissions: Bitfield,
}

#[derive(Serialize)]
pub struct PermissionsOutput {
    user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    panel_api_key_id: Option<String>,
    granted_permissions: Bitfield,
    effective_permissions: Bitfield,
    granted_instance_permissions: Bitfield,
    effective_instance_permissions: Bitfield,
    highest_position: Option<i32>,
    is_owner: bool,
    roles: Vec<GrantOutput>,
}

#[derive(Serialize)]
pub struct MemberOutput {
    user_id: String,
    username: String,
    name: String,
    assigned_by: Option<String>,
    assigned_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct MembersOutput {
    members: Vec<MemberOutput>,
    next_cursor: Option<String>,
}

impl From<MemberAccess> for PermissionsOutput {
    fn from(access: MemberAccess) -> Self {
        Self {
            user_id: access.user_id.map(|id| id.to_string()),
            panel_api_key_id: None,
            granted_permissions: access.granted,
            effective_permissions: access.effective,
            granted_instance_permissions: access.granted_instances,
            effective_instance_permissions: access.effective_instances,
            highest_position: access.user_id.map(|_| access.highest_position),
            is_owner: access.is_owner,
            roles: access.roles.into_iter().map(GrantOutput::from).collect(),
        }
    }
}

impl From<Grant> for GrantOutput {
    fn from(grant: Grant) -> Self {
        Self {
            id: grant.id.to_string(),
            kind: grant.kind,
            position: grant.position,
            permissions: grant.permissions,
            instance_permissions: grant.instance_permissions,
        }
    }
}

pub async fn own_permissions(Member(actor): Member) -> ApiResponse<PermissionsOutput> {
    let mut output = PermissionsOutput::from(actor.access);
    output.panel_api_key_id = actor.principal.panel_key_id().map(|id| id.to_string());
    ApiResponse::ok(output)
}

pub async fn own_roles(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Output>>, ApiError> {
    let roles = state
        .services
        .roles
        .member_roles(actor.principal.session()?.user_id)
        .await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(Output::from).collect(),
    ))
}

pub async fn member_roles(
    State(state): State<AppState>,
    _access: Require<{ Permission::MembersViewRoles as u16 }>,
    SnowflakePath(user_id): SnowflakePath,
) -> Result<ApiResponse<Vec<Output>>, ApiError> {
    let roles = state.services.roles.member_roles(user_id).await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(Output::from).collect(),
    ))
}

pub async fn member_permissions(
    State(state): State<AppState>,
    _access: Require<{ Permission::MembersViewPermissions as u16 }>,
    SnowflakePath(user_id): SnowflakePath,
) -> Result<ApiResponse<PermissionsOutput>, ApiError> {
    let permissions = state.services.access.member(user_id).await?;

    Ok(ApiResponse::ok(permissions.into()))
}

pub async fn members(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesViewMembers as u16 }>,
    SnowflakePath(role_id): SnowflakePath,
    input: Result<Query<MemberSearch>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<MembersOutput>, ApiError> {
    let Query(input) = input.map_err(|_| ApiError::BadRequest("Invalid member search"))?;
    let (pagination, search) = input.parse()?;
    let members = state
        .services
        .roles
        .members(role_id, pagination.before, pagination.limit + 1, search)
        .await?;
    let more = members.len() as i64 > pagination.limit;

    let members: Vec<_> = members
        .into_iter()
        .take(pagination.limit as usize)
        .map(|member| MemberOutput {
            user_id: member.user_id.to_string(),
            username: member.username,
            name: member.name,
            assigned_by: member.assigned_by.map(|id| id.to_string()),
            assigned_at: member.assigned_at,
        })
        .collect();

    let next_cursor = if more {
        members.last().map(|member| member.user_id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(MembersOutput {
        members,
        next_cursor,
    }))
}

pub async fn assign(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesAssign as u16 }>,
    path: MemberRolePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .assign(&access.actor.principal, path.user_id, path.role_id)
        .await?;

    Ok(ApiResponse::ok("Role assigned"))
}

pub async fn revoke(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesRevoke as u16 }>,
    path: MemberRolePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .revoke(&access.actor.principal, path.user_id, path.role_id)
        .await?;

    Ok(ApiResponse::ok("Role revoked"))
}
