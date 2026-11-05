//! Protobuf contracts shared by the backend services. The `.proto` files in `proto/` are
//! the source of truth; this crate only compiles them.

#![allow(clippy::pedantic, unreachable_pub, missing_debug_implementations)]

pub mod facepay {
    pub mod common {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.common.v1.rs"));
        }
    }
}
