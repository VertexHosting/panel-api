use super::{VNodeService, token_context};
use crate::{
    db::vnodes::credentials,
    services::context::{ServiceError, validation::private_address},
};
use reqwest::{Client, Method, Response, StatusCode, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{net::IpAddr, time::Duration};
use tokio::{net::lookup_host, time::timeout};
use url::{Host, Url};
use zeroize::Zeroizing;

const MAX_BODY: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    #[error("Could not resolve the vNode address")]
    Dns,
    #[error("The vNode address is not allowed")]
    Address,
    #[error("Could not connect to vNode or verify its TLS certificate")]
    Connection,
    #[error("The vNode request timed out")]
    Timeout,
    #[error("vNode rejected the API key")]
    Unauthorized,
    #[error("Check the registered API path and vNode version")]
    Endpoint,
    #[error("vNode could not provide this reading")]
    Unavailable,
    #[error("vNode returned an invalid or oversized response")]
    InvalidResponse,
    #[error("vNode did not confirm the change. Refresh the resource before trying again.")]
    Unconfirmed,
    #[error("The vNode change timed out. Refresh the resource before trying again.")]
    WriteTimeout,
}

#[derive(Deserialize)]
pub(in crate::services) struct Envelope<T> {
    status: u16,
    pub(in crate::services) data: Option<T>,
}

pub struct Connection {
    client: Client,
    base: String,
    token: Zeroizing<Vec<u8>>,
}

impl VNodeService {
    pub(in crate::services) async fn credentials(
        &self,
        id: i64,
    ) -> Result<credentials::Credentials, ServiceError> {
        credentials::get_vnode_credentials(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))
    }

    pub(in crate::services) async fn connect(
        &self,
        row: &credentials::Credentials,
    ) -> Result<Connection, ServiceError> {
        let context = token_context(row.id, &row.endpoint);
        let token = self
            .encryption
            .decrypt(&context, &row.api_token_encrypted)?;
        let client = pinned_client(&row.endpoint).await?;
        let mut base = row.endpoint.trim_end_matches('/').to_owned();
        if !base.ends_with("/v1") {
            base.push_str("/v1");
        }

        Ok(Connection {
            client,
            base,
            token,
        })
    }
}

impl Connection {
    pub(in crate::services) fn request(
        &self,
        method: Method,
        path: &str,
    ) -> Result<reqwest::RequestBuilder, Failure> {
        let token = std::str::from_utf8(&self.token).map_err(|_| Failure::Unauthorized)?;
        Ok(self
            .client
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(token))
    }

    pub async fn ping(&self) -> Result<(), Failure> {
        let root = self.base.trim_end_matches("v1");
        let _: Envelope<()> = self.read(self.client.get(root)).await?;
        Ok(())
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        let token = std::str::from_utf8(&self.token).map_err(|_| Failure::Unauthorized)?;
        let request = self
            .client
            .get(format!("{}{path}", self.base))
            .bearer_auth(token);
        let envelope: Envelope<T> = self.read(request).await?;
        envelope.data.ok_or(Failure::InvalidResponse)
    }

    pub(in crate::services) async fn network_read<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<T, ServiceError> {
        let response = self
            .network_request(Method::GET, path, None, StatusCode::OK)
            .await?;
        let envelope = Self::decode::<T>(response, StatusCode::OK).await?;
        envelope.data.ok_or_else(|| Failure::InvalidResponse.into())
    }

    pub(super) async fn save<T: DeserializeOwned>(
        &self,
        path: &str,
        input: &impl Serialize,
        replace: bool,
    ) -> Result<T, ServiceError> {
        let (method, expected) = if replace {
            (Method::PUT, StatusCode::OK)
        } else {
            (Method::POST, StatusCode::CREATED)
        };
        let body = serde_json::to_vec(input)
            .map_err(|_| ServiceError::Validation("Invalid network settings"))?;
        if body.len() > 64 * 1024 {
            return Err(ServiceError::Validation(
                "Encoded network settings exceed 64 KiB",
            ));
        }
        let response = self
            .network_request(method, path, Some(body), expected)
            .await?;
        let envelope = Self::decode::<T>(response, expected)
            .await
            .map_err(write_error)?;
        envelope.data.ok_or_else(|| Failure::Unconfirmed.into())
    }

    pub(super) async fn reconcile(&self) -> Result<(), ServiceError> {
        self.network_request(
            Method::POST,
            "/networking/reconcile",
            None,
            StatusCode::NO_CONTENT,
        )
        .await?;
        Ok(())
    }

    pub(super) async fn delete_network_resource(&self, path: &str) -> Result<(), ServiceError> {
        self.network_request(Method::DELETE, path, None, StatusCode::NO_CONTENT)
            .await?;
        Ok(())
    }

    pub(in crate::services) async fn decode<T: DeserializeOwned>(
        mut response: Response,
        expected: StatusCode,
    ) -> Result<Envelope<T>, Failure> {
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
            if bytes.len() + chunk.len() > MAX_BODY {
                return Err(Failure::InvalidResponse);
            }
            bytes.extend_from_slice(&chunk);
        }

        let envelope: Envelope<T> =
            serde_json::from_slice(&bytes).map_err(|_| Failure::InvalidResponse)?;
        if envelope.status != expected.as_u16() {
            return Err(Failure::InvalidResponse);
        }
        Ok(envelope)
    }

    async fn network_request(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        expected: StatusCode,
    ) -> Result<Response, ServiceError> {
        let token = std::str::from_utf8(&self.token).map_err(|_| Failure::Unauthorized)?;
        let reading = method == Method::GET;
        let deleting = method == Method::DELETE;
        let editing_port_pool = method == Method::PUT && path.starts_with("/port-pools/");
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(token)
            .timeout(Duration::from_secs(16));
        if let Some(body) = body {
            request = request
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body);
        }

        // A dropped response doesn't mean Incus rolled back. Never replay a mutation.
        let response = request.send().await.map_err(|error| {
            if reading {
                transport_error(error)
            } else {
                write_error(transport_error(error))
            }
        })?;
        match response.status() {
            status if status == expected => Ok(response),
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => Err(
                ServiceError::Validation(match path.trim_start_matches('/').split('/').next() {
                    Some("ip-pools") => {
                        "Check that addresses belong to the bridge subnet, exclude DHCP and match the NAT policy"
                    }
                    Some("port-pools") => {
                        "Check the local listen address, bridge IP family and port ranges"
                    }
                    _ => {
                        "Check the bridge CIDRs, DHCP ranges, DNS settings and blocked destinations"
                    }
                }),
            ),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Failure::Unauthorized.into()),
            StatusCode::NOT_FOUND => Err(ServiceError::NotFound(
                "vNode could not find the requested network or route",
            )),
            StatusCode::CONFLICT if deleting => Err(ServiceError::Conflict(
                "This resource is in use, adopted or no longer managed. Check its dependencies before deleting it.",
            )),
            StatusCode::CONFLICT if editing_port_pool => Err(ServiceError::Conflict(
                "Keep assigned ports in the pool and out of reservations. Check for overlapping pools or pending allocations.",
            )),
            StatusCode::CONFLICT if expected == StatusCode::OK => Err(ServiceError::Conflict(
                "Check for dependent interfaces, allocations, conflicting ranges or an adopted bridge.",
            )),
            StatusCode::CONFLICT => Err(ServiceError::Conflict(
                "The name, range or network configuration conflicts with existing vNode resources",
            )),
            StatusCode::GATEWAY_TIMEOUT | StatusCode::REQUEST_TIMEOUT => Err(if reading {
                Failure::Timeout
            } else {
                Failure::WriteTimeout
            }
            .into()),
            StatusCode::METHOD_NOT_ALLOWED => Err(Failure::Endpoint.into()),
            _ if reading => Err(Failure::Unavailable.into()),
            _ => Err(Failure::Unconfirmed.into()),
        }
    }

    async fn read<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<Envelope<T>, Failure> {
        let response = request.send().await.map_err(transport_error)?;
        match response.status() {
            StatusCode::OK => (),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Failure::Unauthorized),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => {
                return Err(Failure::Endpoint);
            }
            status if status.is_redirection() => return Err(Failure::Endpoint),
            _ => return Err(Failure::Unavailable),
        }

        Self::decode(response, StatusCode::OK).await
    }
}

fn write_error(error: Failure) -> Failure {
    match error {
        Failure::Timeout => Failure::WriteTimeout,
        _ => Failure::Unconfirmed,
    }
}

fn transport_error(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Connection
    }
}

fn allowed(address: IpAddr, https: bool) -> bool {
    let address = address.to_canonical();
    if private_address(address) {
        return true;
    }
    https
        && !address.is_unspecified()
        && !address.is_multicast()
        && match address {
            IpAddr::V4(ip) => !ip.is_link_local() && !ip.is_broadcast() && ip.octets()[0] != 0,
            IpAddr::V6(ip) => !ip.is_unicast_link_local(),
        }
}

async fn pinned_client(endpoint: &str) -> Result<Client, Failure> {
    let url = Url::parse(endpoint).map_err(|_| Failure::Address)?;
    let https = url.scheme() == "https";
    if !(https || url.scheme() == "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Failure::Address);
    }

    let mut builder = Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(10));

    match url.host().ok_or(Failure::Address)? {
        Host::Domain(host) => {
            let port = url.port_or_known_default().ok_or(Failure::Address)?;
            let mut addresses: Vec<_> = timeout(Duration::from_secs(2), lookup_host((host, port)))
                .await
                .map_err(|_| Failure::Timeout)?
                .map_err(|_| Failure::Dns)?
                .collect();

            if addresses.is_empty() || addresses.iter().any(|addr| !allowed(addr.ip(), https)) {
                return Err(Failure::Address);
            }
            // Try IPv6 first and retain all validated IPv4 fallbacks.
            addresses.sort_by_key(|addr| addr.is_ipv4());
            // Preserve the original Host and TLS name, but never resolve it twice.
            builder = builder.resolve_to_addrs(host, &addresses);
        }
        Host::Ipv4(ip) if allowed(ip.into(), https) => (),
        Host::Ipv6(ip) if allowed(ip.into(), https) => (),
        _ => return Err(Failure::Address),
    }
    builder.build().map_err(transport_error)
}
