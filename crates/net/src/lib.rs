//! Playing together over a network (see "How the computers talk" in
//! `docs/mechanics/multiplayer.md`).
//!
//! One player is the [`Host`]: the game runs on their computer. The others
//! are [`Guest`]s: they send their hero's actions and show what the host
//! says happened. No window or sound code lives here.

mod belongings;
mod find;
mod guest;
mod host;
mod link;
mod messages;

pub use belongings::Belongings;
pub use find::{Beacon, Finder, FoundGame, GameInfo};
pub use guest::{Guest, Happening, Joining, Start};
pub use host::{Host, Ticked};
pub use messages::{LONGEST_SAYING, News, Place};

/// Where a host is listening unless the address says otherwise.
pub const PORT: u16 = 6113;

/// This computer's address in its network, to tell to the others. `None`
/// without a network. (On a virtual private network it has another one.)
pub fn own_address() -> Option<std::net::IpAddr> {
    // Nothing is sent: this only asks the system which way it would go to
    // an address that is nobody's (reserved for documentation).
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_unspecified()).then_some(address)
}
