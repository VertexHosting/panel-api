use crate::{
    db::vnodes::{
        self,
        aliases::{self, Aliases},
    },
    permissions::Permission,
    services::{
        inventory::{Change, Error},
        sessions::Principal,
        vnodes::{VNodeService, metrics::PortPool},
    },
};
use serde::Deserialize;
use serde_json::json;
use std::net::IpAddr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AliasInput {
    listen_address: IpAddr,
    public_address: String,
}

fn usable(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_multicast()
        && !matches!(ip, IpAddr::V4(v4) if v4.is_broadcast())
}

fn public_address(input: &AliasInput) -> Result<Option<String>, Error> {
    let listen = input.listen_address;
    if !usable(listen) || listen != listen.to_canonical() {
        return Err(Error::Validation("Enter a specific vNode listen IP"));
    }

    let value = input.public_address.trim();
    if value.is_empty() {
        return Ok(None);
    }

    if let Ok(ip) = value.parse::<IpAddr>() {
        if !usable(ip) || ip.to_canonical().is_ipv4() != listen.is_ipv4() {
            return Err(Error::Validation(
                "Use a public IP in the same address family",
            ));
        }
        return Ok((ip != listen).then(|| ip.to_string()));
    }

    let valid = value.len() <= 253
        && value.contains('.')
        && value
            .rsplit('.')
            .next()
            .is_some_and(|suffix| suffix.bytes().any(|b| b.is_ascii_alphabetic()))
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    if !valid {
        return Err(Error::Validation(
            "Enter an IP or hostname without a scheme, port or path",
        ));
    }

    Ok(Some(value.to_ascii_lowercase()))
}

impl VNodeService {
    pub async fn allocation_aliases(&self, id: i64) -> Result<Aliases, Error> {
        Ok(aliases::list(self.inventory.pool(), id).await?)
    }

    pub async fn apply_pool_aliases(&self, id: i64, pools: &mut [PortPool]) -> Result<(), Error> {
        if !pools.is_empty() {
            let aliases = self.allocation_aliases(id).await?;
            for pool in pools {
                pool.public_address = aliases.get(&pool.listen_address).cloned();
            }
        }
        Ok(())
    }

    pub async fn set_allocation_alias(
        &self,
        principal: &Principal,
        id: i64,
        input: AliasInput,
    ) -> Result<(), Error> {
        let listen = input.listen_address.to_string();
        let public = public_address(&input)?;
        let (mut tx, actor) = self
            .inventory
            .begin(principal, Permission::VNodesManageAllocationAliases)
            .await?;
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::VNodesNetworking)?;
        vnodes::lock(&mut tx, id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;

        aliases::set(&mut tx, id, &listen, public.as_deref()).await?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: principal.user_id,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.allocation_alias_changed",
                    details: json!({"listen_address": listen, "public_address": public}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
