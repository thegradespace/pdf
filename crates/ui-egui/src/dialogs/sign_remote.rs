//! Fill & Sign ▸ Sign on phone or iPad: a QR code that opens a signing pad in the browser of a
//! phone or tablet on the same network. What is signed there with a finger or a pencil arrives
//! here as a drawn signature (or initials), saved in the same slot the signature pad fills.
//!
//! The server is `pdfcraft_pairing`. It runs only while this dialog is open: Done, closing the
//! dialog or 15 minutes without a request end it, and the port closes with it. Not on the web.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use craft::host::Wake;
use craft::review::SavedSignature;
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;
use egui::{Color32, Rect, Sense, Ui, vec2};
use pdfcraft_pairing::{End, Event, Notify, Options, PadSetup, Pairing, PenPoint, Qr, StartError, Words};

use crate::PdfCraftApp;
use crate::fill_sign::FillTool;

/// The QR code's side, in points.
const QR_SIDE: f32 = 168.0;
/// How long the code is up without the phone before the dialog says what to check.
const WAIT_BEFORE_HELP: Duration = Duration::from_secs(20);
/// Light modules around the code, as a scanner expects.
const QUIET: usize = 3;
/// The character that stands for the signature on the wire, and the one for initials.
const SIGNATURE: char = 's';
const INITIALS: char = 'i';
/// The signature pad's shape (460 × 150), which a saved drawn signature is measured in.
const PAD_ASPECT: f32 = 460.0 / 150.0;

/// The address to listen on: this computer's address on its network; the loopback in tests, which
/// play the phone themselves.
fn listen_on() -> Option<IpAddr> {
    if cfg!(test) { Some(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)) } else { pdfcraft_pairing::lan_address() }
}

/// What the phone's page asks for and says, in the interface language.
fn pad_setup() -> PadSetup {
    let words = Words {
        brand: crate::brand::PRODUCT.to_string(),
        title: tl!("Sign on this device").to_string(),
        write: tl!("Sign in the box").to_string(),
        hint: tl!("Use a finger or a pencil, along the line.").to_string(),
        hint_turned: tl!("Turn the phone a quarter turn to the left (anticlockwise), then sign along the line with a finger.").to_string(),
        rotate_title: tl!("Turn your phone sideways to sign (top to the left)").to_string(),
        rotate_note: tl!("The signing box appears when the screen turns. If it does not turn, switch off rotation lock.").to_string(),
        rotate_anyway: tl!("Sign without turning the screen").to_string(),
        clear: tl!("Clear").to_string(),
        undo: tl!("Undo stroke").to_string(),
        send: tl!("Send to the computer").to_string(),
        sending: tl!("Sending…").to_string(),
        saved: tl!("Sent. Carry on at the computer.").to_string(),
        not_saved: tl!("Not sent. Check the computer is still showing the QR code.").to_string(),
        full: tl!("That is as much as one signature can hold. Tap Undo stroke or Clear to change it.").to_string(),
        refused: tl!("This link is already in use on another device. Start again at the computer.").to_string(),
        pad: tl!("Signing pad: {what}").to_string(),
    };
    PadSetup {
        groups: vec![(tl!("Signature").to_string(), vec![SIGNATURE]), (tl!("Initials").to_string(), vec![INITIALS])],
        aspect: PAD_ASPECT,
        baseline: 0.72,
        pen: 0.022,
        words,
    }
}

/// The strokes from the phone as the signature pad would have kept them: each point a fraction of
/// the pad's width and height. The pad keeps centrelines only, so the pen's pressure is not stored.
fn pad_strokes(strokes: Vec<Vec<PenPoint>>) -> Vec<Vec<[f32; 2]>> {
    strokes.into_iter().map(|s| s.into_iter().map(|p| [p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0)]).collect()).collect()
}

/// One thing signed on the phone: whether it is initials, and its strokes.
type Signed = (bool, Vec<Vec<[f32; 2]>>);

/// Sign on phone or iPad, owned by the dialog host.
pub(crate) struct SignRemoteDialog {
    open: bool,
    pairing: Option<Pairing>,
    qr: Option<Qr>,
    url: String,
    connected: bool,
    /// When the code was put up, to say what to check if the phone never arrives.
    since: Option<Instant>,
    /// The address listened on looks like a VPN's, which the phone probably cannot reach.
    vpn: bool,
    /// Why the pairing ended or could not start.
    note: Option<String>,
    /// What arrived and the app has not taken yet.
    arrived: Vec<Signed>,
    /// What has arrived since the dialog opened: the signature, the initials.
    got: [bool; 2],
}

impl SignRemoteDialog {
    fn new(wake: Wake) -> Self {
        let mut dialog = SignRemoteDialog {
            open: true,
            pairing: None,
            qr: None,
            url: String::new(),
            connected: false,
            since: None,
            vpn: false,
            note: None,
            arrived: Vec::new(),
            got: [false; 2],
        };
        dialog.start(wake);
        dialog
    }

    /// The link the phone opens (tests play the phone with it).
    #[cfg(test)]
    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    fn start(&mut self, wake: Wake) {
        let notify: Notify = std::sync::Arc::new(move || wake.wake());
        let started = match listen_on() {
            Some(ip) => {
                self.vpn = !cfg!(test) && pdfcraft_pairing::may_be_vpn(ip);
                Pairing::start_at(ip, pad_setup(), Options::default(), notify)
            }
            None => Err(StartError::NoNetwork),
        };
        match started {
            Ok(pairing) => {
                self.qr = pairing.qr();
                self.url = pairing.url().to_string();
                log::info!("Sign on phone: pairing started on {}", pairing.address().ip());
                self.pairing = Some(pairing);
                self.since = Some(Instant::now());
            }
            Err(StartError::NoNetwork) => {
                self.note = Some(tl!("This computer is not on a network. Join the same Wi-Fi as the phone or iPad, then try again.").to_string());
            }
            Err(StartError::Io(e)) => {
                self.note = Some(crate::i18n::fmt(tl!("Sign on phone or iPad could not start: {error}"), &[("error", &e.to_string())]));
            }
        }
    }

    /// Ends the pairing; the port is closed when this returns.
    fn stop(&mut self) {
        if let Some(pairing) = self.pairing.take() {
            pairing.stop();
        }
        self.qr = None;
        self.url.clear();
        self.since = None;
    }

    /// True once the code has been up this long with no word from the phone, when the likely cause
    /// is a firewall or a different network rather than a slow person.
    fn overdue(&self) -> bool {
        !self.connected && self.since.is_some_and(|t| t.elapsed() >= WAIT_BEFORE_HELP)
    }

    /// Takes what the pairing has to say since the last pass.
    fn poll(&mut self) {
        let Some(pairing) = &self.pairing else { return };
        let mut ended = None;
        for event in pairing.events() {
            match event {
                Event::Connected => {
                    if !self.connected {
                        log::info!("Sign on phone: a device connected");
                    }
                    self.connected = true;
                }
                Event::Character { ch, strokes } => {
                    let initials = ch == INITIALS;
                    self.got[usize::from(initials)] = true;
                    self.arrived.push((initials, pad_strokes(strokes)));
                }
                Event::Ended(end) => ended = Some(end),
            }
        }
        if let Some(end) = ended {
            log::info!("Sign on phone: pairing ended ({end:?})");
            self.stop();
            self.note = Some(match end {
                End::Idle => tl!("Sign on phone or iPad stopped after 15 minutes without use.").to_string(),
                End::Stopped => tl!("Sign on phone or iPad has stopped.").to_string(),
                End::Failed(e) => crate::i18n::fmt(tl!("Sign on phone or iPad stopped: {error}"), &[("error", &e)]),
            });
        }
    }

    /// What arrived since the last call, in order.
    fn take_arrived(&mut self) -> Vec<Signed> {
        std::mem::take(&mut self.arrived)
    }

    /// The line under the heading: what has arrived, or what the dialog waits for.
    fn status(&self) -> String {
        match (self.got, self.connected) {
            ([true, true], _) => tl!("Signature and initials received").to_string(),
            ([true, false], _) => tl!("Signature received").to_string(),
            ([false, true], _) => tl!("Initials received").to_string(),
            (_, true) => tl!("Connected. Sign on the phone or iPad, then tap Send.").to_string(),
            (_, false) => tl!("Waiting for the phone or iPad…").to_string(),
        }
    }

    fn body(&self, ui: &mut Ui) {
        if self.pairing.is_none() {
            if let Some(note) = &self.note {
                Notice::new(Tone::Warn, note.clone()).layout(NoticeLayout::Inline).show(ui);
            }
            return;
        }
        Row::new().show(ui, |ui, _| {
            self.code(ui);
            Stack::new().show(ui, |ui, _| {
                Text::new(self.status()).role(TypeRole::Heading).show(ui);
                Text::new(tl!("Scan the code with the camera of a phone or iPad, sign with a finger or a pencil, and tap Send.").to_string())
                    .show(ui);
                Text::new(tl!("What you sign is saved here as your signature or initials. Then click on the page to place it.").to_string())
                    .shade(Shade::Muted)
                    .show(ui);
            });
        });
        for line in [
            tl!("The phone or iPad and this computer need to be on the same Wi-Fi. Nothing is sent over the internet."),
            tl!("If the computer asks whether to accept incoming connections, choose Allow."),
            tl!("The link is not encrypted, so use it on a Wi-Fi you trust, such as at home, not on public Wi-Fi."),
        ] {
            Text::new(line.to_string()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
        }
        if self.vpn {
            Notice::new(
                Tone::Warn,
                tl!("This computer seems to be on a VPN, so the phone may not reach it. Turn the VPN off while you sign, then open Sign on phone or iPad again.").to_string(),
            )
            .layout(NoticeLayout::Inline)
            .show(ui);
        }
        if self.overdue() {
            Notice::new(
                Tone::Warn,
                crate::i18n::fmt(
                    tl!("Nothing from the phone or iPad yet. Check that both are on the same Wi-Fi. If the page does not open there, this computer's firewall may be blocking it: allow {app} in the firewall's settings, or ask whoever looks after this computer."),
                    &[("app", crate::brand::PRODUCT)],
                ),
            )
            .layout(NoticeLayout::Inline)
            .show(ui);
        } else if !self.connected {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    /// The QR code, dark on white whatever the theme, so a camera reads it.
    fn code(&self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(vec2(QR_SIDE, QR_SIDE), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tl!("QR code for the signing link")));
        let Some(qr) = &self.qr else { return };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, Color32::WHITE);
        let modules = qr.width + 2 * QUIET;
        let size = (QR_SIDE / modules as f32).floor().max(1.0);
        let origin = rect.center() - vec2(size * qr.width as f32, size * qr.width as f32) / 2.0;
        let ink = Color32::from_rgb(0x14, 0x16, 0x2B);
        for y in 0..qr.width {
            for x in 0..qr.width {
                if qr.is_dark(x, y) {
                    painter.rect_filled(Rect::from_min_size(origin + vec2(x as f32 * size, y as f32 * size), vec2(size, size)), 0.0, ink);
                }
            }
        }
    }
}

impl StackDialog for SignRemoteDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        dialog_id("sign-remote")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        self.poll();
        let done = FooterButton::new(tl!("Done").to_string(), DialogRole::Cancel);
        let mut open = self.open;
        let shown =
            Dialog::new(tl!("Sign on phone or iPad").to_string()).opened(Bind::bound(&mut open)).buttons(vec![done]).show(ui, |ui, _| self.body(ui));
        self.open = open;
        let output = shown.output;
        // Closing waits until the app has taken what arrived (`sign_remote_pass`, later this pass).
        if output.picked.is_some() || output.closed.is_some() {
            self.stop();
            return Some(DialogResult::Cancel);
        }
        None
    }

    fn cancelled(&mut self, _: &egui::Context) {
        self.stop();
    }
}

/// Opens the dialog and starts listening.
pub(crate) fn open(app: &mut PdfCraftApp) {
    let dialog = SignRemoteDialog::new(app.wake.clone());
    crate::dialogs::host::open(app, dialog);
}

impl PdfCraftApp {
    /// Saves what was signed on the phone since the last pass: the signature or the initials, as a
    /// drawn one, and selects its Fill & Sign tool, as the signature pad's Apply does.
    pub(crate) fn sign_remote_pass(&mut self) {
        let arrived = self.dialogs.get_mut::<SignRemoteDialog>().map(SignRemoteDialog::take_arrived).unwrap_or_default();
        // The dialog's answer carries nothing; taking it lets the host forget the dialog.
        let _ = self.dialogs.take::<SignRemoteDialog>();
        for (initials, strokes) in arrived {
            if strokes.iter().all(Vec::is_empty) {
                continue;
            }
            let tool = if initials { FillTool::Initials } else { FillTool::Signature };
            let saved = Some(SavedSignature::Drawn(strokes));
            if initials {
                self.initials = saved;
                self.notify_tr("Initials received. Click on the page to place them.");
            } else {
                self.signature = saved;
                self.notify_tr("Signature received. Click on the page to place it.");
            }
            self.fill_tool = tool;
            self.quick_tool = crate::QuickTool::Fill(tool);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::sync::Arc;

    use craft::host::Wake;
    use egui_kittest::Harness;
    use serde_json::json;

    use super::*;

    fn app() -> PdfCraftApp {
        let info = craft::host::AppInfo { id: "pdfcraft", name: "Gradespace PDF", version: env!("CARGO_PKG_VERSION") };
        let host = craft::host::Host::builder(info).build();
        let (intake, _) = craft::platform::open::FileIntake::new(Wake::none());
        let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::EventClipboard::new(|| 0, |_| Ok(0)));
        let watch = craft::platform::watch::FileWatch::new(Wake::none());
        let services = crate::AppServices::new(Wake::none(), clipboard, None, None, intake, watch);
        PdfCraftApp::with_host(Arc::new(host), services)
    }

    fn request(addr: SocketAddr, raw: &str) -> (u16, String) {
        let mut s = TcpStream::connect(addr).expect("the pairing listens");
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        let status = out.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, out)
    }

    /// The phone: the address and path of a pairing link, and the cookie the first device is given.
    struct Phone {
        addr: SocketAddr,
        path: String,
        cookie: String,
    }

    impl Phone {
        fn open(url: &str) -> Phone {
            let rest = url.strip_prefix("http://").expect("a plain local link");
            let (host, path) = rest.split_once('/').unwrap();
            let addr: SocketAddr = host.parse().unwrap();
            let path = format!("/{path}");
            let (status, reply) = request(addr, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"));
            assert_eq!(status, 200, "{reply}");
            assert!(reply.contains("Gradespace PDF") && reply.contains("Send to the computer"), "the signing page");
            let cookie = reply.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().to_string();
            Phone { addr, path, cookie }
        }

        /// Signs `what` with `strokes` (fractions of the pad) and taps Send.
        fn send(&self, what: char, strokes: &[&[(f32, f32)]]) -> u16 {
            let strokes: Vec<Vec<[f32; 2]>> = strokes.iter().map(|s| s.iter().map(|(x, y)| [*x, *y]).collect()).collect();
            let body = json!({"ch": what.to_string(), "strokes": strokes}).to_string();
            let raw = format!(
                "POST {}char HTTP/1.1\r\nHost: {}\r\nCookie: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                self.path,
                self.addr,
                self.cookie,
                body.len()
            );
            request(self.addr, &raw).0
        }
    }

    fn port_closed(addr: SocketAddr) -> bool {
        TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err()
    }

    /// The dialog shows a QR code; a signature and initials signed on the phone are saved as drawn
    /// ones and their tool is selected; Done closes the port.
    #[test]
    fn a_signature_signed_on_the_phone_is_saved_and_done_closes_the_port() {
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            let mut app = app();
            app.set_option(&cc.egui_ctx, "language", "en").unwrap();
            open(&mut app);
            app
        });
        h.run_steps(2);
        let url = h.state().dialogs.get::<SignRemoteDialog>().expect("the dialog is open").url().to_string();
        assert!(url.starts_with("http://127.0.0.1:"), "tests listen on the loopback");
        let phone = Phone::open(&url);
        assert_eq!(phone.send(SIGNATURE, &[&[(0.1, 0.5), (0.5, 0.2), (0.9, 0.6)], &[(0.2, 0.8), (0.8, 0.8)]]), 200);
        h.run_steps(2);
        let app = h.state();
        let Some(SavedSignature::Drawn(strokes)) = &app.signature else { panic!("the signature is saved as a drawn one") };
        assert_eq!(strokes.len(), 2);
        assert_eq!(strokes[0], vec![[0.1, 0.5], [0.5, 0.2], [0.9, 0.6]]);
        assert_eq!(app.quick_tool, crate::QuickTool::Fill(FillTool::Signature), "ready to click on the page");
        assert!(app.initials.is_none());

        assert_eq!(phone.send(INITIALS, &[&[(0.3, 0.3), (0.4, 0.7)]]), 200);
        assert_eq!(phone.send('x', &[&[(0.3, 0.3), (0.4, 0.7)]]), 400, "only the signature and the initials are taken");
        h.run_steps(2);
        assert!(matches!(&h.state().initials, Some(SavedSignature::Drawn(s)) if s.len() == 1));
        assert!(h.state().dialogs.get::<SignRemoteDialog>().is_some(), "the dialog stays open for more");

        let addr = phone.addr;
        let ctx = h.ctx.clone();
        h.state_mut().dialogs.cancel::<SignRemoteDialog>(&ctx);
        h.run_steps(2);
        assert!(h.state().dialogs.get::<SignRemoteDialog>().is_none());
        assert!(port_closed(addr), "nothing listens once the dialog has closed");
        assert!(!h.state().modal_open());
    }

    /// Pictures of the dialog for a person to look at: `GS_SHOT_DIR=<folder> cargo test … -- --ignored sign_remote`.
    #[test]
    #[ignore = "writes pictures for review"]
    fn pictures_of_the_dialog_in_light_and_dark() {
        let Ok(dir) = std::env::var("GS_SHOT_DIR") else { return };
        for theme in ["light", "dark"] {
            let mut h = Harness::builder().with_size(egui::vec2(1100.0, 720.0)).with_pixels_per_point(2.0).build_eframe(move |cc| {
                crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
                let mut app = app();
                app.set_option(&cc.egui_ctx, "language", "en").unwrap();
                app.set_option(&cc.egui_ctx, "theme", theme).unwrap();
                open(&mut app);
                app
            });
            h.run_steps(4);
            h.render().expect("the picture").save(format!("{dir}/sign-remote-{theme}.png")).expect("saved");
        }
    }
}
