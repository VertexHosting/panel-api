# Workspaces

An instance can belong directly to a user or to one workspace. Administrators
can also keep it unassigned. Each owner manages their workspace and gets the
instance actions granted by their roles under **Own & shared**. Members also
need workspace grants, starting with their accepted invitation.

## Managing access

All routes below use the `/v1` prefix. Send IDs and permission masks as decimal
strings. Workspace names are unique per owner, ignoring case.
Workspace responses include `created_at`, the owner's username in `owner` and
their display name in `owner_name`. Lookup results include both owner fields.
Invitations also include `inviter` and `inviter_name`.

| Method and path | Behavior |
| --- | --- |
| GET /workspaces | List owned and joined workspaces |
| POST /workspaces | Create with `{"name":"Studio"}` and `workspaces.create` |
| GET /workspaces/{id} | Return workspace, grantable mask, visible members and visible overrides |
| PATCH /workspaces/{id} | Rename with `{"name":"Lab"}` |
| DELETE /workspaces/{id} | Owner only, after moving all instances out |
| POST /workspaces/{id}/invitations | Invite with `{"identifier":"@alex","permissions":"0"}` |
| DELETE /workspaces/{id}/invitations/{user} | Revoke by recipient user ID |
| GET /me/workspace-invitations | List received invitations |
| POST /me/workspace-invitations/{invitation} | Accept by invitation ID with `workspaces.join` |
| DELETE /me/workspace-invitations/{invitation} | Decline by invitation ID |
| PUT /workspaces/{id}/members/{user} | Replace base grants with `{"permissions":"0"}` |
| DELETE /workspaces/{id}/members/{user} | Remove the member or leave using your own user ID |
| PUT /workspaces/{id}/members/{user}/instances/{instance} | Replace the override with `{"allowed":"0","denied":"0"}` to restore inheritance |

Use the exact username, @username or email of a verified active account.
Invitations expire in seven days. Only the recipient can accept or decline.
Changing a member's permissions or overrides, removing them or leaving cancels
outstanding invitations they sent in that workspace.

## Permissions

Workspace permission masks are separate from platform roles. To grant several
permissions, combine their bits with OR. For example, compute the decimal
string for visibility and metrics with `((1n << 112n) | (1n << 137n)).toString()`.

| Bits | Actions in bit order |
| --- | --- |
| 112 | View instances and status |
| 116 | Permanently delete instances |
| 117–118 | Start, stop |
| 121–122 | View installer output, reinstall as guest root |
| 123–125 | Run commands, use terminal, follow logs |
| 126–127 | View vNode Agent health, manage vNode Agent |
| 128–131 | View apps and environment, manage apps, control processes, access app consoles |
| 132–134 | Read files, write files, view networking |
| 137 | Read metrics |
| 139 | Rename instances |
| 140–143 | Use and manage instance menus, use and manage application menus |
| 160–165 | Rename the workspace, view members, invite or revoke invitations, edit permissions, remove members, edit instance overrides |
| 178 | Force stop an instance |
| 179–183 | View, create, download, restore and delete backups |

All backup actions need backup visibility. Creating and downloading also
require file read access. Restoring requires file read and write access.
Admins configure backup slots independently of workspace membership.

Base permissions apply to all current and future instances. For each guest,
apply explicit allows, then remove explicit denies. Omitted bits inherit.
Only keep actions that the member's roles also grant under **Own & shared**.
Changing roles preserves the stored workspace grants and overrides. Restoring
a role can make them effective again. Workspace management bits 160–165
remain independent of both role bitfields.
The two masks must be disjoint and can only contain guest actions. Denying
visibility hides the entire guest. Agent, application and file changes require
their corresponding read permission. Managing members requires member visibility.

To share just one guest, invite with `"0"`. After acceptance, allow visibility
and the desired actions on that guest. Treat terminal, commands, file writes
and application management as potential root access. App configuration and
files can contain credentials.

Managers can delegate only permissions they hold across the workspace.
They cannot change their own grants or manage members whose grants exceed
that limit. The owner is separate from the member list and cannot leave.
Delete owned workspaces before deleting the owner account.

## Moving instances

`GET /me/instances` lists all accessible instances. Filter with `?personal=true`
or `?workspace_id=456`. Use `?favorites=true` to list starred instances across
personal and workspace assignments, or combine it with either filter. Each
customer entry includes its effective `permissions` and `can_move`.

Owners can use `PUT /me/instances/{id}` with `{"workspace_id":"456"}` to move
an instance to a workspace they own, or `{"owner_id":"123"}` with their own ID
to take it back. Administrators with `admin.access`, `instances.view` and `instances.assign`
can search by workspace name, ID, owner name or username at `GET /workspaces/lookup?q=studio`
and assign through `PUT /instances/{id}`.

Moving an instance clears its previous overrides. Removing a member clears
their overrides. Revoking panel access leaves any existing guest credentials,
processes and files in place.
