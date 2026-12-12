//! Tags: RFID tags and what they play.

mod routes;
mod store;
mod tag;
mod uid;

pub use routes::init_routes;
pub use store::Tags;
pub use tag::{Tag, TagId};
pub use uid::{InvalidTagUid, TagUid};
