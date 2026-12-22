use crate::{
    extractors::{
        json::Json,
        pagination::MemberSearch,
        path::{MemberRolePath, SnowflakePath},
        permissions::{Member, Require},
    },
    permissions::{Bitfield, Permission, role::Kind},
    response::{ApiError, ApiResponse},
    services::{
        access::{Grant, MemberAccess},
        roles::{CreateRoleInput, Role, UpdateRoleInput},
    },
    state::AppState,
    types::patch::Patch,
};
use axum::extract::{Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct RoleResponse {
    id: String,
    name: String,
    description: Option<String>,
    color_hex: Option<String>,
    kind: Kind,
    position: i32,
    permissions: Bitfield,
    instance_permissions: Bitfield,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRoleRequest {
    name: String,
    description: Option<String>,
    color_hex: Option<String>,
    #[serde(default)]
    permissions: Bitfield,
    #[serde(default)]
    instance_permissions: Bitfield,
    position: Option<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRoleRequest {
    name: Option<String>,
    #[serde(default)]
    description: Patch<String>,
    #[serde(default)]
    color_hex: Patch<String>,
    permissions: Option<Bitfield>,
    instance_permissions: Option<Bitfield>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveRoleRequest {
    position: i32,
}

#[derive(Serialize)]
pub struct RoleGrantResponse {
    id: String,
    kind: Kind,
    position: i32,
    permissions: Bitfield,
    instance_permissions: Bitfield,
}

#[derive(Serialize)]
pub struct PermissionsResponse {
    user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    panel_api_key_id: Option<String>,
    granted_permissions: Bitfield,
    effective_permissions: Bitfield,
    granted_instance_permissions: Bitfield,
    effective_instance_permissions: Bitfield,
    highest_position: Option<i32>,
    is_owner: bool,
    roles: Vec<RoleGrantResponse>,
}

#[derive(Serialize)]
pub struct RoleMemberResponse {
    user_id: String,
    username: String,
    name: String,
    assigned_by: Option<String>,
    assigned_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct RoleMembersResponse {
    members: Vec<RoleMemberResponse>,
    next_cursor: Option<String>,
}

impl From<Role> for RoleResponse {
    fn from(role: Role) -> Self {
        Self {
            id: role.id.to_string(),
            name: role.name,
            description: role.description,
            color_hex: role.color_hex,
            kind: role.kind,
            position: role.position,
            permissions: role.permissions,
            instance_permissions: role.instance_permissions,
            created_by: role.created_by.map(|id| id.to_string()),
            created_at: role.created_at,
            updated_at: role.updated_at,
        }
    }
}

impl From<MemberAccess> for PermissionsResponse {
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
            roles: access
                .roles
                .into_iter()
                .map(RoleGrantResponse::from)
                .collect(),
        }
    }
}

impl From<Grant> for RoleGrantResponse {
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

pub async fn list_roles(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesView as u16 }>,
) -> Result<ApiResponse<Vec<RoleResponse>>, ApiError> {
    let roles = state.services.roles.list_roles().await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(RoleResponse::from).collect(),
    ))
}

pub async fn get_role(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<RoleResponse>, ApiError> {
    let role = state.services.roles.get_role(id).await?;

    Ok(ApiResponse::ok(role.into()))
}

pub async fn create_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesCreate as u16 }>,
    Json(input): Json<CreateRoleRequest>,
) -> Result<ApiResponse<RoleResponse>, ApiError> {
    let role = state
        .services
        .roles
        .create_role(
            &access.actor.principal,
            CreateRoleInput {
                name: input.name,
                description: input.description,
                color_hex: input.color_hex,
                permissions: input.permissions,
                instance_permissions: input.instance_permissions,
                position: input.position,
            },
        )
        .await?;

    Ok(ApiResponse::created(role.into()))
}

pub async fn update_role(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<UpdateRoleRequest>,
) -> Result<ApiResponse<RoleResponse>, ApiError> {
    let role = state
        .services
        .roles
        .update_role(
            &actor.principal,
            id,
            UpdateRoleInput {
                name: input.name,
                description: input.description,
                color_hex: input.color_hex,
                permissions: input.permissions,
                instance_permissions: input.instance_permissions,
            },
        )
        .await?;

    Ok(ApiResponse::ok(role.into()))
}

pub async fn move_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesReorder as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<MoveRoleRequest>,
) -> Result<ApiResponse<RoleResponse>, ApiError> {
    let role = state
        .services
        .roles
        .move_role(&access.actor.principal, id, input.position)
        .await?;

    Ok(ApiResponse::ok(role.into()))
}

pub async fn delete_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .delete_role(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("Role deleted"))
}

pub async fn get_my_permissions(Member(actor): Member) -> ApiResponse<PermissionsResponse> {
    let mut output = PermissionsResponse::from(actor.access);
    output.panel_api_key_id = actor.principal.panel_key_id().map(|id| id.to_string());
    ApiResponse::ok(output)
}

pub async fn list_my_roles(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<RoleResponse>>, ApiError> {
    let roles = state
        .services
        .roles
        .list_user_roles(actor.principal.session()?.user_id)
        .await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(RoleResponse::from).collect(),
    ))
}

pub async fn list_user_roles(
    State(state): State<AppState>,
    _access: Require<{ Permission::MembersViewRoles as u16 }>,
    SnowflakePath(user_id): SnowflakePath,
) -> Result<ApiResponse<Vec<RoleResponse>>, ApiError> {
    let roles = state.services.roles.list_user_roles(user_id).await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(RoleResponse::from).collect(),
    ))
}

pub async fn get_user_permissions(
    State(state): State<AppState>,
    _access: Require<{ Permission::MembersViewPermissions as u16 }>,
    SnowflakePath(user_id): SnowflakePath,
) -> Result<ApiResponse<PermissionsResponse>, ApiError> {
    let permissions = state.services.access.get_member_access(user_id).await?;

    Ok(ApiResponse::ok(permissions.into()))
}

pub async fn list_role_members(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesViewMembers as u16 }>,
    SnowflakePath(role_id): SnowflakePath,
    input: Result<Query<MemberSearch>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<RoleMembersResponse>, ApiError> {
    let Query(input) = input.map_err(|_| ApiError::BadRequest("Invalid member search"))?;
    let (pagination, search) = input.parse()?;
    let members = state
        .services
        .roles
        .list_role_members(role_id, pagination.before, pagination.limit + 1, search)
        .await?;
    let more = members.len() as i64 > pagination.limit;

    let members: Vec<_> = members
        .into_iter()
        .take(pagination.limit as usize)
        .map(|member| RoleMemberResponse {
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

    Ok(ApiResponse::ok(RoleMembersResponse {
        members,
        next_cursor,
    }))
}

pub async fn assign_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesAssign as u16 }>,
    path: MemberRolePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .assign_role(&access.actor.principal, path.user_id, path.role_id)
        .await?;

    Ok(ApiResponse::ok("Role assigned"))
}

pub async fn revoke_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesRevoke as u16 }>,
    path: MemberRolePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .revoke_role(&access.actor.principal, path.user_id, path.role_id)
        .await?;

    Ok(ApiResponse::ok("Role revoked"))
}
