use crate::error::{AppError, AppResult};
use crate::models::UserDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    ManageSystem,
    ManageUsers,
    ManageSites,
    ManageAssets,
    CustodyOperations,
    BomAndRepairs,
    ManageTransfers,
    ApproveTransfers,
    ManageMaintenance,
    CompleteMaintenance,
    ManageAmmo,
    ViewAudit,
    ExportReports,
    ReadInventory,
}

pub const VALID_ROLES: [&str; 6] = [
    "system_admin",
    "site_admin",
    "armorer",
    "quartermaster",
    "auditor",
    "standard_user",
];

pub fn is_valid_role(role: &str) -> bool {
    VALID_ROLES.contains(&role)
}

pub fn has_permission(role: &str, perm: Permission) -> bool {
    match role {
        "system_admin" => true,
        "site_admin" => !matches!(perm, Permission::ManageSystem),
        "armorer" => matches!(
            perm,
            Permission::ManageAssets
                | Permission::CustodyOperations
                | Permission::BomAndRepairs
                | Permission::ManageTransfers
                | Permission::ApproveTransfers
                | Permission::ManageMaintenance
                | Permission::CompleteMaintenance
                | Permission::ManageAmmo
                | Permission::ViewAudit
                | Permission::ExportReports
                | Permission::ReadInventory
        ),
        "quartermaster" => matches!(
            perm,
            Permission::ManageAssets
                | Permission::CustodyOperations
                | Permission::ManageTransfers
                | Permission::ApproveTransfers
                | Permission::ManageMaintenance
                | Permission::CompleteMaintenance
                | Permission::ManageAmmo
                | Permission::ViewAudit
                | Permission::ExportReports
                | Permission::ReadInventory
        ),
        "auditor" => matches!(
            perm,
            Permission::ViewAudit | Permission::ExportReports | Permission::ReadInventory
        ),
        "standard_user" => matches!(
            perm,
            Permission::CompleteMaintenance | Permission::ReadInventory
        ),
        _ => false,
    }
}

pub fn require_permission(user: &UserDto, perm: Permission) -> AppResult<()> {
    if !user.active {
        return Err(AppError::Forbidden("User account is inactive".to_string()));
    }
    if has_permission(&user.role, perm) {
        Ok(())
    } else {
        Err(AppError::Forbidden(format!(
            "Role '{}' does not have permission '{:?}'",
            user.role, perm
        )))
    }
}
