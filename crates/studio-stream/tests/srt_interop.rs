//! The SRT listener against libsrt's own receiver (srt-live-transmit), with
//! real H.264: plain, two receivers at once, encryption, and 5% packet loss.
//! Set SRT_LIVE_TRANSMIT to test against a particular libsrt build.

mod common;

use common::*;
use std::net::UdpSocket;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use studio_stream::srt::{Event, SrtServer};
use studio_stream::ts::TsMuxer;

fn slt() -> String {
    std::env::var("SRT_LIVE_TRANSMIT").unwrap_or_else(|_| "srt-live-transmit".into())
}

struct Receiver {
    child: Child,
    out: String,
    err: String,
}

fn receiver(port: u16, name: &str, passphrase: &str) -> Receiver {
    let out = tmp(&format!("{name}.ts"));
    let err = tmp(&format!("{name}.err"));
    let mut url = format!("srt://127.0.0.1:{port}?mode=caller&latency=120");
    if !passphrase.is_empty() {
        url.push_str(&format!("&passphrase={passphrase}"));
    }
    let child = Command::new(slt())
        .args(["-q", &url, "file://con"])
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .stdin(Stdio::null())
        .spawn()
        .expect("srt-live-transmit runs");
    Receiver { child, out, err }
}

impl Receiver {
    fn finish(mut self) -> (usize, String, String) {
        // SIGINT lets it close the connection properly.
        unsafe_sigint(self.child.id());
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if self.child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let (frames, decode_err) = decode_frames(&self.out);
        let srt_err = std::fs::read_to_string(&self.err).unwrap_or_default();
        (frames, decode_err, srt_err)
    }
}

fn unsafe_sigint(pid: u32) {
    let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
}

/// libsrt's own error lines look like "12:34:56.789012/*E:SRT.in: ...".
fn complaints(srt_err: &str) -> Vec<String> {
    srt_err.lines().filter(|l| l.contains("*E:SRT.") || l.contains("INVALID SIZE")).map(String::from).collect()
}

fn wait_for(cond: impl Fn() -> bool, secs: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Play the clip into the server in real time.
fn play(server: &SrtServer, clip: &(studio_stream::AvcConfig, Vec<studio_stream::VideoFrame>)) {
    let mut mux = TsMuxer::new(true);
    let start = Instant::now();
    for f in &clip.1 {
        let due = Duration::from_micros(f.pts_us);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
        let mut ts = Vec::new();
        mux.write(&clip.0, f, &mut ts);
        server.send_ts(&ts);
    }
    std::thread::sleep(Duration::from_millis(600)); // let the latency window drain
}

fn tools() -> bool {
    let ok = have("ffmpeg", &["-version"]) && have(&slt(), &["-version"]);
    if !ok {
        eprintln!("skipping: needs ffmpeg and srt-live-transmit");
    }
    ok
}

#[test]
fn plain_and_two_receivers() {
    if !tools() {
        return;
    }
    let clip = h264_clip(60);
    let server = SrtServer::bind(0, 120, "").unwrap();
    let a = receiver(server.port(), "plain-a", "");
    let b = receiver(server.port(), "plain-b", "");
    assert!(wait_for(|| server.receivers() == 2, 10), "both receivers connected");
    play(&server, &clip);
    let stats = server.stats();
    assert!(stats.peers.iter().all(|p| p.latency_ms == 120 && p.packets > 0));
    for (name, r) in [("a", a), ("b", b)] {
        let (frames, decode_err, srt_err) = r.finish();
        assert!(frames >= 55, "receiver {name} decoded {frames} of 60 frames: {decode_err}");
        assert!(complaints(&srt_err).is_empty(), "receiver {name}: {:?}", complaints(&srt_err));
    }
    let path = tmp("plain-a.ts");
    let c = codecs(&path);
    assert!(c.contains(&"h264".to_string()) && c.contains(&"aac".to_string()), "video and silent audio: {c:?}");
}

#[test]
fn encryption_right_wrong_and_missing_passphrase() {
    if !tools() {
        return;
    }
    let clip = h264_clip(45);
    let server = SrtServer::bind(0, 120, "hornets-on-air-2026").unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let e2 = events.clone();
    server.on_event(move |e| e2.lock().unwrap().push(e));
    let good = receiver(server.port(), "enc-good", "hornets-on-air-2026");
    assert!(wait_for(|| server.receivers() == 1, 10), "right passphrase connects");
    assert!(server.stats().peers[0].encrypted);
    play(&server, &clip);
    let (frames, err, srt_err) = good.finish();
    assert!(frames >= 40, "encrypted: decoded {frames} of 45: {err}");
    assert!(complaints(&srt_err).is_empty(), "{:?}", complaints(&srt_err));

    let wrong = receiver(server.port(), "enc-wrong", "not-the-passphrase");
    let none = receiver(server.port(), "enc-none", "");
    let rejected = |why: &str| events.lock().unwrap().iter().any(|e| matches!(e, Event::Rejected { why: w, .. } if w == why));
    assert!(wait_for(|| rejected("wrong passphrase"), 10), "a wrong passphrase is refused");
    assert!(wait_for(|| rejected("a passphrase is required"), 10), "no passphrase is refused");
    assert_eq!(server.receivers(), 0);
    wrong.finish();
    none.finish();
}

#[test]
fn recovers_from_five_percent_loss() {
    if !tools() {
        return;
    }
    let clip = h264_clip(90);
    let server = SrtServer::bind(0, 200, "").unwrap();
    // A relay between receiver and server that drops 5% of the server's
    // original data packets (retransmissions get through).
    let relay = UdpSocket::bind("127.0.0.1:0").unwrap();
    let relay_port = relay.local_addr().unwrap().port();
    relay.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    let upstream: std::net::SocketAddr = format!("127.0.0.1:{}", server.port()).parse().unwrap();
    let dropped = Arc::new(Mutex::new(0usize));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (d2, s2) = (dropped.clone(), stop.clone());
    let relay_thread = std::thread::spawn(move || {
        let mut client: Option<std::net::SocketAddr> = None;
        let mut buf = [0u8; 2048];
        let mut n_data = 0u64;
        while !s2.load(std::sync::atomic::Ordering::SeqCst) {
            let Ok((n, from)) = relay.recv_from(&mut buf) else { continue };
            if from == upstream {
                let is_data = buf[0] & 0x80 == 0;
                let retransmit = is_data && buf[4] & 0x04 != 0;
                if is_data && !retransmit {
                    n_data += 1;
                    if n_data % 20 == 7 {
                        *d2.lock().unwrap() += 1;
                        continue;
                    }
                }
                if let Some(c) = client {
                    let _ = relay.send_to(&buf[..n], c);
                }
            } else {
                client = Some(from);
                let _ = relay.send_to(&buf[..n], upstream);
            }
        }
    });
    let r = receiver(relay_port, "lossy", "");
    assert!(wait_for(|| server.receivers() == 1, 10), "connected through the relay");
    play(&server, &clip);
    let retransmitted: u64 = server.stats().peers.iter().map(|p| p.retransmitted).sum();
    let (frames, err, srt_err) = r.finish();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    relay_thread.join().unwrap();
    let lost = *dropped.lock().unwrap();
    assert!(lost > 0 && retransmitted as usize >= lost * 8 / 10, "dropped {lost}, retransmitted {retransmitted}");
    assert!(frames >= 85, "decoded {frames} of 90 despite the loss: {err}");
    assert!(complaints(&srt_err).is_empty(), "{:?}", complaints(&srt_err));
}
