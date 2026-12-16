//! Cards: what the server stores about something to play, and the RFID tags
//! linked to them. See `docs/cards.md`.

mod card;
mod cover;
mod form;
mod notice;
mod on_readers;
mod routes;
mod store;
mod templates;
mod uid;

pub use card::{Card, CardId, CardSummary, NewCard, Owner, Pick, placeholder_image};
pub use cover::{Cover, CoverSource, Covers};
pub use on_readers::{TagOnReader, tags_on_readers};
pub use routes::init_routes;
pub use store::Cards;
pub use uid::{InvalidTagUid, TagUid};
