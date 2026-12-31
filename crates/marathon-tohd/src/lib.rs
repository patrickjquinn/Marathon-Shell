//! The Other Half: back covers on the Jolla Phone (2026)'s pogo connector,
//! identified by `marathon-tohd` and driven by a handler per cover.

pub mod bus;
pub mod descriptor;
pub mod light;
pub mod mailbox;

/// The D-Bus name, path and interface of `marathon-tohd`.
pub const BUS_NAME: &str = "org.marathonos.Toh";
pub const PATH: &str = "/org/marathonos/Toh";
