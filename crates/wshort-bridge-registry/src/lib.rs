//! Shared host-method registry.
//!
//! This crate is intentionally free of `deno_core`, V8, and SWC so the SDK
//! generator can depend on it without a multi-minute cold build.

#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Idempotency {
    /// Caller must supply a stable key across retries.
    Required,
    /// Caller may supply a key; SDK may generate one for its own retries.
    Optional,
    /// Deduplication does not apply.
    NotApplicable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostMethod {
    HostEcho,
    HostPing,
    PluginStateGet,
    PluginStateSet,
    PluginStateDelete,
    SettingsGet,
    SettingsSet,
}

#[derive(Clone, Copy, Debug)]
pub struct MethodDescriptor {
    pub method: HostMethod,
    pub wire_name: &'static str,
    pub params_type: &'static str,
    pub result_type: &'static str,
    pub permission: Option<&'static str>,
    /// Inclusive lower bound.
    pub since: u32,
    /// Exclusive upper bound; `None` means still available.
    pub removed_in: Option<u32>,
    pub idempotency: Idempotency,
}

pub const API_MIN: u32 = 1;
pub const API_MAX: u32 = 1;

pub const HOST_METHODS: &[MethodDescriptor] = &[
    MethodDescriptor {
        method: HostMethod::HostEcho,
        wire_name: "host.echo",
        params_type: "unknown",
        result_type: "unknown",
        permission: None,
        since: 1,
        removed_in: None,
        idempotency: Idempotency::NotApplicable,
    },
    MethodDescriptor {
        method: HostMethod::HostPing,
        wire_name: "host.ping",
        params_type: "Record<string, never>",
        result_type: "{ pong: true }",
        permission: None,
        since: 1,
        removed_in: None,
        idempotency: Idempotency::NotApplicable,
    },
    MethodDescriptor {
        method: HostMethod::PluginStateGet,
        wire_name: "plugin.state.get",
        params_type: "{ key: string }",
        result_type: "unknown",
        permission: Some("plugin.state"),
        since: 1,
        removed_in: None,
        idempotency: Idempotency::NotApplicable,
    },
    MethodDescriptor {
        method: HostMethod::PluginStateSet,
        wire_name: "plugin.state.set",
        params_type: "{ key: string; value: unknown }",
        result_type: "null",
        permission: Some("plugin.state"),
        since: 1,
        removed_in: None,
        idempotency: Idempotency::Required,
    },
    MethodDescriptor {
        method: HostMethod::PluginStateDelete,
        wire_name: "plugin.state.delete",
        params_type: "{ key: string }",
        result_type: "null",
        permission: Some("plugin.state"),
        since: 1,
        removed_in: None,
        idempotency: Idempotency::Required,
    },
    MethodDescriptor {
        method: HostMethod::SettingsGet,
        wire_name: "settings.get",
        params_type: "{ key: string }",
        result_type: "unknown",
        permission: Some("settings.read"),
        since: 1,
        removed_in: None,
        idempotency: Idempotency::NotApplicable,
    },
    MethodDescriptor {
        method: HostMethod::SettingsSet,
        wire_name: "settings.set",
        params_type: "{ key: string; value: unknown }",
        result_type: "null",
        permission: Some("settings.write"),
        since: 1,
        removed_in: None,
        idempotency: Idempotency::Required,
    },
];

impl HostMethod {
    /// Exhaustive mapping. Adding an enum variant without a descriptor fails to
    /// compile here, unlike a lookup in a static array.
    pub fn descriptor(self) -> &'static MethodDescriptor {
        match self {
            Self::HostEcho => &HOST_METHODS[0],
            Self::HostPing => &HOST_METHODS[1],
            Self::PluginStateGet => &HOST_METHODS[2],
            Self::PluginStateSet => &HOST_METHODS[3],
            Self::PluginStateDelete => &HOST_METHODS[4],
            Self::SettingsGet => &HOST_METHODS[5],
            Self::SettingsSet => &HOST_METHODS[6],
        }
    }

    pub fn parse(wire_name: &str) -> Option<&'static MethodDescriptor> {
        HOST_METHODS.iter().find(|item| item.wire_name == wire_name)
    }

    /// Inclusive `since`, exclusive `removed_in`.
    pub fn available_in(self, api_version: u32) -> bool {
        let descriptor = self.descriptor();
        api_version >= descriptor.since
            && descriptor
                .removed_in
                .is_none_or(|removed| api_version < removed)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_are_unique() {
        for (index, descriptor) in HOST_METHODS.iter().enumerate() {
            for other in &HOST_METHODS[index + 1..] {
                assert_ne!(descriptor.wire_name, other.wire_name);
            }
        }
    }

    #[test]
    fn parse_round_trips_every_variant() {
        for descriptor in HOST_METHODS {
            let parsed = HostMethod::parse(descriptor.wire_name).unwrap();
            assert_eq!(parsed.method, descriptor.method);
        }
    }

    #[test]
    fn descriptor_is_exhaustive() {
        for descriptor in HOST_METHODS {
            assert_eq!(descriptor.method.descriptor().wire_name, descriptor.wire_name);
        }
    }

    #[test]
    fn removed_in_is_exclusive() {
        let descriptor = HostMethod::HostPing.descriptor();
        assert!(HostMethod::HostPing.available_in(descriptor.since));
        if let Some(removed) = descriptor.removed_in {
            assert!(!HostMethod::HostPing.available_in(removed));
        }
    }

    #[test]
    fn type_names_are_present() {
        for descriptor in HOST_METHODS {
            assert!(!descriptor.params_type.is_empty());
            assert!(!descriptor.result_type.is_empty());
        }
    }
}
