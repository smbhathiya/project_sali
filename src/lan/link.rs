//! One encrypted connection between two PCs, using the Noise protocol (XX pattern): both
//! sides prove who they are, and every connection gets fresh keys.

use super::Key;
use anyhow::{Context, Result, ensure};
use snow::{Builder, TransportState};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"sali-chat-1";
/// Noise adds 16 bytes to each message of at most 65535.
const LARGEST: usize = 65535;

pub struct Link<S> {
    stream: S,
    noise: TransportState,
    buffer: Vec<u8>,
    /// The proven identity of the other side.
    pub peer: Key,
}

/// A new secret and public key.
pub fn new_keys() -> Result<(Key, Key)> {
    let pair = Builder::new(PATTERN.parse()?).generate_keypair()?;
    Ok((pair.private[..].try_into()?, pair.public[..].try_into()?))
}

fn write_part(stream: &mut impl Write, part: &[u8]) -> Result<()> {
    let mut bytes = u16::try_from(part.len())?.to_be_bytes().to_vec();
    bytes.extend(part);
    stream.write_all(&bytes)?;
    Ok(stream.flush()?)
}

fn read_part(stream: &mut impl Read) -> Result<Vec<u8>> {
    let mut length = [0; 2];
    stream.read_exact(&mut length)?;
    let mut part = vec![0; u16::from_be_bytes(length) as usize];
    stream.read_exact(&mut part)?;
    Ok(part)
}

impl Link<TcpStream> {
    /// How long to wait for the other side, in seconds.
    pub fn patience(&self, seconds: u64) -> Result<()> {
        let time = Some(Duration::from_secs(seconds));
        self.stream.set_read_timeout(time)?;
        Ok(self.stream.set_write_timeout(time)?)
    }
}

impl<S: Read + Write> Link<S> {
    /// `first` is true for the side that made the connection.
    pub fn open(mut stream: S, secret: &Key, first: bool) -> Result<Self> {
        let builder = Builder::new(PATTERN.parse()?)
            .local_private_key(&secret.0)?
            .prologue(PROLOGUE)?;
        let mut noise = if first {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut buffer = vec![0; LARGEST];
        while !noise.is_handshake_finished() {
            if noise.is_my_turn() {
                let length = noise.write_message(&[], &mut buffer)?;
                write_part(&mut stream, &buffer[..length])?;
            } else {
                noise.read_message(&read_part(&mut stream)?, &mut buffer)?;
            }
        }
        let peer = noise.get_remote_static().context("no identity")?;
        let peer = peer.try_into()?;
        Ok(Self {
            stream,
            noise: noise.into_transport_mode()?,
            buffer: vec![],
            peer,
        })
    }

    pub fn send(&mut self, plain: &[u8]) -> Result<()> {
        ensure!(plain.len() <= LARGEST - 16, "too long");
        let mut buffer = vec![0; plain.len() + 16];
        let length = self.noise.write_message(plain, &mut buffer)?;
        write_part(&mut self.stream, &buffer[..length])
    }

    /// Sends a large block as several messages, but in one go, which is much faster.
    pub fn send_all(&mut self, plain: &[u8]) -> Result<()> {
        let most = LARGEST - 16;
        let parts = plain.len().div_ceil(most);
        self.buffer.resize(plain.len() + parts * 18, 0);
        let mut at = 0;
        for part in plain.chunks(most) {
            let (length, rest) = self.buffer[at..].split_at_mut(2);
            let written = self.noise.write_message(part, rest)?;
            length.copy_from_slice(&u16::try_from(written)?.to_be_bytes());
            at += 2 + written;
        }
        self.stream.write_all(&self.buffer[..at])?;
        Ok(self.stream.flush()?)
    }

    /// Like `receive`, but reuses the memory of `plain`.
    pub fn receive_into(&mut self, plain: &mut Vec<u8>) -> Result<()> {
        let mut length = [0; 2];
        self.stream.read_exact(&mut length)?;
        let length = u16::from_be_bytes(length) as usize;
        self.buffer.resize(self.buffer.len().max(length), 0);
        self.stream.read_exact(&mut self.buffer[..length])?;
        plain.resize(LARGEST, 0);
        let length = self.noise.read_message(&self.buffer[..length], plain)?;
        plain.truncate(length);
        Ok(())
    }

    pub fn receive(&mut self) -> Result<Vec<u8>> {
        let part = read_part(&mut self.stream)?;
        let mut plain = vec![0; part.len()];
        let length = self.noise.read_message(&part, &mut plain)?;
        plain.truncate(length);
        Ok(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Keeps a copy of everything that goes over the wire.
    struct Tapped(TcpStream, Arc<Mutex<Vec<u8>>>);

    impl Read for Tapped {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(into)?;
            self.1.lock().unwrap().extend(&into[..n]);
            Ok(n)
        }
    }

    impl Write for Tapped {
        fn write(&mut self, from: &[u8]) -> std::io::Result<usize> {
            let n = self.0.write(from)?;
            self.1.lock().unwrap().extend(&from[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    #[test]
    fn both_sides_are_proven_and_the_wire_shows_nothing() {
        let (a, a_public) = new_keys().unwrap();
        let (b, b_public) = new_keys().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let other = std::thread::spawn(move || {
            let mut link = Link::open(listener.accept().unwrap().0, &b, false).unwrap();
            let got = link.receive().unwrap();
            link.send(b"reply-in-secret").unwrap();
            (link.peer, got)
        });
        let wire = Arc::new(Mutex::new(vec![]));
        let mut link = Link::open(Tapped(stream, wire.clone()), &a, true).unwrap();
        link.send(b"meet-me-at-noon").unwrap();
        assert_eq!(link.receive().unwrap(), b"reply-in-secret");
        assert_eq!(link.peer, b_public);
        assert_eq!(
            other.join().unwrap(),
            (a_public, b"meet-me-at-noon".to_vec())
        );

        let wire = wire.lock().unwrap();
        for secret in [&b"meet-me-at-noon"[..], b"reply-in-secret", &a_public.0] {
            assert!(!wire.windows(secret.len()).any(|w| w == secret));
        }
    }

    #[test]
    fn a_changed_message_is_refused() {
        let (a, _) = new_keys().unwrap();
        let (b, _) = new_keys().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let other = std::thread::spawn(move || {
            Link::open(listener.accept().unwrap().0, &b, false)
                .unwrap()
                .receive()
                .is_err()
        });
        let mut link = Link::open(stream, &a, true).unwrap();
        let mut buffer = vec![0; 64];
        let length = link.noise.write_message(b"pay 10", &mut buffer).unwrap();
        buffer[0] ^= 1;
        write_part(&mut link.stream, &buffer[..length]).unwrap();
        assert!(other.join().unwrap());
    }
}
