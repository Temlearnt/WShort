//! Minimal M2 runtime example.
//!
//! Run with a plugin entry path:
//! `cargo run -p wshort-runtime --example eval -- /path/to/plugin/index.ts`

use std::env;
use std::sync::Arc;

use serde_json::json;
use tokio::runtime::Builder;
use wshort_runtime::{PluginId, PluginSpec, RuntimeConfig, RuntimeHandle, RuntimeLimits};

struct EchoHost;

impl wshort_runtime::HostDispatcher for EchoHost {
    fn call(
        &self,
        _plugin: PluginId,
        _permissions: wshort_runtime::PermissionSet,
        method: String,
        params: serde_json::Value,
        _cancel: tokio::sync::watch::Receiver<bool>,
    ) -> wshort_runtime::HostFuture {
        Box::pin(async move {
            if method == "host.echo" {
                Ok(params)
            } else if method == "host.ping" {
                Ok(json!({ "pong": true }))
            } else {
                Err(wshort_domain::WShortError::PermissionDenied {
                    perm: format!("unknown host method: {method}"),
                    plugin: "example".to_owned(),
                })
            }
        })
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let entry = env::args()
        .nth(1)
        .ok_or("usage: eval <plugin-entry>")?;

    let entry = std::path::PathBuf::from(entry);
    let root = entry
        .parent()
        .ok_or("plugin entry must have a parent directory")?
        .to_path_buf();

    let runtime = Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async {
        let config = RuntimeConfig::new(Arc::new(EchoHost));
        let runtime = RuntimeHandle::new(config);

        let spec = PluginSpec {
            id: PluginId::new("example"),
            root,
            entry,
            permissions: wshort_runtime::PermissionSet::first_party(),
            limits: Some(RuntimeLimits::default()),
        };

        let handle = runtime.load_plugin(spec).await?;
        let value = handle.eval("1 + 1").await?;
        println!("eval(1 + 1) = {value}");

        runtime.shutdown().await;
        Ok::<(), Box<dyn std::error::Error>>(())
    })?;

    Ok(())
}
