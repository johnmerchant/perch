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

const CONNECT_WITHIN: Duration = Duration::from_secs(10);
pub const LONGEST_TALK: Duration = Duration::from_secs(60);
const SILENT_MICROPHONE_GIVEN_UP_AFTER: Duration = Duration::from_secs(3);
const HANG_UP_WITHIN: Duration = Duration::from_secs(2);
const REFUSAL_THAT_ENDS_THE_LAST_TALK: &str = "already set";
const LAST_TALK_CLOSES_WITHIN: Duration = Duration::from_millis(200);
const PACKET_DURATION: Duration = Duration::from_millis(20);
const PAUSE_RATHER_THAN_SPIN: Duration = PACKET_DURATION;
const SAMPLES_PER_PACKET: usize = 160;
const MOST_SAMPLES_WAITING: usize = SAMPLES_PER_PACKET * 25;
const GO2RTC_DEFAULT_WEBRTC_PORT: u16 = 8555;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accepts {
    pub a_law: bool,
    pub mu_law: bool,
}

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
                "PCMA/8000" | "PCMA" => accepts.a_law = true,
                "PCMU/8000" | "PCMU" => accepts.mu_law = true,
                _ => {}
            }
        }
    }
    (accepts != Accepts::default()).then_some(accepts)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ended {
    Released,
    TooLong,
    Refused(String),
    WebrtcPortUnreachable,
    Failed(String),
}

#[derive(Default)]
struct ControlState {
    unsent: VecDeque<i16>,
    ended: bool,
}

pub struct Control {
    wake: EventFd,
    state: Mutex<ControlState>,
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
        state.unsent.extend(samples);
        let over = state.unsent.len().saturating_sub(MOST_SAMPLES_WAITING);
        state.unsent.drain(..over);
        drop(state);
        let _ = self.wake.write(1);
    }

    pub fn end(&self) {
        lock(&self.state).ended = true;
        let _ = self.wake.write(1);
    }

    fn ended(&self) -> bool {
        lock(&self.state).ended
    }

    fn frame(&self) -> Option<Vec<i16>> {
        let mut state = lock(&self.state);
        (state.unsent.len() >= SAMPLES_PER_PACKET)
            .then(|| state.unsent.drain(..SAMPLES_PER_PACKET).collect())
    }
}

fn address_go2rtc_can_answer(tcp: &TcpStream) -> std::io::Result<IpAddr> {
    const OUTSIDE_BUT_NEVER_SENT_TO: &str = "192.0.2.1:9";
    let ip = tcp.local_addr()?.ip();
    let go2rtc_ignores_it = ip.is_loopback();
    if !go2rtc_ignores_it {
        return Ok(ip);
    }
    let out = UdpSocket::bind("0.0.0.0:0")?;
    Ok(match out.connect(OUTSIDE_BUT_NEVER_SENT_TO) {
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
    unanswered_offer: Option<str0m::change::SdpPendingOffer>,
    connected: Option<Instant>,
    samples_sent: u64,
    signal_waiting: bool,
    control: &'a Control,
}

fn failed(e: impl std::fmt::Display) -> Ended {
    Ended::Failed(e.to_string())
}

pub fn run(
    session: &Session,
    stream: &str,
    accepts: Accepts,
    control: &Control,
    test_tone: bool,
    may_open_microphone: impl FnOnce(),
) -> Ended {
    let mut may_open_microphone = Some(may_open_microphone);
    let mut attempt = || match Talk::start(session, stream, accepts, control) {
        Ok(mut talk) => {
            let ended = talk
                .go(test_tone, &mut may_open_microphone)
                .unwrap_or_else(|e| e);
            talk.free_the_camera_now(ended == Ended::Released);
            ended
        }
        Err(e) => e,
    };
    let ended = attempt();
    if !matches!(&ended, Ended::Refused(why) if why.contains(REFUSAL_THAT_ENDS_THE_LAST_TALK)) {
        return ended;
    }
    std::thread::sleep(LAST_TALK_CLOSES_WITHIN);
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
        let shortest_read = Duration::from_millis(1);
        tcp.set_read_timeout(Some(shortest_read)).map_err(failed)?;
        let udp = UdpSocket::bind((address_go2rtc_can_answer(&tcp).map_err(failed)?, 0))
            .map_err(failed)?;
        udp.set_nonblocking(true).map_err(failed)?;
        let here = udp.local_addr().map_err(failed)?;

        let mut rtc = Rtc::builder()
            .set_crypto_provider(std::sync::Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_pcma(accepts.a_law, false)
            .enable_pcmu(accepts.mu_law, false)
            .build(Instant::now());
        rtc.add_local_candidate(Candidate::host(here, "udp").map_err(failed)?);
        if let Ok(there) = tcp.peer_addr() {
            let go2rtc_beside_frigate = SocketAddr::new(there.ip(), GO2RTC_DEFAULT_WEBRTC_PORT);
            if let Ok(c) = Candidate::host(go2rtc_beside_frigate, "udp") {
                rtc.add_remote_candidate(c);
            }
        }
        let mut changes = rtc.sdp_api();
        let mid = changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (offer, unanswered_offer) =
            changes.apply().ok_or_else(|| failed("nothing to offer"))?;
        let offer = json!({ "type": "webrtc/offer", "value": offer.to_sdp_string() });
        ws.send(tungstenite::Message::text(offer.to_string()))
            .map_err(failed)?;
        let handshake_may_have_brought_signals = true;
        Ok(Self {
            ws,
            tcp,
            udp,
            here,
            rtc,
            mid,
            unanswered_offer: Some(unanswered_offer),
            connected: None,
            samples_sent: 0,
            signal_waiting: handshake_may_have_brought_signals,
            control,
        })
    }

    fn go(
        &mut self,
        test_tone: bool,
        may_open_microphone: &mut Option<impl FnOnce()>,
    ) -> Result<Ended, Ended> {
        let started = Instant::now();
        loop {
            let next = self.poll_output()?;
            if self.control.ended() {
                return Ok(Ended::Released);
            }
            let now = Instant::now();
            let mut until = next;
            if let Some(connected) = self.connected {
                if let Some(may_open_microphone) = may_open_microphone.take() {
                    may_open_microphone();
                }
                if now >= connected + LONGEST_TALK {
                    return Ok(Ended::TooLong);
                }
                until = until.min(connected + LONGEST_TALK);
                let frame = if test_tone {
                    let packets = u32::try_from(self.samples_sent / SAMPLES_PER_PACKET as u64)
                        .unwrap_or(u32::MAX);
                    let due = connected + PACKET_DURATION * packets;
                    until = until.min(due);
                    (now >= due).then(|| test_tone_frame(self.samples_sent))
                } else {
                    self.control.frame()
                };
                if let Some(frame) = frame {
                    self.send(&frame, now)?;
                    continue;
                }
                let microphone_gives_nothing =
                    self.samples_sent == 0 && now >= connected + SILENT_MICROPHONE_GIVEN_UP_AFTER;
                if microphone_gives_nothing {
                    return Err(failed("nothing comes from the microphone"));
                }
            } else {
                if now >= started + CONNECT_WITHIN {
                    return Err(if self.unanswered_offer.is_some() {
                        failed("Frigate did not answer")
                    } else {
                        Ended::WebrtcPortUnreachable
                    });
                }
                until = until.min(started + CONNECT_WITHIN);
            }
            self.step(until)?;
        }
    }

    fn step(&mut self, until: Instant) -> Result<(), Ended> {
        if self.signal_waiting {
            self.read_signals()?;
        }
        self.signal_waiting = self.wait(until.saturating_duration_since(Instant::now()));
        self.read_packets()?;
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .map_err(failed)
    }

    fn free_the_camera_now(&mut self, connect_first_so_go2rtc_hears: bool) {
        let give_up = Instant::now() + HANG_UP_WITHIN;
        while connect_first_so_go2rtc_hears && self.connected.is_none() && Instant::now() < give_up
        {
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

    fn poll_output(&mut self) -> Result<Instant, Ended> {
        loop {
            match self.rtc.poll_output().map_err(failed)? {
                Output::Timeout(at) => return Ok(at),
                Output::Transmit(t) => {
                    let _may_be_lost = self.udp.send_to(&t.contents, t.destination);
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

    fn read_signals(&mut self) -> Result<(), Ended> {
        loop {
            match self.ws.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    let message: Value = serde_json::from_str(&text).unwrap_or_default();
                    let value = message["value"].as_str().unwrap_or("");
                    match message["type"].as_str() {
                        Some("webrtc/answer") => {
                            let answer = SdpAnswer::from_sdp_string(value).map_err(failed)?;
                            if let Some(unanswered_offer) = self.unanswered_offer.take() {
                                self.rtc
                                    .sdp_api()
                                    .accept_answer(unanswered_offer, answer)
                                    .map_err(failed)?;
                                self.poll_output()?;
                            }
                        }
                        Some("webrtc/candidate") => {
                            if let Ok(numeric_address) = Candidate::from_sdp_string(value) {
                                if numeric_address.proto() == Protocol::Udp {
                                    self.rtc.add_remote_candidate(numeric_address);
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
            let Ok(webrtc_packet) = Receive::new(Protocol::Udp, from, self.here, &buffer[..n])
            else {
                continue;
            };
            self.rtc
                .handle_input(Input::Receive(Instant::now(), webrtc_packet))
                .map_err(failed)?;
            self.poll_output()?;
        }
        Ok(())
    }

    fn send(&mut self, samples: &[i16], now: Instant) -> Result<(), Ended> {
        let time = MediaTime::new(self.samples_sent, Frequency::EIGHT_KHZ);
        self.samples_sent += samples.len() as u64;
        let Some(writer) = self.rtc.writer(self.mid) else {
            return Err(Ended::Refused("the camera takes no sound".to_owned()));
        };
        let chosen_by_go2rtc = writer.payload_params().find_map(|p| {
            let law = match p.spec().codec {
                Codec::PCMA => Law::A,
                Codec::PCMU => Law::Mu,
                _ => return None,
            };
            Some((p.pt(), law))
        });
        let Some((pt, law)) = chosen_by_go2rtc else {
            return Err(Ended::Refused("the camera takes no sound".to_owned()));
        };
        let data: Vec<u8> = samples.iter().map(|&s| g711::encode(law, s)).collect();
        writer.write(pt, now, time, data).map_err(failed)
    }

    fn wait(&self, most: Duration) -> bool {
        let most = PollTimeout::try_from(most + Duration::from_millis(1))
            .unwrap_or(PollTimeout::from(1000u16));
        let mut fds = [
            PollFd::new(self.tcp.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.udp.as_fd(), PollFlags::POLLIN),
            PollFd::new(self.control.wake.as_fd(), PollFlags::POLLIN),
        ];
        if poll(&mut fds, most).is_err_and(|e| e != nix::errno::Errno::EINTR) {
            std::thread::sleep(PAUSE_RATHER_THAN_SPIN);
        }
        let signal_waiting = fds[0].any().unwrap_or(false);
        let _ = self.control.wake.read();
        signal_waiting
    }
}

fn test_tone_frame(from: u64) -> Vec<i16> {
    const QUARTER_SCALE_1000_HZ: [i16; 8] = [0, 5793, 8192, 5793, 0, -5793, -8192, -5793];
    (from..from + SAMPLES_PER_PACKET as u64)
        .map(|i| QUARTER_SCALE_1000_HZ[usize::try_from(i % 8).unwrap_or(0)])
        .collect()
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    reason = "sums over a few seconds of sound"
)]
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
            Some(Accepts {
                a_law: true,
                mu_law: false
            })
        );
        assert_eq!(
            accepts(&stream(&["audio, sendonly, OPUS/48000/2, PCMU/8000/1"])),
            Some(Accepts {
                a_law: false,
                mu_law: true
            })
        );
    }

    #[test]
    fn cameras_taking_only_what_perch_cannot_send_do_not_count() {
        let stream = |medias: &[&str]| json!({ "producers": [{ "medias": medias }] });
        assert_eq!(accepts(&stream(&["audio, sendonly, OPUS/48000/2"])), None);
        assert_eq!(accepts(&stream(&["audio, sendonly, PCMA/16000"])), None);
        assert_eq!(accepts(&json!({ "producers": null })), None);
        assert_eq!(accepts(&json!("no")), None);
    }

    #[test]
    fn keeps_only_the_latest_sound() {
        let control = Control::new().unwrap();
        assert_eq!(control.frame(), None);
        control.hear(vec![1; MOST_SAMPLES_WAITING]);
        control.hear(vec![2; SAMPLES_PER_PACKET]);
        let mut frames = 0;
        let mut last = Vec::new();
        while let Some(f) = control.frame() {
            frames += 1;
            last = f;
        }
        assert_eq!(frames, MOST_SAMPLES_WAITING / SAMPLES_PER_PACKET);
        assert_eq!(last, [2; SAMPLES_PER_PACKET]);
    }

    fn fake_go2rtc(
        refusals: &'static [&'static str],
        then_accepts: bool,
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
            if !then_accepts {
                return;
            }
            let (raw, offer, mut say) = offered();
            let udp = UdpSocket::bind((address_go2rtc_can_answer(&raw).unwrap(), 0)).unwrap();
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

    fn share_of_1000_hz(sound: &[i16]) -> f64 {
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
        let (base, heard, server) = fake_go2rtc(&[], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Arc::new(Control::new().unwrap());
        let (tell, may_open_microphone) = mpsc::channel();
        let talking = std::thread::spawn({
            let control = Arc::clone(&control);
            let accepts = Accepts {
                a_law: true,
                mu_law: true,
            };
            move || {
                run(&session, "drive way", accepts, &control, true, || {
                    tell.send(()).unwrap();
                })
            }
        });
        let wait = Duration::from_secs(10);
        may_open_microphone.recv_timeout(wait).unwrap();
        let mut sound = Vec::new();
        while sound.len() < 4000 {
            let packet = heard.recv_timeout(wait).unwrap();
            sound.extend(packet.iter().map(|&b| g711::decode(Law::A, b)));
        }
        assert!(
            share_of_1000_hz(&sound) > 0.99,
            "{}",
            share_of_1000_hz(&sound)
        );
        control.end();
        assert_eq!(talking.join().unwrap(), Ended::Released);
        drop(heard);
        drop(server);
    }

    #[test]
    fn a_refused_talk_says_why_and_never_opens_the_microphone() {
        let (base, _heard, server) = fake_go2rtc(&["streams: codecs not matched"], false);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        let accepts = Accepts {
            a_law: true,
            mu_law: false,
        };
        let ended = run(&session, "drive", accepts, &control, true, || {
            panic!("the microphone may not open")
        });
        assert_eq!(
            ended,
            Ended::Refused("streams: codecs not matched".to_owned())
        );
        server.join().unwrap();
    }

    #[test]
    fn a_talk_let_go_before_connecting_never_opens_the_microphone() {
        let (base, _heard, server) = fake_go2rtc(&[], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        control.end();
        let accepts = Accepts {
            a_law: true,
            mu_law: false,
        };
        let ended = run(&session, "drive", accepts, &control, false, || {
            panic!("the microphone may not open")
        });
        assert_eq!(ended, Ended::Released);
        drop(server);
    }

    #[test]
    fn a_microphone_that_gives_nothing_ends_the_talk() {
        let (base, _heard, server) = fake_go2rtc(&[], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        let accepts = Accepts {
            a_law: true,
            mu_law: false,
        };
        let ended = run(&session, "drive", accepts, &control, false, || ());
        assert_eq!(ended, failed("nothing comes from the microphone"));
        drop(server);
    }

    const LAST_TALK_NOT_CLOSED: &str = "webrtc/offer: streams: exec: Stdin already set";

    #[test]
    fn a_talk_gets_through_once_the_last_one_has_closed() {
        let (base, heard, server) = fake_go2rtc(&[LAST_TALK_NOT_CLOSED], true);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Arc::new(Control::new().unwrap());
        let ending = Arc::clone(&control);
        let accepts = Accepts {
            a_law: true,
            mu_law: false,
        };
        let ended = run(&session, "drive", accepts, &control, true, move || {
            std::thread::spawn(move || {
                heard.recv_timeout(Duration::from_secs(10)).unwrap();
                ending.end();
            });
        });
        assert_eq!(ended, Ended::Released);
        drop(server);
    }

    #[test]
    fn a_last_talk_that_stays_open_is_retried_only_once_then_told() {
        let (base, _heard, server) =
            fake_go2rtc(&[LAST_TALK_NOT_CLOSED, LAST_TALK_NOT_CLOSED], false);
        let session = Session::new(&base, "", &base, Vec::new());
        let control = Control::new().unwrap();
        let accepts = Accepts {
            a_law: true,
            mu_law: false,
        };
        let ended = run(&session, "drive", accepts, &control, true, || {
            panic!("the microphone may not open")
        });
        assert_eq!(ended, Ended::Refused(LAST_TALK_NOT_CLOSED.to_owned()));
        server.join().unwrap();
    }

    #[test]
    #[ignore = "needs a go2rtc: set PERCH_GO2RTC and PERCH_GO2RTC_STREAM"]
    fn talks_to_a_real_go2rtc_again_after_letting_go() {
        let base = std::env::var("PERCH_GO2RTC").unwrap();
        let stream = std::env::var("PERCH_GO2RTC_STREAM").unwrap();
        let session = Session::new(&base, "", &base, Vec::new());
        let before_it_connects = 0;
        for held_seconds in [before_it_connects, 2, 2] {
            let control = Arc::new(Control::new().unwrap());
            let ending = Arc::clone(&control);
            if held_seconds == before_it_connects {
                control.end();
            }
            let accepts = Accepts {
                a_law: true,
                mu_law: true,
            };
            let ended = run(&session, &stream, accepts, &control, true, move || {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(held_seconds));
                    ending.end();
                });
            });
            assert_eq!(ended, Ended::Released);
        }
    }
}
