//! Speaking through a camera: sends sound to go2rtc over WebRTC, the only
//! way it takes any, as Frigate's own page does. The offer and answer go
//! through Frigate (`/live/webrtc/api/ws`, with Perch's login, like live
//! video); the sound itself goes straight to go2rtc's WebRTC port (UDP
//! 8555), so that port must be reachable.
//!
//! One thread, for as long as a talk lasts, does it all with `str0m`, which
//! has no threads or sockets of its own. The sound is G.711, which cameras
//! take as it is and needs no codec library.

use crate::g711::{self, Law};
use crate::proxy::percent_encode;
use crate::session::Session;
use crate::sync::lock;
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::eventfd::{EfdFlags, EventFd};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::os::fd::AsFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use str0m::change::SdpAnswer;
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

/// Give up connecting after this long.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);
/// A talk ends by itself after this long, whatever is holding the button.
pub const LONGEST: Duration = Duration::from_secs(60);
/// A microphone that gives nothing for this long is not going to.
const SILENT: Duration = Duration::from_secs(3);
/// How long ending a talk may take.
const HANG_UP_WITHIN: Duration = Duration::from_secs(2);
/// In go2rtc's refusal while it still has the last talk, let go a moment
/// ago. Refusing also ends that one, so the next try gets through.
const STILL_CLOSING: &str = "already set";
/// How long until that next try.
const TRY_AGAIN_IN: Duration = Duration::from_millis(200);
/// Sound goes out in packets this long: `FRAME` samples.
const PACKET: Duration = Duration::from_millis(20);
const FRAME: usize = 160;
/// Keep at most this much sound waiting (half a second): what is
/// said now matters more.
const MOST_WAITING: usize = FRAME * 25;
/// go2rtc's WebRTC port, unless its settings say otherwise.
const GO2RTC_PORT: u16 = 8555;

/// The sounds a camera takes, as go2rtc says in `/api/go2rtc/streams`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accepts {
    pub a: bool,
    pub mu: bool,
}

/// What a stream's cameras take of what Perch can send; none if nothing.
/// go2rtc describes what it sends a camera as "audio, sendonly, PCMA/8000".
pub fn accepts(stream: &Value) -> Option<Accepts> {
    let mut accepts = Accepts::default();
    let producers = stream["producers"].as_array().into_iter().flatten();
    for media in producers.flat_map(|p| p["medias"].as_array().into_iter().flatten()) {
        let mut parts = media.as_str().unwrap_or("").split(',').map(str::trim);
        if parts.next() != Some("audio") || parts.next() != Some("sendonly") {
            continue;
        }
        for codec in parts {
            match codec.trim_end_matches("/1") {
                "PCMA/8000" | "PCMA" => accepts.a = true,
                "PCMU/8000" | "PCMU" => accepts.mu = true,
                _ => {}
            }
        }
    }
    (accepts != Accepts::default()).then_some(accepts)
}

/// Why a talk ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Ended {
    /// It was let go.
    Released,
    /// `LONGEST` passed.
    TooLong,
    /// go2rtc or the camera would not take it: its words.
    Refused(String),
    /// Frigate answered, but go2rtc's port could not be reached.
    Unreachable,
    /// It was cut off, or could not start.
    Failed(String),
}

/// What the user's side and the talking thread share.
pub struct Control {
    wake: EventFd,
    /// Sound from the microphone, not yet sent; and whether to end.
    state: Mutex<(VecDeque<i16>, bool)>,
}

impl Control {
    pub fn new() -> nix::Result<Self> {
        Ok(Self {
            wake: EventFd::from_flags(EfdFlags::EFD_CLOEXEC | EfdFlags::EFD_NONBLOCK)?,
            state: Mutex::default(),
        })
    }

    pub fn hear(&self, samples: impl IntoIterator<Item = i16>) {
        let mut state = lock(&self.state);
        state.0.extend(samples);
        let over = state.0.len().saturating_sub(MOST_WAITING);
        state.0.drain(..over);
        drop(state);
        let _ = self.wake.write(1);
    }

    pub fn end(&self) {
        lock(&self.state).1 = true;
        let _ = self.wake.write(1);
    }

    fn ended(&self) -> bool {
        lock(&self.state).1
    }

    fn frame(&self) -> Option<Vec<i16>> {
        let mut state = lock(&self.state);
        (state.0.len() >= FRAME).then(|| state.0.drain(..FRAME).collect())
    }
}

/// This computer's address on the way to Frigate: go2rtc is most likely
/// there too. Beside Frigate itself that is the loopback, which go2rtc
/// does not use; then the one for the rest of the network. (Connecting a
/// UDP socket sends nothing.)
fn local_address(tcp: &TcpStream) -> std::io::Result<IpAddr> {
    let ip = tcp.local_addr()?.ip();
    if !ip.is_loopback() {
        return Ok(ip);
    }
    let out = UdpSocket::bind("0.0.0.0:0")?;
    Ok(match out.connect("192.0.2.1:9") {
        Ok(()) => out.local_addr()?.ip(),
        Err(_) => ip,
    })
}

struct Talk<'a> {
    ws: crate::session::Socket,
    tcp: TcpStream,
    udp: UdpSocket,
    here: SocketAddr,
    rtc: Rtc,
    mid: Mid,
    /// Waiting for go2rtc's answer.
    pending: Option<str0m::change::SdpPendingOffer>,
    connected: Option<Instant>,
    /// Samples sent: the sound's own clock.
    sent: u64,
    /// The websocket has something to read.
    signalled: bool,
    control: &'a Control,
}

fn failed(e: impl std::fmt::Display) -> Ended {
    Ended::Failed(e.to_string())
}

/// Speak through `stream` until told to end. `on_air` is called once the
/// sound can go through: only then should a microphone open. `tone` sends
/// a tone in place of what `control` hears, for tests.
pub fn run(
    session: &Session,
    stream: &str,
    accepts: Accepts,
    control: &Control,
    tone: bool,
    on_air: impl FnOnce(),
) -> Ended {
    let mut on_air = Some(on_air);
    let mut attempt = || match Talk::start(session, stream, accepts, control) {
        Ok(mut talk) => {
            let ended = talk.go(tone, &mut on_air).unwrap_or_else(|e| e);
            talk.hang_up(ended == Ended::Released);
            ended
        }
        Err(e) => e,
    };
    let ended = attempt();
    if !matches!(&ended, Ended::Refused(why) if why.contains(STILL_CLOSING)) {
        return ended;
    }
    std::thread::sleep(TRY_AGAIN_IN);
    if control.ended() {
        return Ended::Released;
    }
    attempt()
}

impl<'a> Talk<'a> {
    fn start(
        session: &Session,
        stream: &str,
        accepts: Accepts,
        control: &'a Control,
    ) -> Result<Self, Ended> {
        let path = format!("/live/webrtc/api/ws?src={}", percent_encode(stream));
        let mut ws = session.websocket(&path).map_err(failed)?;
        let tcp = crate::session::tcp(&ws)
            .and_then(|t| t.try_clone().ok())
            .ok_or_else(|| failed("no connection"))?;
        // Reads return at once; `wait` does the waiting.
        tcp.set_read_timeout(Some(Duration::from_millis(1)))
            .map_err(failed)?;
        let udp = UdpSocket::bind((local_address(&tcp).map_err(failed)?, 0)).map_err(failed)?;
        udp.set_nonblocking(true).map_err(failed)?;
        let here = udp.local_addr().map_err(failed)?;

        let mut rtc = Rtc::builder()
            .set_crypto_provider(std::sync::Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_pcma(accepts.a, false)
            .enable_pcmu(accepts.mu, false)
            .build(Instant::now());
        rtc.add_local_candidate(Candidate::host(here, "udp").map_err(failed)?);
        // go2rtc names its own addresses, but in a container they may not
        // be ones reached from here: try Frigate's address too.
        if let Ok(there) = tcp.peer_addr() {
            if let Ok(c) = Candidate::host(SocketAddr::new(there.ip(), GO2RTC_PORT), "udp") {
                rtc.add_remote_candidate(c);
            }
        }
        let mut changes = rtc.sdp_api();
        let mid = changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (offer, pending) = changes.apply().ok_or_else(|| failed("nothing to offer"))?;
        let offer = json!({ "type": "webrtc/offer", "value": offer.to_sdp_string() });
        ws.send(tungstenite::Message::text(offer.to_string()))
            .map_err(failed)?;
        Ok(Self {
            ws,
            tcp,
            udp,
            here,
            rtc,
            mid,
            pending: Some(pending),
            connected: None,
            sent: 0,
            // What came with the handshake shows only by reading.
            signalled: true,
            control,
        })
    }

    fn go(&mut self, tone: bool, on_air: &mut Option<impl FnOnce()>) -> Result<Ended, Ended> {
        let started = Instant::now();
        loop {
            let next = self.poll_output()?;
            if self.control.ended() {
                return Ok(Ended::Released);
            }
            let now = Instant::now();
            let mut until = next;
            if let Some(connected) = self.connected {
                if let Some(on_air) = on_air.take() {
                    on_air();
                }
                if now >= connected + LONGEST {
                    return Ok(Ended::TooLong);
                }
                until = until.min(connected + LONGEST);
                let frame = if tone {
                    let packets = u32::try_from(self.sent / FRAME as u64).unwrap_or(u32::MAX);
                    let due = connected + PACKET * packets;
                    until = until.min(due);
                    (now >= due).then(|| tone_frame(self.sent))
                } else {
                    self.control.frame()
                };
                if let Some(frame) = frame {
                    self.send(&frame, now)?;
                    continue;
                }
                // Denied to Perch, unplugged, or none there.
                if self.sent == 0 && now >= connected + SILENT {
                    return Err(failed("nothing comes from the microphone"));
                }
            } else {
                if now >= started + CONNECT_WITHIN {
                    return Err(if self.pending.is_some() {
                        failed("Frigate did not answer")
                    } else {
                        Ended::Unreachable
                    });
                }
                until = until.min(started + CONNECT_WITHIN);
            }
            self.step(until)?;
        }
    }

    /// Take what comes in, waiting for it no later than `until`.
    fn step(&mut self, until: Instant) -> Result<(), Ended> {
        if self.signalled {
            self.read_signals()?;
        }
        self.signalled = self.wait(until.saturating_duration_since(Instant::now()));
        self.read_packets()?;
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .map_err(failed)
    }

    /// Tell go2rtc it is over, so it lets go of the camera now and not
    /// when it notices the silence: until then it may refuse the next talk.
    /// It can only be told once connected, so a talk let go before that is
    /// first seen through (`finish`), without sound.
    fn hang_up(&mut self, finish: bool) {
        let give_up = Instant::now() + HANG_UP_WITHIN;
        while finish && self.connected.is_none() && Instant::now() < give_up {
            let Ok(next) = self.poll_output() else { break };
            if self.step(next.min(give_up)).is_err() {
                break;
            }
        }
        let _ = self.rtc.close();
        while self.rtc.is_alive() && Instant::now() < give_up {
            let Ok(next) = self.poll_output() else { break };
            if self.rtc.is_alive() && self.step(next.min(give_up)).is_err() {
                break;
            }
        }
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
    }

    /// Send what waits to go out; when `str0m` next wants the time.
    fn poll_output(&mut self) -> Result<Instant, Ended> {
        loop {
            match self.rtc.poll_output().map_err(failed)? {
                Output::Timeout(at) => return Ok(at),
                Output::Transmit(t) => {
                    // A lost packet, or an address out of reach: the next
                    // may do better.
                    let _ = self.udp.send_to(&t.contents, t.destination);
                }
                Output::Event(Event::Connected) => {
                    self.connected.get_or_insert_with(Instant::now);
                }
                Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                )) if self.connected.is_some() => {
                    return Err(failed("the connection to go2rtc was lost"));
                }
                Output::Event(Event::Closed) => {
                    return Err(failed("go2rtc ended the connection"));
                }
                Output::Event(_) => {}
            }
        }
    }

    /// go2rtc's side of the setting up.
    fn read_signals(&mut self) -> Result<(), Ended> {
        loop {
            match self.ws.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    let message: Value = serde_json::from_str(&text).unwrap_or_default();
                    let value = message["value"].as_str().unwrap_or("");
                    match message["type"].as_str() {
                        Some("webrtc/answer") => {
                            let answer = SdpAnswer::from_sdp_string(value).map_err(failed)?;
                            if let Some(pending) = self.pending.take() {
                                self.rtc
                                    .sdp_api()
                                    .accept_answer(pending, answer)
                                    .map_err(failed)?;
                                self.poll_output()?;
                            }
                        }
                        Some("webrtc/candidate") => {
                            // Names to look up (mDNS) and TCP are left out.
                            if let Ok(c) = Candidate::from_sdp_string(value) {
                                if c.proto() == Protocol::Udp {
                                    self.rtc.add_remote_candidate(c);
                                    self.poll_output()?;
                                }
                            }
                        }
                        Some("error") => return Err(Ended::Refused(value.to_owned())),
                        _ => {}
                    }
                }
                Ok(tungstenite::Message::Close(_)) => {
                    return Err(failed("closed by the server"));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return Ok(());
                }
                Err(e) => return Err(failed(e)),
            }
        }
    }

    fn read_packets(&mut self) -> Result<(), Ended> {
        let mut buffer = [0; 2000];
        while let Ok((n, from)) = self.udp.recv_from(&mut buffer) {
            let Ok(packet) = Receive::new(Protocol::Udp, from, self.here, &buffer[..n]) else {
                continue; // not WebRTC's
            };
            self.rtc
                .handle_input(Input::Receive(Instant::now(), packet))
                .map_err(failed)?;
            self.poll_output()?;
        }
        Ok(())
    }

    fn send(&mut self, samples: &[i16], now: Instant) -> Result<(), Ended> {
        let time = MediaTime::new(self.sent, Frequency::EIGHT_KHZ);
        self.sent += samples.len() as u64;
        let Some(writer) = self.rtc.writer(self.mid) else {
            return Err(Ended::Refused("the camera takes no sound".to_owned()));
        };
        // The one go2rtc chose for the camera.
        let chosen = writer.payload_params().find_map(|p| {
            let law = match p.spec().codec {
                Codec::PCMA => Law::A,
                Codec::PCMU => Law::Mu,
                _ => return None,
            };
            Some((p.pt(), law))
        });
        let Some((pt, law)) = chosen else {
            return Err(Ended::Refused("the camera takes no sound".to_owned()));
        };
        let data: Vec<u8> = samples.iter().map(|&s| g711::encode(law, s)).collect();
        writer.write(pt, now, time, data).map_err(failed)
    }

    /// Wait for sound, a packet, a signal, the end, or `most` to pass;
    /// whether there is a signal to read.
    fn wait(&self, most: Duration) -> bool {
        let most = PollTimeout::try_from(most + Duration::from_millis(1))
            .unwrap_or(PollTimeout::from(1000u16));
        let mut fds = [
            PollFd::new(self.tcp.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.udp.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.control.wake.as_fd(), PollFlags::POLLIN),
        ];
        if poll(&mut fds, most).is_err_and(|e| e != nix::errno::Errno::EINTR) {
            std::thread::sleep(PACKET); // rather than spin
        }
        let signalled = fds[0].any().unwrap_or(false);
        let _ = self.control.wake.read();
        signalled
    }
}

/// A test tone: 1000 Hz, a quarter of full scale.
fn tone_frame(from: u64) -> Vec<i16> {
    const WAVE: [i16; 8] = [0, 5793, 8192, 5793, 0, -5793, -8192, -5793];
    (from..from + FRAME as u64)
        .map(|i| WAVE[usize::try_from(i % 8).unwrap_or(0)])
        .collect()
}

#[cfg(test)]
#[allow(clippy::cast_precision_loss)] // sums over a few seconds of sound
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use str0m::change::SdpOffer;

    #[test]
    fn knows_which_cameras_take_sound() {
        let stream = |medias: &[&str]| json!({ "producers": [{ "medias": medias }] });
        assert_eq!(accepts(&stream(&["video, recvonly, H264"])), None);
        assert_eq!(accepts(&stream(&["audio, recvonly, PCMA/8000"])), None);
        assert_eq!(
            accepts(&stream(&[
                "audio, recvonly, MPEG4-GENERIC/16000",
                "audio, sendonly, PCMA/8000"
            ])),
            Some(Accepts { a: true, mu: false })
        );
        assert_eq!(
            accepts(&stream(&["audio, sendonly, OPUS/48000/2, PCMU/8000/1"])),
            Some(Accepts { a: false, mu: true })
        );
        // Not what Perch sends.
        assert_eq!(accepts(&stream(&["audio, sendonly, OPUS/48000/2"])), None);
        assert_eq!(accepts(&stream(&["audio, sendonly, PCMA/16000"])), None);
        assert_eq!(accepts(&json!({ "producers": null })), None);
        assert_eq!(accepts(&json!("no")), None);
    }

    #[test]
    fn keeps_only_the_latest_sound() {
        let control = Control::new().unwrap();
        assert_eq!(control.frame(), None);
        control.hear(vec![1; MOST_WAITING]);
        control.hear(vec![2; FRAME]);
        let mut frames = 0;
        let mut last = Vec::new();
        while let Some(f) = control.frame() {
            frames += 1;
            last = f;
        }
        assert_eq!(frames, MOST_WAITING / FRAME);
        assert_eq!(last, [2; FRAME]);
    }

    /// go2rtc's part, played by another WebRTC peer on this computer: takes
    /// one offer, answers (or refuses) it, and hands on the sound it hears.
    fn go2rtc(
        refusals: &'static [&'static str],
        takes: bool,
    ) -> (String, mpsc::Receiver<Vec<u8>>, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, heard) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let offered = || {
                let (tcp, _) = listener.accept().unwrap();
                let raw = tcp.try_clone().unwrap();
                let mut ws = tungstenite::accept(tcp).unwrap();
                let offer: Value = match ws.read().unwrap() {
                    tungstenite::Message::Text(t) => serde_json::from_str(&t).unwrap(),
                    m => panic!("{m:?}"),
                };
                assert_eq!(offer["type"], "webrtc/offer");
                let say = move |kind: &str, value: String| {
                    let message = json!({ "type": kind, "value": value }).to_string();
                    ws.send(tungstenite::Message::text(message)).unwrap();
                };
                (raw, offer, say)
            };
            for why in refusals {
                let (_raw, _offer, mut say) = offered();
                say("error", (*why).to_owned());
            }
            if !takes {
                return;
            }
            let (raw, offer, mut say) = offered();
            let udp = UdpSocket::bind((local_address(&raw).unwrap(), 0)).unwrap();
            let here = udp.local_addr().unwrap();
            let mut rtc = Rtc::builder()
                .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
                .clear_codecs()
                .enable_pcma(true, false)
                .build(Instant::now());
            let candidate = Candidate::host(here, "udp").unwrap();
            let named = candidate.to_sdp_string();
            rtc.add_local_candidate(candidate);
            let offer = SdpOffer::from_sdp_string(offer["value"].as_str().unwrap()).unwrap();
            let answer = rtc.sdp_api().accept_offer(offer).unwrap();
            say("webrtc/answer", answer.to_sdp_string());
            say("webrtc/candidate", named);
            let mut buffer = [0; 2000];
            loop {
                let until = match rtc.poll_output().unwrap() {
                    Output::Timeout(at) => at,
                    Output::Transmit(t) => {
                        let _ = udp.send_to(&t.contents, t.destination);
                        continue;
                    }
                    Output::Event(Event::MediaData(d)) => {
                        if tx.send(d.data.to_vec()).is_err() {
                            return;
                        }
                        continue;
                    }
                    Output::Event(_) => continue,
                };
                let wait = until.saturating_duration_since(Instant::now());
                udp.set_read_timeout(Some(wait.max(Duration::from_millis(1))))
                    .unwrap();
                let input = match udp.recv_from(&mut buffer) {
                    Ok((n, from)) => {
                        let Ok(r) = Receive::new(Protocol::Udp, from, here, &buffer[..n]) else {
                            continue;
                        };
                        Input::Receive(Instant::now(), r)
                    }
                    Err(_) => Input::Timeout(Instant::now()),
                };
                rtc.handle_input(input).unwrap();
            }
        });
        (base, heard, thread)
    }

    /// How strong 1000 Hz is in the sound, as a part of all of it.
    fn tone_in(sound: &[i16]) -> f64 {
        let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
        for (i, &s) in sound.iter().enumerate() {
            let s = f64::from(s);
            let turn = std::f64::consts::TAU * (i % 8) as f64 / 8.0;
            re += s * turn.cos();
            im += s * turn.sin();
            all += s * s;
        }
        2.0 * (re * re + im * im) / (all * sound.len() as f64)
    }

    #[test]
    fn a_tone_reaches_the_other_end() {
        let (base, heard, server) = go2rtc(&[], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Arc::new(Control::new().unwrap());
        let (tell, on_air) = mpsc::channel();
        let talking = std::thread::spawn({
            let control = Arc::clone(&control);
            let accepts = Accepts { a: true, mu: true };
            move || {
                run(&session, "drive way", accepts, &control, true, || {
                    tell.send(()).unwrap();
                })
            }
        });
        let wait = Duration::from_secs(10);
        on_air.recv_timeout(wait).unwrap();
        let mut sound = Vec::new();
        while sound.len() < 4000 {
            let packet = heard.recv_timeout(wait).unwrap();
            sound.extend(packet.iter().map(|&b| g711::decode(Law::A, b)));
        }
        assert!(tone_in(&sound) > 0.99, "{}", tone_in(&sound));
        control.end();
        assert_eq!(talking.join().unwrap(), Ended::Released);
        drop(heard);
        drop(server); // ends when its socket has been quiet
    }

    #[test]
    fn says_when_the_camera_refuses() {
        let (base, _heard, server) = go2rtc(&["streams: codecs not matched"], false);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        let accepts = Accepts { a: true, mu: false };
        let ended = run(&session, "drive", accepts, &control, true, || {
            panic!("never on air")
        });
        assert_eq!(
            ended,
            Ended::Refused("streams: codecs not matched".to_owned())
        );
        server.join().unwrap();
    }

    #[test]
    fn tries_again_while_the_last_talk_closes() {
        const BUSY: &str = "webrtc/offer: streams: exec: Stdin already set";
        let (base, heard, server) = go2rtc(&[BUSY], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Arc::new(Control::new().unwrap());
        let ending = Arc::clone(&control);
        let accepts = Accepts { a: true, mu: false };
        let ended = run(&session, "drive", accepts, &control, true, move || {
            std::thread::spawn(move || {
                heard.recv_timeout(Duration::from_secs(10)).unwrap();
                ending.end();
            });
        });
        assert_eq!(ended, Ended::Released);
        drop(server); // ends when its socket has been quiet

        // Once: then it is for the user to know.
        let (base, _heard, server) = go2rtc(&[BUSY, BUSY], false);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        let ended = run(&session, "drive", accepts, &control, true, || {
            panic!("never on air")
        });
        assert_eq!(ended, Ended::Refused(BUSY.to_owned()));
        server.join().unwrap();
    }

    /// Against a real go2rtc, at the stream `PERCH_GO2RTC_STREAM`,
    /// behind Frigate's routes at `PERCH_GO2RTC`. Three times, as someone
    /// who lets go and presses again. What it heard is for the caller to
    /// check.
    #[test]
    #[ignore = "needs a go2rtc: set PERCH_GO2RTC and PERCH_GO2RTC_STREAM"]
    fn talks_to_go2rtc() {
        let base = std::env::var("PERCH_GO2RTC").unwrap();
        let stream = std::env::var("PERCH_GO2RTC_STREAM").unwrap();
        let session = Session::new(&base, "", &base, Vec::new());
        // Let go before it connects, first.
        for held in [0, 2, 2] {
            let control = Arc::new(Control::new().unwrap());
            let ending = Arc::clone(&control);
            if held == 0 {
                control.end();
            }
            let accepts = Accepts { a: true, mu: true };
            let ended = run(&session, &stream, accepts, &control, true, move || {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(held));
                    ending.end();
                });
            });
            assert_eq!(ended, Ended::Released);
        }
    }
}
