//! The socket backends for the lobby and direct rollback. Room protocols pick their channel layout
//! and ICE policy. Device and thread ownership never cross into the game code.
use matchbox_socket::{RtcIceServerConfig, WebRtcSocket};
use std::sync::{Arc, Mutex};

#[cfg(not(target_arch = "wasm32"))]
pub fn bind(addr: impl std::net::ToSocketAddrs) -> std::io::Result<std::net::UdpSocket> {
    let socket = std::net::UdpSocket::bind(addr)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

type Ended = Arc<Mutex<Option<String>>>;
pub fn connect(url: String, ice: Option<RtcIceServerConfig>, reliable: bool) -> (WebRtcSocket, Ended) {
    let mut builder = WebRtcSocket::builder(url).add_unreliable_channel();
    if let Some(ice) = ice {
        builder = builder.ice_server(ice);
    }
    if reliable {
        builder = builder.add_reliable_channel();
    }
    let (socket, run) = builder.build();
    let ended = Ended::default();
    let end = ended.clone();
    let fut = async move {
        let why = match run.await {
            Ok(()) => "the connection closed".to_owned(),
            Err(e) => e.to_string(),
        };
        log::info!("WebRTC socket stopped: {why}");
        if let Ok(mut value) = end.lock() {
            *value = Some(why);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(err) = std::thread::Builder::new().name("webrtc".into()).spawn(move || pollster::block_on(async_compat::Compat::new(fut))) {
        log::error!("Cannot start WebRTC: {err}");
        if let Ok(mut value) = ended.lock() {
            *value = Some(err.to_string());
        }
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(fut);
    (socket, ended)
}
