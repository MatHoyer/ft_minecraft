use std::{
    io::{self, BufReader, BufWriter, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender, TrySendError},
    },
    thread,
    time::Duration,
};

use protocol::{MAX_CLIENT_MESSAGE, ToClient, ToServer};

const MAX_CONNECTIONS: usize = 32;
/// A client that doesn't read for so long is gone.
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_WAITING_MESSAGES: usize = 2048;

pub enum Event {
    Connected {
        client: u32,
        outbox: Outbox,
        /// The world is inside their own game.
        is_owner: bool,
    },
    Message {
        client: u32,
        message: ToServer,
    },
    Disconnected {
        client: u32,
    },
}

/// Messages waiting to be sent to one client. Dropping it closes the connection.
pub struct Outbox {
    messages: SyncSender<ToClient>,
    waiting: Arc<AtomicUsize>,
}

impl Outbox {
    /// Returns false if the client is gone, or so slow that we should give up.
    #[must_use]
    pub fn send(&self, message: ToClient) -> bool {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        match self.messages.try_send(message) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> (Self, Receiver<ToClient>) {
        let (messages, queue) = mpsc::sync_channel(MAX_WAITING_MESSAGES);
        let waiting = Default::default();
        (Self { messages, waiting }, queue)
    }

    /// How many messages are not sent yet. Big ones should wait for the others.
    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::Relaxed)
    }
}

/// Accepts clients until `stop` becomes true.
pub fn listen(listener: TcpListener, events: Sender<Event>, stop: Arc<AtomicBool>) {
    let connections = Arc::new(AtomicUsize::new(0));
    // Only this computer can reach such an address. The one of a client says
    // nothing: with a tunnel, everyone seems to be here.
    let is_owner = listener
        .local_addr()
        .is_ok_and(|address| address.ip().is_loopback());
    // 0 means "nobody" in the protocol, and creatures use other numbers.
    let mut next_client = 1;
    while !stop.load(Ordering::Relaxed) {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) => {
                if error.kind() != io::ErrorKind::WouldBlock {
                    log::warn!("cannot accept a client: {error}");
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }
        };
        if connections.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        if let Err(error) = welcome(stream, next_client, is_owner, &events, &connections) {
            log::warn!("cannot talk to a client: {error}");
        }
        next_client += 1;
    }
}

fn welcome(
    stream: TcpStream,
    client: u32,
    is_owner: bool,
    events: &Sender<Event>,
    connections: &Arc<AtomicUsize>,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let output = stream.try_clone()?;
    let (messages, queue) = mpsc::sync_channel(MAX_WAITING_MESSAGES);
    let waiting = Arc::new(AtomicUsize::new(0));
    let outbox = Outbox {
        messages,
        waiting: waiting.clone(),
    };
    connections.fetch_add(1, Ordering::Relaxed);
    let _ = events.send(Event::Connected {
        client,
        outbox,
        is_owner,
    });
    thread::spawn(move || {
        if let Err(error) = write_messages(&output, &queue, &waiting) {
            log::debug!("client {client}: {error}");
        }
        // Also wakes up the thread below.
        let _ = output.shutdown(Shutdown::Both);
    });
    let events = events.clone();
    let connections = connections.clone();
    thread::spawn(move || {
        let mut input = BufReader::new(stream);
        while let Ok(message) = protocol::receive(&mut input, MAX_CLIENT_MESSAGE) {
            if events.send(Event::Message { client, message }).is_err() {
                break;
            }
        }
        let _ = events.send(Event::Disconnected { client });
        connections.fetch_sub(1, Ordering::Relaxed);
    });
    Ok(())
}

fn write_messages(
    stream: &TcpStream,
    queue: &Receiver<ToClient>,
    waiting: &AtomicUsize,
) -> io::Result<()> {
    let mut output = BufWriter::new(stream);
    while let Ok(message) = queue.recv() {
        protocol::send(&mut output, &message)?;
        waiting.fetch_sub(1, Ordering::Relaxed);
        for message in queue.try_iter() {
            protocol::send(&mut output, &message)?;
            waiting.fetch_sub(1, Ordering::Relaxed);
        }
        output.flush()?;
    }
    Ok(())
}
