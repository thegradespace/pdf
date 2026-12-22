//! Sign on phone or iPad: Fill & Sign shows a QR code, a phone or tablet on the same network opens
//! the link in its browser, and the signature drawn there with a finger or a pencil is sent back.
//!
//! This computer is the server, and only while the pairing is open ([`Pairing::start`] to
//! [`Pairing::stop`], or until it has been idle for [`Options::idle`]). It listens on its own
//! local network address on a port the system picks, and answers only requests that carry the
//! pairing's one-time token in their path; every other request gets `404` and nothing else. The
//! first device to open the page claims the pairing with a cookie, and any other device is turned
//! away. A drawing arrives as a small JSON body, is checked number by number, and is handed to
//! the app as an [`Event::Character`]. Nothing is stored on the phone and nothing goes to the
//! internet: the page carries its own styles and script and asks for nothing else.
//!
//! The page is plain HTTP: a certificate for an address on a home network is not something a
//! browser would trust. The token is what keeps other devices on the network out.
//!
//! The server is Gradespace Write's "Write on iPad" pairing with a signing page in place of the
//! handwriting one. Each thing to sign is named by one character ([`PadSetup::groups`]), which is
//! what the wire and [`Event::Character`] carry.

#![cfg(not(target_arch = "wasm32"))]

mod body;
mod http;
mod net;
mod page;
mod server;
mod token;

use std::fmt;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

pub use body::{MAX_BODY_BYTES, MAX_POINTS_PER_STROKE, MAX_STROKES, MAX_TOTAL_POINTS};
pub use net::{lan_address, may_be_vpn};

/// How long a pairing waits without a request before it closes by itself.
pub const IDLE: Duration = Duration::from_secs(15 * 60);

/// What the phone's page asks for, and how it looks.
#[derive(Clone, Debug)]
pub struct PadSetup {
    /// What can be signed, in order: each one's name on the page (such as "Signature") and the
    /// one character that stands for it on the wire. Only these characters are accepted back.
    pub groups: Vec<(String, Vec<char>)>,
    /// The pad's width over its height. A point is a fraction of the width and of the height.
    pub aspect: f32,
    /// The line to sign on, as a fraction of the pad's height from the top.
    pub baseline: f32,
    /// The pen's width, as a fraction of the pad's height.
    pub pen: f32,
    /// The words the page shows.
    pub words: Words,
}

/// The page's words, given by the app in the person's language.
#[derive(Clone, Debug)]
pub struct Words {
    /// The app's name, in the page's top corner.
    pub brand: String,
    /// The page title, such as "Sign on this device".
    pub title: String,
    /// The instruction above the pad.
    pub write: String,
    /// How to sign.
    pub hint: String,
    /// How to sign on an upright phone, where the pad runs down the screen.
    pub hint_turned: String,
    /// Shown on an upright phone before the pad: asks for the phone to be turned on its side.
    pub rotate_title: String,
    /// Under it: what to do when the screen does not turn.
    pub rotate_note: String,
    /// The button that shows the pad on the upright screen all the same.
    pub rotate_anyway: String,
    pub clear: String,
    /// Takes away the last stroke drawn.
    pub undo: String,
    /// Sends the drawing to the computer.
    pub send: String,
    pub sending: String,
    pub saved: String,
    pub not_saved: String,
    /// Shown when the pad has as much drawing as one signature can hold.
    pub full: String,
    /// The answer to a second device that opens the link.
    pub refused: String,
    /// The accessible name of the pad; `{what}` is the name of what is being signed.
    pub pad: String,
}

impl Default for Words {
    fn default() -> Self {
        Words {
            brand: "Gradespace PDF".into(),
            title: "Sign on this device".into(),
            write: "Sign in the box".into(),
            hint: "Use a finger or a pencil, along the line.".into(),
            hint_turned: "Turn the phone a quarter turn to the left (anticlockwise), then sign along the line with a finger.".into(),
            rotate_title: "Turn your phone sideways to sign (top to the left)".into(),
            rotate_note: "The signing box appears when the screen turns. If it does not turn, switch off rotation lock.".into(),
            rotate_anyway: "Sign without turning the screen".into(),
            clear: "Clear".into(),
            undo: "Undo stroke".into(),
            send: "Send to the computer".into(),
            sending: "Sending…".into(),
            saved: "Sent. Carry on at the computer.".into(),
            not_saved: "Not sent. Check the computer is still showing the QR code.".into(),
            full: "That is as much as one signature can hold. Tap Undo stroke or Clear to change it.".into(),
            refused: "This link is already in use on another device. Start again at the computer.".into(),
            pad: "Signing pad: {what}".into(),
        }
    }
}

/// How long the pairing waits, and for whom.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Closes the pairing after this long without a request that carries the token.
    pub idle: Duration,
    /// The most time one whole request may take, however slowly its bytes arrive, so a few slow
    /// connections cannot hold every slot.
    pub request_deadline: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Options { idle: IDLE, request_deadline: Duration::from_secs(15) }
    }
}

/// One pen position from the phone, in the pad's coordinates (fractions of its width and of its
/// height, `y` down), with the pen's pressure when the tablet reports one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenPoint {
    pub x: f32,
    pub y: f32,
    pub pressure: Option<f32>,
}

/// What happened in a pairing, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A device opened the page and claimed the pairing.
    Connected,
    /// Something was signed on the phone: the character that names it, and its strokes, each a pen-down to pen-up run.
    Character { ch: char, strokes: Vec<Vec<PenPoint>> },
    /// The pairing closed; the port is no longer open.
    Ended(End),
}

/// Why a pairing closed.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// [`Pairing::stop`], or the pairing was dropped.
    Stopped,
    /// Nothing came for [`Options::idle`].
    Idle,
    /// The listening socket failed.
    Failed(String),
}

/// Why a pairing could not start.
#[derive(Debug)]
pub enum StartError {
    /// This computer has no local network address to listen on.
    NoNetwork,
    /// The random source or the socket failed.
    Io(io::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::NoNetwork => write!(f, "this computer is not on a local network"),
            StartError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<io::Error> for StartError {
    fn from(e: io::Error) -> Self {
        StartError::Io(e)
    }
}

/// Called from the server's threads whenever there is a new [`Event`], so the window can redraw.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// The QR code of a pairing's link: `width` × `width` modules, row by row, `true` for dark.
#[derive(Clone, Debug, PartialEq)]
pub struct Qr {
    pub width: usize,
    pub dark: Vec<bool>,
}

impl Qr {
    /// Whether the module at column `x`, row `y` is dark.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.width && self.dark.get(y * self.width + x).copied().unwrap_or(false)
    }
}

/// An open pairing. Dropping it stops it.
pub struct Pairing {
    url: String,
    address: SocketAddr,
    events: Mutex<Receiver<Event>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for Pairing {
    /// The link carries the token, so it is left out.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pairing").field("address", &self.address).finish_non_exhaustive()
    }
}

impl Pairing {
    /// Opens a pairing on this computer's local network address ([`lan_address`]).
    pub fn start(setup: PadSetup, options: Options, notify: Notify) -> Result<Pairing, StartError> {
        let ip = lan_address().ok_or(StartError::NoNetwork)?;
        Pairing::start_at(ip, setup, options, notify)
    }

    /// Opens a pairing on `ip` (tests use the loopback address), on a port the system picks.
    pub fn start_at(ip: IpAddr, setup: PadSetup, options: Options, notify: Notify) -> Result<Pairing, StartError> {
        let token = token::Secret::new()?;
        let listener = TcpListener::bind(SocketAddr::new(ip, 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let host = match address {
            SocketAddr::V4(a) => format!("{}:{}", a.ip(), a.port()),
            SocketAddr::V6(a) => format!("[{}]:{}", a.ip(), a.port()),
        };
        let url = format!("http://{host}/{}/", token.as_str());
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let shared = server::Shared::new(token, &setup, format!("http://{host}"));
        let thread = server::spawn(listener, shared, options, stop.clone(), tx, notify)?;
        Ok(Pairing { url, address, events: Mutex::new(rx), stop, thread: Mutex::new(Some(thread)) })
    }

    /// The link the phone opens. It carries the token: show it, never log it.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Where the pairing listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The events since the last call, oldest first.
    pub fn events(&self) -> Vec<Event> {
        let rx = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        rx.try_iter().collect()
    }

    /// The link as a QR code.
    pub fn qr(&self) -> Option<Qr> {
        let code = qrcode::QrCode::with_error_correction_level(self.url.as_bytes(), qrcode::EcLevel::M).ok()?;
        let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
        Some(Qr { width: code.width(), dark })
    }

    /// Stops listening and waits until the port is closed. Stopping twice is harmless.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }

    /// Whether the pairing has closed (stopped, idle or failed).
    pub fn is_closed(&self) -> bool {
        self.thread.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests;
