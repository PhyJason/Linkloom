//! Linkloom optional UDP path. An independently verified control transport
//! must provide per-attempt consent, roles and candidate exchange.
mod path;
mod udp;
pub use path::{Close, Offer, Path, Prepared, Reader, Writer};
pub use udp::{observe, punch, valid_public_endpoint, Role, Scope};
