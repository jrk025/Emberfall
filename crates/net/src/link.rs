//! A connection to another computer: messages go in and come out without
//! anybody waiting. Two threads do the waiting.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, sync_channel};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A longer message isn't from our game.
const LONGEST: u32 = 8 << 20;
/// So many messages may wait to be sent (over a minute of the game); then
/// the other computer doesn't listen any more.
const WAITING: usize = 4096;
/// So many may have come without being looked at. Then the other computer
/// has to wait.
const ARRIVED: usize = 4096;
/// Without anything to say an empty message shows that we are still here.
const SIGN_OF_LIFE: Duration = Duration::from_secs(2);
/// Nothing heard for so long: the connection is broken.
const SILENCE: Duration = Duration::from_secs(20);

/// The connection is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lost;

/// A connection on which `In` messages come. Closed when dropped, after
/// what was sent before has left.
pub(crate) struct Link<In> {
    out: SyncSender<Vec<u8>>,
    inbox: Receiver<In>,
    lost: bool,
}

impl<In: DeserializeOwned + Send + 'static> Link<In> {
    pub fn new(stream: TcpStream) -> io::Result<Link<In>> {
        stream.set_nonblocking(false)?;
        // Small messages go out at once.
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(SILENCE))?;
        stream.set_write_timeout(Some(SILENCE))?;
        let reader = stream.try_clone()?;
        let (out, to_send) = sync_channel(WAITING);
        let (arrived, inbox) = sync_channel(ARRIVED);
        // Nobody asks how the threads ended: the channels close with them.
        thread::Builder::new()
            .name("network out".to_string())
            .spawn(move || {
                let _ = send_all(&stream, &to_send);
                let _ = stream.shutdown(Shutdown::Both);
            })?;
        thread::Builder::new()
            .name("network in".to_string())
            .spawn(move || {
                let _ = receive_all(&reader, &arrived);
                let _ = reader.shutdown(Shutdown::Both);
            })?;
        Ok(Link {
            out,
            inbox,
            lost: false,
        })
    }

    /// Sends `message` (or notes that the connection is over).
    pub fn send(&mut self, message: &impl Serialize) {
        self.send_packed(pack(message));
    }

    /// Sends a message that was [`pack`]ed before, for several receivers.
    pub fn send_packed(&mut self, message: Vec<u8>) {
        if self.out.try_send(message).is_err() {
            self.lost = true;
        }
    }

    /// The next message that has come, if any.
    pub fn receive(&mut self) -> Result<Option<In>, Lost> {
        match self.inbox.try_recv() {
            // What came before the end still counts.
            Ok(message) => Ok(Some(message)),
            Err(TryRecvError::Empty) if !self.lost => Ok(None),
            Err(_) => Err(Lost),
        }
    }
}

/// `message` as it goes through the cable: its length and its bytes.
pub(crate) fn pack(message: &impl Serialize) -> Vec<u8> {
    let mut bytes = vec![0; 4];
    // With field names, like a save file: what has its usual value is left
    // out.
    let packed = rmp_serde::encode::write_named(&mut bytes, message);
    packed.expect("our own messages can be written");
    let length = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&length.to_le_bytes());
    bytes
}

fn send_all(mut stream: &TcpStream, messages: &Receiver<Vec<u8>>) -> io::Result<()> {
    loop {
        match messages.recv_timeout(SIGN_OF_LIFE) {
            Ok(message) => stream.write_all(&message)?,
            Err(RecvTimeoutError::Timeout) => stream.write_all(&[0; 4])?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

fn receive_all<In: DeserializeOwned>(
    mut stream: &TcpStream,
    arrived: &SyncSender<In>,
) -> io::Result<()> {
    let mut bytes = Vec::new();
    loop {
        let mut length = [0; 4];
        stream.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length);
        if length == 0 {
            continue; // a sign of life
        }
        if length > LONGEST {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // (Only what really comes takes up memory.)
        bytes.clear();
        let read = stream.take(u64::from(length)).read_to_end(&mut bytes)?;
        if read < length as usize {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let message = rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
        if arrived.send(message).is_err() {
            return Ok(()); // nobody listens any more
        }
    }
}
