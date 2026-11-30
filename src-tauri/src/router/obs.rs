//! 1-Click OBS Studio 28–33+ Auto-Configurator via `obs-websocket` v5 (`ws://127.0.0.1:4455`)
//! Automatically creates `StreamerKit — Live Stream Mix` (Track 1) and `StreamerKit — VOD Safe Mix` (Track 2)
//! with `reroute_audio: true` ("Control audio via OBS") and mutes duplicate global Desktop Audio.

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// Minimal pure-Rust FIPS-180-4 SHA-256 (for OBS WebSocket v5 challenge-response auth)
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, &word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn compute_obs_auth(password: &str, salt: &str, challenge: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD;
    let secret_raw = format!("{password}{salt}");
    let secret_b64 = b64.encode(sha256(secret_raw.as_bytes()));
    let resp_raw = format!("{secret_b64}{challenge}");
    b64.encode(sha256(resp_raw.as_bytes()))
}

pub async fn auto_configure_obs(
    obs_port: u16,
    password: Option<String>,
    overlay_port: u16,
) -> Result<String, String> {
    let url = format!("ws://127.0.0.1:{obs_port}");
    let (mut ws, _) = tokio::time::timeout(std::time::Duration::from_secs(3), connect_async(&url))
        .await
        .map_err(|_| {
            format!(
                "Timed out connecting to OBS on {url}. Make sure OBS Studio is open and Tools → WebSocket Server Settings → Enable WebSocket server is checked."
            )
        })?
        .map_err(|_| {
            format!(
                "Could not connect to OBS on {url}. In OBS Studio, click Tools → WebSocket Server Settings → check 'Enable WebSocket server' → Apply."
            )
        })?;

    const OBS_IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);

    // 1. Receive Hello (Op 0)
    let hello_txt = tokio::time::timeout(OBS_IO_TIMEOUT, ws.next())
        .await
        .map_err(|_| "Timed out waiting for OBS WebSocket Hello handshake.".to_string())?
        .ok_or("OBS closed WebSocket before sending Hello")?
        .map_err(|e| e.to_string())?
        .into_text()
        .map_err(|e| e.to_string())?;

    let hello: Value = serde_json::from_str(&hello_txt).map_err(|e| e.to_string())?;
    let auth_field = if let Some(auth_obj) = hello.pointer("/d/authentication") {
        let challenge = auth_obj
            .get("challenge")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let salt = auth_obj.get("salt").and_then(|v| v.as_str()).unwrap_or("");
        let pwd = password.unwrap_or_default();
        if pwd.is_empty() {
            return Err(
                "OBS WebSocket Server requires a password. Paste your OBS WebSocket password (from OBS → Tools → WebSocket Server Settings → Show Connect Info) or uncheck 'Enable Authentication' in OBS."
                    .into(),
            );
        }
        Some(compute_obs_auth(&pwd, salt, challenge))
    } else {
        None
    };

    // 2. Send Identify (Op 1)
    let mut identify_d = json!({ "rpcVersion": 1 });
    if let Some(a) = auth_field {
        identify_d["authentication"] = Value::String(a);
    }
    tokio::time::timeout(
        OBS_IO_TIMEOUT,
        ws.send(Message::Text(
            json!({ "op": 1, "d": identify_d }).to_string(),
        )),
    )
    .await
    .map_err(|_| "Timed out sending OBS Identify message.".to_string())?
    .map_err(|e| e.to_string())?;

    // 3. Wait for Identified (Op 2)
    let ident_resp = tokio::time::timeout(OBS_IO_TIMEOUT, ws.next())
        .await
        .map_err(|_| "Timed out waiting for OBS authentication response.".to_string())?
        .ok_or("OBS closed connection during authentication — check your OBS WebSocket password.")?
        .map_err(|e| e.to_string())?
        .into_text()
        .map_err(|e| e.to_string())?;
    let ident_val: Value = serde_json::from_str(&ident_resp).map_err(|e| e.to_string())?;
    if ident_val.get("op").and_then(|v| v.as_u64()) != Some(2) {
        return Err("OBS WebSocket authentication failed — double-check your password.".into());
    }

    // Helper to send a request (Op 6) and wait for matching response (Op 7) with a strict deadline
    async fn obs_req(
        ws: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        req_id: &str,
        req_type: &str,
        req_data: Value,
    ) -> Result<Value, String> {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(4);
        let payload = json!({
            "op": 6,
            "d": {
                "requestType": req_type,
                "requestId": req_id,
                "requestData": req_data
            }
        });
        tokio::time::timeout_at(deadline, ws.send(Message::Text(payload.to_string())))
            .await
            .map_err(|_| format!("Timed out sending OBS request '{req_type}'."))?
            .map_err(|e| e.to_string())?;

        loop {
            let next_msg = tokio::time::timeout_at(deadline, ws.next())
                .await
                .map_err(|_| format!("Timed out waiting for OBS reply to '{req_type}'."))?;
            let Some(Ok(msg)) = next_msg else {
                return Err("Lost connection to OBS".into());
            };
            if let Ok(txt) = msg.into_text() {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if v.get("op").and_then(|o| o.as_u64()) == Some(7)
                        && v.pointer("/d/requestId").and_then(|r| r.as_str()) == Some(req_id)
                    {
                        return Ok(v);
                    }
                }
            }
        }
    }

    // 4. Get current active scene
    let scene_resp = obs_req(&mut ws, "get-scene", "GetCurrentProgramScene", json!({})).await?;
    if scene_resp
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let reason = scene_resp
            .pointer("/d/requestStatus/comment")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown OBS error");
        return Err(format!("Could not read current OBS scene: {reason}"));
    }
    let scene_name = scene_resp
        .pointer("/d/responseData/currentProgramSceneName")
        .or_else(|| scene_resp.pointer("/d/responseData/sceneName"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "OBS did not return an active scene name. Create or select a scene in OBS first.".to_string())?
        .to_string();

    let stream_url = format!("http://127.0.0.1:{overlay_port}/overlay/stream-audio");
    let vod_url = format!("http://127.0.0.1:{overlay_port}/overlay/vod-audio");

    // 5. Create or update "StreamerKit — Live Stream Mix" (OBS Track 1 ONLY)
    let live_settings = json!({
        "url": stream_url,
        "width": 32,
        "height": 32,
        "reroute_audio": true,
        "restart_when_active": false,
        "shutdown": false
    });
    let create_live = obs_req(
        &mut ws,
        "create-live",
        "CreateInput",
        json!({
            "sceneName": scene_name,
            "inputName": "StreamerKit — Live Stream Mix",
            "inputKind": "browser_source",
            "inputSettings": live_settings,
            "sceneItemEnabled": true
        }),
    )
    .await?;
    if create_live
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let upd_live = obs_req(
            &mut ws,
            "upd-live",
            "SetInputSettings",
            json!({
                "inputName": "StreamerKit — Live Stream Mix",
                "inputSettings": live_settings,
                "overlay": true
            }),
        )
        .await?;
        if upd_live
            .pointer("/d/requestStatus/result")
            .and_then(|b| b.as_bool())
            == Some(false)
        {
            let reason = upd_live
                .pointer("/d/requestStatus/comment")
                .or_else(|| create_live.pointer("/d/requestStatus/comment"))
                .and_then(|v| v.as_str())
                .unwrap_or("OBS rejected the browser audio source");
            return Err(format!(
                "Failed to create or update 'StreamerKit — Live Stream Mix': {reason}"
            ));
        }
    }
    let _ = obs_req(
        &mut ws,
        "tracks-live",
        "SetInputAudioTracks",
        json!({
            "inputName": "StreamerKit — Live Stream Mix",
            "inputAudioTracks": {
                "1": true,
                "2": false,
                "3": false,
                "4": false,
                "5": false,
                "6": false
            }
        }),
    )
    .await;

    // 6. Create or update "StreamerKit — VOD Safe Mix" (OBS Track 2 ONLY)
    let vod_settings = json!({
        "url": vod_url,
        "width": 32,
        "height": 32,
        "reroute_audio": true,
        "restart_when_active": false,
        "shutdown": false
    });
    let create_vod = obs_req(
        &mut ws,
        "create-vod",
        "CreateInput",
        json!({
            "sceneName": scene_name,
            "inputName": "StreamerKit — VOD Safe Mix",
            "inputKind": "browser_source",
            "inputSettings": vod_settings,
            "sceneItemEnabled": true
        }),
    )
    .await?;
    if create_vod
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let upd_vod = obs_req(
            &mut ws,
            "upd-vod",
            "SetInputSettings",
            json!({
                "inputName": "StreamerKit — VOD Safe Mix",
                "inputSettings": vod_settings,
                "overlay": true
            }),
        )
        .await?;
        if upd_vod
            .pointer("/d/requestStatus/result")
            .and_then(|b| b.as_bool())
            == Some(false)
        {
            let reason = upd_vod
                .pointer("/d/requestStatus/comment")
                .or_else(|| create_vod.pointer("/d/requestStatus/comment"))
                .and_then(|v| v.as_str())
                .unwrap_or("OBS rejected the VOD audio source");
            return Err(format!(
                "Failed to create or update 'StreamerKit — VOD Safe Mix': {reason}"
            ));
        }
    }
    let _ = obs_req(
        &mut ws,
        "tracks-vod",
        "SetInputAudioTracks",
        json!({
            "inputName": "StreamerKit — VOD Safe Mix",
            "inputAudioTracks": {
                "1": false,
                "2": true,
                "3": false,
                "4": false,
                "5": false,
                "6": false
            }
        }),
    )
    .await;

    // 7. Mute OBS built-in "Desktop Audio" so OBS doesn't double-capture raw system sound!
    for (idx, desk_name) in ["Desktop Audio", "Desktop Audio 2"].iter().enumerate() {
        let req_id = format!("mute-desk-{idx}");
        let _ = obs_req(
            &mut ws,
            &req_id,
            "SetInputMute",
            json!({ "inputName": desk_name, "inputMuted": true }),
        )
        .await;
    }

    let _ = ws.close(None).await;

    Ok(format!(
        "Connected to OBS Scene '{}' — configured 'StreamerKit — Live Stream Mix' (Track 1), 'StreamerKit — VOD Safe Mix' (Track 2), and muted duplicate Desktop Audio!",
        scene_name
    ))
}
