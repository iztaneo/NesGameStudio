use serde::{Deserialize, Serialize};
use std::fmt;

/// Macro for strongly-typed, persistent, rename-safe identifiers (`StableId`).
/// Never uses `Vec` indices, display labels, screen titles, or bitmap hashes as identity.
macro_rules! define_stable_id {
    ($name:ident, $prefix_doc:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(raw: impl Into<String>) -> Self {
                Self(raw.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Checks that the technical identifier is non-empty, bounded, and uses safe ASCII characters
            /// (`[A-Za-z0-9_-]`), preventing path traversal or ambiguous whitespace IDs.
            pub fn is_valid_format(&self) -> bool {
                let s = self.0.trim();
                !s.is_empty()
                    && s.len() <= 128
                    && s == self.0
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_string())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
    };
}

define_stable_id!(ProjectId, "PRJ_");
define_stable_id!(NodeId, "ND_");
define_stable_id!(TransitionId, "TR_");
define_stable_id!(PortId, "PORT_");
define_stable_id!(SpawnId, "SPW_");
define_stable_id!(LevelId, "LV_");
define_stable_id!(LayerId, "LYR_");
define_stable_id!(TilesetId, "TS_");
define_stable_id!(GraphicAssetId, "GA_");
define_stable_id!(MetatileId, "MT_");
define_stable_id!(ObjectId, "OBJ_");
define_stable_id!(BindingId, "BND_");
define_stable_id!(ScriptId, "SCR_");
define_stable_id!(HandlerId, "HND_");
define_stable_id!(FlagId, "FLG_");
define_stable_id!(GameplayProfileId, "GP_");

/// Monotonic generator for collision-free `StableId` values within a `WorldDocument`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StableIdAllocator {
    next_seq: u64,
}

impl Default for StableIdAllocator {
    fn default() -> Self {
        Self { next_seq: 1 }
    }
}

impl StableIdAllocator {
    pub fn new(start_at: u64) -> Self {
        Self {
            next_seq: start_at.max(1),
        }
    }

    pub fn next_raw(&mut self, prefix: &str) -> String {
        let id = format!("{}_{:04}", prefix, self.next_seq);
        self.next_seq += 1;
        id
    }

    pub fn next_node_id(&mut self) -> NodeId {
        NodeId(self.next_raw("node"))
    }

    pub fn next_transition_id(&mut self) -> TransitionId {
        TransitionId(self.next_raw("tr"))
    }

    pub fn next_level_id(&mut self) -> LevelId {
        LevelId(self.next_raw("lv"))
    }

    pub fn next_binding_id(&mut self) -> BindingId {
        BindingId(self.next_raw("bind"))
    }
}
