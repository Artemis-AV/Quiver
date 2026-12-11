//! The phone server: score controls for phones and tablets on the network,
//! the show (take and clear graphics, for phones and Stream Deck), and live
//! previews of each feed (the app shows these too). Web control, the whole
//! window in a browser on another computer, is served with it (see web.rs).

use crate::studio::Studio;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use std::net::SocketAddr;
use futures_util::stream::{self, Stream, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::sync::{Arc, Weak};
use std::time::Duration;
use studio_core::playout::PlayoutAction;
use studio_core::{Action, Side};
use tokio::sync::oneshot;

const PHONE_PAGE: &str = include_str!("../web/phone.html");

pub struct HttpHandle {
    shutdown: Option<oneshot::Sender<()>>,
    pub port: u16,
}

impl Drop for HttpHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) studio: Weak<Studio>,
}

#[derive(Deserialize)]
struct Key {
    #[serde(default)]
    key: String,
}

pub(crate) type Reply = Result<Response, (StatusCode, Json<Value>)>;

pub(crate) fn fail(code: StatusCode, msg: &str) -> (StatusCode, Json<Value>) {
    (code, Json(json!({ "ok": false, "error": msg })))
}

fn studio(st: &AppState, key: &str) -> Result<Arc<Studio>, (StatusCode, Json<Value>)> {
    let s = st.studio.upgrade().ok_or_else(|| fail(StatusCode::SERVICE_UNAVAILABLE, "Quiver is closing."))?;
    if !s.key_ok(key) {
        return Err(fail(StatusCode::UNAUTHORIZED, "This link is out of date. Scan the code in Quiver again."));
    }
    Ok(s)
}

/// Phone control from another device needs phone control on: the server can
/// be on the network for web control alone. (This computer's own window
/// always gets its previews and logos.)
pub(crate) fn phone_allowed(enabled: bool, from: std::net::IpAddr) -> bool {
    enabled || from.is_loopback()
}

async fn phone_gate(State(st): State<AppState>, ConnectInfo(from): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    let enabled = st.studio.upgrade().is_some_and(|s| s.settings_read(|s| s.phone.enabled));
    if !phone_allowed(enabled, from.ip()) {
        return fail(StatusCode::FORBIDDEN, "Phone control is off in Quiver's Settings.").into_response();
    }
    next.run(req).await
}

impl HttpHandle {
    /// Serve on `port`: every network interface when phones or other
    /// computers are allowed, otherwise only this Mac.
    pub fn start(rt: &tokio::runtime::Runtime, port: u16, lan: bool, studio: Weak<Studio>) -> Result<HttpHandle, String> {
        let ip = std::net::IpAddr::from(if lan { [0u8, 0, 0, 0] } else { [127, 0, 0, 1] });
        // Started again on the same port, the server it replaces lets go of
        // the port as soon as its thread sees it's been stopped: wait for that.
        let mut tries = 0;
        let std_listener = loop {
            match std::net::TcpListener::bind((ip, port)) {
                Ok(l) => break l,
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && tries < 40 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(format!("Port {port} is busy ({e}). Pick another phone control port in Settings.")),
            }
        };
        std_listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _guard = rt.enter();
        let listener = tokio::net::TcpListener::from_std(std_listener).map_err(|e| e.to_string())?;
        let st = AppState { studio };
        let phone = Router::new()
            .route("/", get(|| async { Html(PHONE_PAGE) }))
            .route("/api/state", get(state))
            .route("/api/events", get(events))
            .route("/api/action", post(action))
            .route("/api/show", post(show))
            .route("/api/scoreboard", post(scoreboard))
            .route("/preview/{id}", get(preview))
            .route("/logo/{side}", get(logo))
            .route_layer(middleware::from_fn_with_state(st.clone(), phone_gate));
        let app = phone.merge(crate::web::routes()).with_state(st);
        let (tx, rx) = oneshot::channel::<()>();
        rt.spawn(async move {
            let serve = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async {
                let _ = rx.await;
            });
            if let Err(e) = serve.await {
                log::error!("phone server: {e}");
            }
        });
        Ok(HttpHandle { shutdown: Some(tx), port })
    }
}

async fn state(State(st): State<AppState>, Query(k): Query<Key>) -> Reply {
    let s = studio(&st, &k.key)?;
    Ok(Json(s.state()).into_response())
}

async fn action(State(st): State<AppState>, Query(k): Query<Key>, Json(a): Json<Action>) -> Reply {
    let s = studio(&st, &k.key)?;
    s.act(&a).map_err(|e| fail(StatusCode::BAD_REQUEST, &e))?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Take, clear and change the show's graphics.
async fn show(State(st): State<AppState>, Query(k): Query<Key>, Json(a): Json<PlayoutAction>) -> Reply {
    let s = studio(&st, &k.key)?;
    s.show(&a).map_err(|e| fail(StatusCode::BAD_REQUEST, &e))?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn scoreboard(State(st): State<AppState>, Query(k): Query<Key>, Json(patch): Json<Value>) -> Reply {
    let s = studio(&st, &k.key)?;
    s.update_scoreboard(&patch).map_err(|e| fail(StatusCode::BAD_REQUEST, &e))?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// The state as server-sent events, whenever it changes.
async fn events(State(st): State<AppState>, Query(k): Query<Key>) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, (StatusCode, Json<Value>)> {
    studio(&st, &k.key)?;
    let weak = st.studio.clone();
    let s = stream::unfold((weak, String::new()), |(weak, last)| async move {
        loop {
            let s = weak.upgrade()?;
            let text = s.state().to_string();
            drop(s);
            if text != last {
                return Some((Ok(Event::default().data(text.clone())), (weak, text)));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    });
    Ok(Sse::new(s).keep_alive(KeepAlive::default()))
}

/// A feed's preview as MJPEG, which an <img> shows as live video.
async fn preview(State(st): State<AppState>, Path(id): Path<String>, Query(k): Query<Key>) -> Reply {
    let s = studio(&st, &k.key)?;
    Ok(mjpeg(&s, &id))
}

/// A preview (a feed's, or the reader's) as MJPEG.
pub(crate) fn mjpeg(s: &Studio, id: &str) -> Response {
    let id = id.trim_end_matches(".mjpg").to_string();
    let mut rx = s.previews.watch(&id);
    // Start with the picture as it is now: an output that isn't changing
    // (a still scorebug) has no next frame to wait for.
    rx.mark_changed();
    // Each frame is followed at once by the next part's boundary and headers:
    // Chromium shows a part only when the next part's headers arrive, and a
    // still picture has no next frame to bring them.
    const NEXT: &[u8] = b"--frame\r\nContent-Type: image/jpeg\r\n\r\n";
    let first = stream::once(async { Ok::<_, Infallible>(NEXT.to_vec()) });
    let frames = stream::unfold(rx, |mut rx| async move {
        loop {
            if rx.changed().await.is_err() {
                return None;
            }
            let jpeg = rx.borrow_and_update().clone();
            if let Some(j) = jpeg {
                let mut part = Vec::with_capacity(j.len() + NEXT.len() + 2);
                part.extend_from_slice(&j);
                part.extend_from_slice(b"\r\n");
                part.extend_from_slice(NEXT);
                return Some((Ok::<_, Infallible>(part), rx));
            }
        }
    });
    let body = first.chain(frames);
    (
        [(header::CONTENT_TYPE, "multipart/x-mixed-replace; boundary=frame"), (header::CACHE_CONTROL, "no-store")],
        Body::from_stream(body),
    )
        .into_response()
}

async fn logo(State(st): State<AppState>, Path(side): Path<String>, Query(k): Query<Key>) -> Reply {
    let s = studio(&st, &k.key)?;
    logo_response(&s, &side)
}

/// A team's logo, as the scoreboard has it.
pub(crate) fn logo_response(s: &Studio, side: &str) -> Reply {
    let side = if side == "away" { Side::Away } else { Side::Home };
    let path = s.logo_path(side).ok_or_else(|| fail(StatusCode::NOT_FOUND, "No logo."))?;
    let bytes = std::fs::read(&path).map_err(|_| fail(StatusCode::NOT_FOUND, "No logo."))?;
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "max-age=3600")], bytes).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_control_from_another_device_needs_it_on() {
        let lan: std::net::IpAddr = "192.168.1.40".parse().unwrap();
        let here: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        assert!(phone_allowed(true, lan));
        assert!(!phone_allowed(false, lan), "the server is on the network for web control alone");
        assert!(phone_allowed(false, here), "this computer's window still gets previews and logos");
        assert!(phone_allowed(false, "::1".parse().unwrap()));
    }
}
