//! 1-Click OBS Studio 28–33+ Auto-Configurator via `obs-websocket` v5 (`ws://127.0.0.1:4455`)
//! Automatically creates `StreamerKit — Live Stream Mix` (Track 1) and `StreamerKit — VOD Safe Mix` (Track 2)
//! with `reroute_audio: true` ("Control audio via OBS") and mutes duplicate global Desktop Audio.

use crate::sha256::sha256_bytes;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

fn compute_obs_auth(password: &str, salt: &str, challenge: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD;
    let secret_raw = format!("{password}{salt}");
    let secret_b64 = b64.encode(sha256_bytes(secret_raw.as_bytes()));
    let resp_raw = format!("{secret_b64}{challenge}");
    b64.encode(sha256_bytes(resp_raw.as_bytes()))
}

type ObsWsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect_obs_ws(obs_port: u16, password: Option<String>) -> Result<ObsWsStream, String> {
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

    Ok(ws)
}

async fn obs_req(
    ws: &mut ObsWsStream,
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

/// Switches the active OBS program scene and returns the previously active scene name
/// (so timed rewards/commands can restore it cleanly).
pub async fn switch_obs_scene(
    obs_port: u16,
    password: Option<String>,
    target_scene: &str,
) -> Result<String, String> {
    let clean_target = target_scene.trim();
    if clean_target.is_empty() {
        return Err("Target OBS scene name is empty.".into());
    }
    let mut ws = connect_obs_ws(obs_port, password).await?;
    let cur_resp = obs_req(&mut ws, "bot-get-scene", "GetCurrentProgramScene", json!({})).await?;
    let prev_scene = cur_resp
        .pointer("/d/responseData/currentProgramSceneName")
        .or_else(|| cur_resp.pointer("/d/responseData/sceneName"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let set_resp = obs_req(
        &mut ws,
        "bot-set-scene",
        "SetCurrentProgramScene",
        json!({ "sceneName": clean_target }),
    )
    .await?;
    let _ = ws.close(None).await;

    if set_resp
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let reason = set_resp
            .pointer("/d/requestStatus/comment")
            .and_then(|v| v.as_str())
            .unwrap_or("OBS could not find or switch to that scene");
        return Err(format!("Failed to switch OBS scene to '{clean_target}': {reason}"));
    }
    Ok(prev_scene)
}

pub async fn auto_configure_obs(
    obs_port: u16,
    password: Option<String>,
    overlay_port: u16,
) -> Result<String, String> {
    let mut ws = connect_obs_ws(obs_port, password).await?;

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
    let live_tracks = obs_req(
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
    .await?;
    if live_tracks
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let reason = live_tracks
            .pointer("/d/requestStatus/comment")
            .and_then(|v| v.as_str())
            .unwrap_or("OBS rejected Track 1 assignment");
        return Err(format!(
            "Created 'StreamerKit — Live Stream Mix' but failed to assign OBS Track 1: {reason}"
        ));
    }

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
    let vod_tracks = obs_req(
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
    .await?;
    if vod_tracks
        .pointer("/d/requestStatus/result")
        .and_then(|b| b.as_bool())
        == Some(false)
    {
        let reason = vod_tracks
            .pointer("/d/requestStatus/comment")
            .and_then(|v| v.as_str())
            .unwrap_or("OBS rejected Track 2 assignment");
        return Err(format!(
            "Created 'StreamerKit — VOD Safe Mix' but failed to assign OBS Track 2: {reason}"
        ));
    }

    // 7. Mute OBS built-in "Desktop Audio" if present so OBS doesn't double-capture raw system sound
    let mut muted_desktop_sources: Vec<&str> = Vec::new();
    for (idx, desk_name) in ["Desktop Audio", "Desktop Audio 2"].iter().enumerate() {
        let req_id = format!("mute-desk-{idx}");
        if let Ok(resp) = obs_req(
            &mut ws,
            &req_id,
            "SetInputMute",
            json!({ "inputName": desk_name, "inputMuted": true }),
        )
        .await
        {
            if resp
                .pointer("/d/requestStatus/result")
                .and_then(|b| b.as_bool())
                == Some(true)
            {
                muted_desktop_sources.push(desk_name);
            }
        }
    }

    let _ = ws.close(None).await;

    let desktop_note = if muted_desktop_sources.is_empty() {
        "Note: no default 'Desktop Audio' global input was found to auto-mute (if you use a custom desktop audio source in OBS, mute it to avoid double audio).".to_string()
    } else {
        format!("Muted {}.", muted_desktop_sources.join(" & "))
    };

    Ok(format!(
        "Connected to OBS Scene '{}' — configured 'StreamerKit — Live Stream Mix' (Track 1) and 'StreamerKit — VOD Safe Mix' (Track 2). {}",
        scene_name, desktop_note
    ))
}
