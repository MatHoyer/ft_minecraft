use std::{
    io::{self, BufReader},
    net::{Shutdown, TcpStream, ToSocketAddrs},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use glam::DVec3;
use protocol::{MAX_SERVER_MESSAGE, ToClient, ToServer};

/// The line to the server. Reading and writing happen in the background, so
/// that a slow network never freezes the game.
pub struct Connection {
    /// Where we start.
    pub position: DVec3,
    stream: TcpStream,
    outgoing: Sender<ToServer>,
    incoming: Receiver<ToClient>,
}

impl Connection {
    pub fn join(address: &str, name: &str, password: &str, key: &str) -> io::Result<Self> {
        let mut stream = connect(address)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        if !password.is_empty() {
            let text = password.into();
            protocol::send(&mut stream, &ToServer::Password { text })?;
        }
        if !key.is_empty() {
            let text = key.into();
            protocol::send(&mut stream, &ToServer::Key { text })?;
        }
        let hello = ToServer::Join {
            version: protocol::VERSION,
            name: name.into(),
        };
        protocol::send(&mut stream, &hello)?;
        let mut input = BufReader::new(stream.try_clone()?);
        let position = match protocol::receive(&mut input, MAX_SERVER_MESSAGE)? {
            ToClient::Welcome { position, .. } => position,
            ToClient::Goodbye { reason } => return Err(io::Error::other(reason)),
            _ => return Err(io::Error::other("this is not a game server")),
        };
        stream.set_read_timeout(None)?;

        let (sender, incoming) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(message) = protocol::receive(&mut input, MAX_SERVER_MESSAGE) {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        let (outgoing, queue) = mpsc::channel();
        let mut output = stream.try_clone()?;
        thread::spawn(move || {
            while let Ok(message) = queue.recv() {
                if protocol::send(&mut output, &message).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            position,
            stream,
            outgoing,
            incoming,
        })
    }

    /// If the line is dead, `receive` will tell.
    pub fn send(&self, message: ToServer) {
        let _ = self.outgoing.send(message);
    }

    /// The next message, if there is one. An error means the line is dead.
    pub fn receive(&self) -> Result<Option<ToClient>, ()> {
        match self.incoming.try_recv() {
            Ok(message) => Ok(Some(message)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(()),
        }
    }
}

/// Tries every address behind a name. The system alone would wait for minutes.
fn connect(address: &str) -> io::Result<TcpStream> {
    let mut result = Err(io::Error::other("unknown address"));
    for address in address.to_socket_addrs()? {
        result = TcpStream::connect_timeout(&address, Duration::from_secs(5));
        if result.is_ok() {
            break;
        }
    }
    result
}

impl Drop for Connection {
    fn drop(&mut self) {
        // Stops the background threads.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
