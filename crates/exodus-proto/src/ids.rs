//! Typed IDs (`session:<uuid>`, `window:<uuid>`, ...). Opaque strings on the wire.

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// The raw ID string.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self(s.to_owned())
            }
        }
    };
}

id_type!(
    /// A session (`session:<uuid>`).
    SessionId
);
id_type!(
    /// A window, shown as a tab (`window:<uuid>`).
    WindowId
);
id_type!(
    /// A block, such as one terminal (`block:<uuid>`).
    BlockId
);
id_type!(
    /// A client connection identity (`client:<uuid>`).
    ClientId
);
id_type!(
    /// A layer inside a window (`layer:<uuid>`).
    LayerId
);
