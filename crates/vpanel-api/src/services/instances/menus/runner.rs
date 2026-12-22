use super::{ServiceError, db::MenuItem};
use crate::services::{
    instances::gateway,
    vnodes::transport::{Connection, Failure},
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

// Older vNodes ignore stdin. Fail before running anything if the operation line
// is absent. The remaining stdin is the stored script, never the submitted value.
const RUNNER: &str = r#"IFS= read -r operation || exit 126
cd "$1" || exit 125
export VPANEL_APPLICATION_ID="$2"
seconds=$3
shift 3
exec timeout -k 2 "$seconds" /bin/sh -s -- "$operation" "$@"
"#;

pub(super) struct Guest {
    pub node: Connection,
    pub remote: String,
    pub directory: String,
    pub application: Option<String>,
}

#[derive(Deserialize)]
struct ScriptOutput {
    stdout: String,
    exit_code: i32,
    truncated: bool,
}

impl Guest {
    pub async fn run(
        &self,
        item: &MenuItem,
        operation: &str,
        value: Option<&str>,
    ) -> Result<String, ServiceError> {
        let script = item
            .script
            .as_deref()
            .ok_or(ServiceError::Validation("This item has no script"))?;
        let seconds = item.timeout_seconds.to_string();
        let mut command = vec![
            "/bin/sh",
            "-c",
            RUNNER,
            "vpanel-menu",
            &self.directory,
            self.application.as_deref().unwrap_or_default(),
            &seconds,
        ];
        if let Some(value) = value {
            command.push(value);
        }

        // Give the guest time to terminate a slow process and report its exit code.
        let timeout = item.timeout_seconds as u64 + 10;
        let path = format!("/instances/{}/exec", self.remote);
        let response = self
            .node
            .request(Method::POST, &path)?
            .json(&json!({
                "command": command,
                "stdin": format!("{operation}\n{script}"),
                "timeout_seconds": timeout,
            }))
            .timeout(Duration::from_secs(timeout + 5))
            .send()
            .await
            .map_err(|_| Failure::Unconfirmed)?;
        let data = gateway::decode(response, false).await?;
        let output: ScriptOutput =
            serde_json::from_value(data).map_err(|_| Failure::InvalidResponse)?;

        match output.exit_code {
            0 => {}
            124 | 137 => {
                return Err(ServiceError::Conflict(
                    "The menu script timed out or was killed",
                ));
            }
            125 => {
                return Err(ServiceError::Conflict(
                    "Check the application's working directory",
                ));
            }
            126 => {
                return Err(ServiceError::Conflict(
                    "Check that vNode supports exec stdin and the script can run",
                ));
            }
            127 => {
                return Err(ServiceError::Conflict(
                    "The guest is missing timeout or another required command",
                ));
            }
            _ => {
                return Err(ServiceError::Conflict(
                    "The menu script exited unsuccessfully",
                ));
            }
        }
        if output.truncated || output.stdout.len() > 16 * 1024 {
            return Err(ServiceError::Conflict(
                "The script returned too much output",
            ));
        }
        Ok(output.stdout)
    }
}
