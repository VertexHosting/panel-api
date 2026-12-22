use crate::{
    extractors::permissions::Require,
    permissions::{Permission, catalog},
    response::ApiResponse,
};

pub async fn list_permissions(
    _access: Require<{ Permission::PermissionsViewCatalog as u16 }>,
) -> ApiResponse<Vec<catalog::PermissionResponse>> {
    ApiResponse::ok(
        catalog::ALL
            .iter()
            .map(catalog::Definition::to_response)
            .collect(),
    )
}
