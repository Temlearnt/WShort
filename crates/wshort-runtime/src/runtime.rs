//! Runtime handle and per-plugin lifecycle.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde_json::Value;

use tokio::sync::{mpsc, oneshot};
use wshort_domain::WShortError;

use crate::context::{PermissionSet, PluginId};
use crate::plugin::{PluginHandle, PluginState, TerminationReason, spawn_plugin_thread};
// No separate runtime config inner type is needed for M2.

// Re-exported public configuration types are defined below to avoid a separate
// module for M2.

#[derive(Clone)]
pub struct RuntimeConfig {
    pub host: Arc<dyn crate::context::HostDispatcher>,
    pub cache: Arc<crate::cache::ModuleCache>,
    pub default_limits: RuntimeLimits,
}

impl RuntimeConfig {
    #[must_use]
    pub fn new(host: Arc<dyn crate::context::HostDispatcher>) -> Self {
        Self {
            host,
            cache: Arc::new(crate::cache::ModuleCache::default()),
            default_limits: RuntimeLimits::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeLimits {
    pub heap_limit_bytes: usize,
    pub command_timeout: Duration,
    pub activation_timeout: Duration,
    pub init_timeout: Duration,
    pub max_module_bytes: usize,
    pub channel_capacity: usize,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            heap_limit_bytes: 128 * 1024 * 1024,
            command_timeout: Duration::from_secs(5),
            activation_timeout: Duration::from_secs(3),
            init_timeout: Duration::from_secs(10),
            max_module_bytes: 2 * 1024 * 1024,
            channel_capacity: 32,
        }
    }
}

#[derive(Clone)]
pub struct PluginSpec {
    pub id: PluginId,
    pub root: std::path::PathBuf,
    pub entry: std::path::PathBuf,
    pub permissions: PermissionSet,
    pub limits: Option<RuntimeLimits>,
}

struct RuntimeInner {
    plugins: RwLock<HashMap<PluginId, PluginHandle>>,
    config: Arc<RuntimeConfig>,
}

#[derive(Clone)]
pub struct RuntimeHandle {
    inner: Arc<RuntimeInner>,
}

impl RuntimeHandle {
    #[must_use]
    pub fn new(config: RuntimeConfig) -> Self {
        Self {
            inner: Arc::new(RuntimeInner {
                plugins: RwLock::new(HashMap::new()),
                config: Arc::new(config),
            }),
        }
    }

    pub async fn load_plugin(&self, spec: PluginSpec) -> Result<PluginHandle, WShortError> {
        if spec.id.as_str().is_empty() {
            return Err(WShortError::ConfigInvalid {
                path: "plugin".to_owned(),
                message: "plugin id must not be empty".to_owned(),
            });
        }

        let limits = spec
            .limits
            .clone()
            .unwrap_or_else(|| self.inner.config.default_limits.clone());

        let (tx, rx) = mpsc::channel(limits.channel_capacity);
        let (ready_tx, ready_rx) = oneshot::channel();
        let (activation_tx, activation_rx) = oneshot::channel();
        let state = PluginState::new(spec.id.clone());

        let join = spawn_plugin_thread(
            spec.id.clone(),
            spec.clone(),
            Arc::clone(&self.inner.config),
            Arc::clone(&state),
            ready_tx,
            activation_tx,
            rx,
        )
        .map_err(|error| WShortError::RuntimeInitFailed {
            message: format!("spawn plugin thread: {error}"),
        })?;

        let ready = tokio::time::timeout(limits.init_timeout, ready_rx).await;
        match ready {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(error))) => {
                let _ = join.join();
                return Err(error);
            }
            Ok(Err(_)) => {
                return Err(WShortError::RuntimeInitFailed {
                    message: format!("plugin thread exited before readiness: {}", spec.id),
                });
            }
            Err(_) => {
                return Err(WShortError::RuntimeInitFailed {
                    message: format!("plugin init timed out: {}", spec.id),
                });
            }
        }

        let handle = PluginHandle::new(
            spec.id.clone(),
            tx,
            state,
            join,
            limits.clone(),
        );

        {
            let mut plugins = self.inner.plugins.write().map_err(|_| {
                WShortError::Internal {
                    message: "plugin map poisoned".to_owned(),
                }
            })?;
            plugins.insert(spec.id.clone(), handle.clone());
        }

        let activation = tokio::time::timeout(limits.activation_timeout, activation_rx).await;
        match activation {
            Ok(Ok(Ok(()))) => Ok(handle),
            Ok(Ok(Err(error))) => {
                handle.shutdown().await?;
                let mut plugins = self.inner.plugins.write().map_err(|_| {
                    WShortError::Internal {
                        message: "plugin map poisoned".to_owned(),
                    }
                })?;
                plugins.remove(&spec.id);
                Err(error)
            }
            Ok(Err(_)) => {
                handle.shutdown().await?;
                let mut plugins = self.inner.plugins.write().map_err(|_| {
                    WShortError::Internal {
                        message: "plugin map poisoned".to_owned(),
                    }
                })?;
                plugins.remove(&spec.id);
                Err(WShortError::RuntimeInitFailed {
                    message: format!("plugin thread exited during activation: {}", spec.id),
                })
            }
            Err(_) => {
                handle.terminate(TerminationReason::Timeout);
                handle.shutdown().await?;
                let mut plugins = self.inner.plugins.write().map_err(|_| {
                    WShortError::Internal {
                        message: "plugin map poisoned".to_owned(),
                    }
                })?;
                plugins.remove(&spec.id);
                Err(WShortError::RuntimeTerminated {
                    plugin: spec.id.to_string(),
                    reason: "activation timeout".to_owned(),
                })
            }
        }
    }

    pub fn get(&self, id: &PluginId) -> Option<PluginHandle> {
        self.inner
            .plugins
            .read()
            .ok()
            .and_then(|plugins| plugins.get(id).cloned())
    }

    pub async fn eval(&self, id: &PluginId, code: &str) -> Result<Value, WShortError> {
        let handle = self
            .get(id)
            .ok_or_else(|| WShortError::RuntimeTerminated {
                plugin: id.to_string(),
                reason: "plugin is not loaded".to_owned(),
            })?;
        handle.eval(code).await
    }

    pub async fn call(
        &self,
        id: &PluginId,
        method: &str,
        params: Value,
    ) -> Result<Value, WShortError> {
        let handle = self
            .get(id)
            .ok_or_else(|| WShortError::RuntimeTerminated {
                plugin: id.to_string(),
                reason: "plugin is not loaded".to_owned(),
            })?;
        handle.call(method, params).await
    }

    pub async fn unload_plugin(&self, id: &PluginId) -> Result<(), WShortError> {
        let handle = {
            let mut plugins = self.inner.plugins.write().map_err(|_| {
                WShortError::Internal {
                    message: "plugin map poisoned".to_owned(),
                }
            })?;
            plugins.remove(id)
        };

        if let Some(handle) = handle {
            handle.terminate(TerminationReason::HostRequest);
            handle.shutdown().await?;
        }

        Ok(())
    }

    pub async fn shutdown(&self) {
        let ids: Vec<PluginId> = self
            .inner
            .plugins
            .read()
            .map(|plugins| plugins.keys().cloned().collect())
            .unwrap_or_default();

        for id in ids {
            let _ = self.unload_plugin(&id).await;
        }
    }
}
