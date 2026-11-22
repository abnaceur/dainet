use crate::runtime_client::Engine;
mod public;
use anyhow::{bail, Result};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{sse::Event, IntoResponse, Response, Sse},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    convert::Infallible,
    fs,
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    sync::{atomic::Ordering, Arc},
};
#[derive(Clone)]
struct App {
    engine: Engine,
    token: Arc<String>,
}
const UI_HTML: &str = include_str!("../../../web/index.html");
const UI_CSS: &str = include_str!("../../../web/style.css");
const UI_COMPLETION_JS: &str = include_str!("../../../web/completion.js");
const UI_RESPONSE_JS: &str = include_str!("../../../web/response.js");
const UI_JS: &str = include_str!("../../../web/app.js");
fn ui_asset(content_type: &'static str, body: &'static str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert("content-security-policy", HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"));
    (StatusCode::OK, headers, body).into_response()
}
async fn ui() -> Response {
    ui_asset("text/html; charset=utf-8", UI_HTML)
}
async fn ui_css() -> Response {
    ui_asset("text/css; charset=utf-8", UI_CSS)
}
async fn ui_js() -> Response {
    ui_asset("text/javascript; charset=utf-8", UI_JS)
}
async fn ui_response_js() -> Response {
    ui_asset("text/javascript; charset=utf-8", UI_RESPONSE_JS)
}
async fn ui_completion_js() -> Response {
    ui_asset("text/javascript; charset=utf-8", UI_COMPLETION_JS)
}
fn authorized(headers: &HeaderMap, app: &App) -> bool {
    let expected = format!("Bearer {}", app.token);
    let actual = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    actual.len() == expected.len()
        && actual
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}
fn error(status: StatusCode, code: &str) -> Response {
    (
        status,
        Json(json!({"error":{"message":code,"type":"dainet_error","code":code}})),
    )
        .into_response()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    role: String,
    content: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chat {
    model: String,
    messages: Vec<Message>,
    #[serde(default)]
    stream: bool,
    max_tokens: Option<u32>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    device: Option<String>,
    mode: Option<String>,
    max_budget: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    model: String,
    prompt: String,
    #[serde(default)]
    stream: bool,
    max_tokens: Option<u32>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    device: Option<String>,
    mode: Option<String>,
    max_budget: Option<u64>,
    #[serde(skip)]
    assistant_prefix: String,
}
async fn chat(State(app): State<App>, headers: HeaderMap, Json(request): Json<Chat>) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    if request.messages.is_empty()
        || request.messages.len() > 8
        || request
            .messages
            .iter()
            .any(|m| !matches!(m.role.as_str(), "system" | "user" | "assistant"))
    {
        return error(StatusCode::BAD_REQUEST, "unsupported_messages");
    }
    let final_assistant = request
        .messages
        .last()
        .is_some_and(|m| m.role == "assistant");
    let mut messages = request.messages;
    let assistant_prefix = if final_assistant {
        messages.pop().map(|m| m.content).unwrap_or_default()
    } else {
        String::new()
    };
    if messages.is_empty()
        || !messages.iter().any(|m| m.role == "user")
        || (assistant_prefix.is_empty() && final_assistant)
        || messages.iter().map(|m| m.content.len()).sum::<usize>() + assistant_prefix.len() > 4096
    {
        return error(StatusCode::BAD_REQUEST, "unsupported_messages");
    }
    let prompt = messages
        .iter()
        .map(|m| format!("{}: {}", m.role, m.content))
        .collect::<Vec<_>>()
        .join("\n");
    respond(
        app,
        Text {
            model: request.model,
            prompt,
            stream: request.stream,
            max_tokens: request.max_tokens,
            temperature: request.temperature,
            top_p: request.top_p,
            device: request.device,
            mode: request.mode,
            max_budget: request.max_budget,
            assistant_prefix,
        },
        true,
    )
    .await
}
async fn text(State(app): State<App>, headers: HeaderMap, Json(request): Json<Text>) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    respond(app, request, false).await
}
async fn respond(app: App, request: Text, chat: bool) -> Response {
    if request.temperature.is_some_and(|n| n != 0.) || request.top_p.is_some_and(|n| n != 1.) {
        return error(
            StatusCode::BAD_REQUEST,
            "reference_runtime_requires_greedy_sampling",
        );
    }
    let job = hex::encode(rand::random::<[u8; 16]>());
    let model = request.model.clone();
    let max_tokens = request.max_tokens.unwrap_or(16);
    let mut events = match app
        .engine
        .submit(dainet_protocol::runtime::Request {
            version: 1,
            job_id: job.clone(),
            model_root: request.model,
            prompt: request.prompt,
            max_tokens,
            device: request.device.unwrap_or_default(),
            mode: request.mode.unwrap_or_else(|| "local".into()),
            max_budget: request.max_budget.unwrap_or(32),
            assistant_prefix: request.assistant_prefix,
            ..Default::default()
        })
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return error(
                StatusCode::BAD_REQUEST,
                "inference_unavailable_or_invalid_request",
            )
        }
    };
    if request.stream {
        let stream = futures::stream::unfold(
            (events, 0u8, job, model),
            move |(mut events, phase, job, model)| async move {
                if phase == 2 {
                    return None;
                }
                if phase == 1 {
                    return Some((
                        Ok::<_, Infallible>(Event::default().data("[DONE]")),
                        (events, 2, job, model),
                    ));
                }
                let (data, next) = match events.recv().await {
                    Some(event) if event.kind == 1 => (
                        if chat {
                            json!({"id":format!("chatcmpl-{job}"),"object":"chat.completion.chunk","model":model,"choices":[{"index":0,"delta":{"content":event.text},"finish_reason":null}]})
                        } else {
                            json!({"id":format!("cmpl-{job}"),"object":"text_completion","model":model,"choices":[{"index":0,"text":event.text,"finish_reason":null}]})
                        },
                        0,
                    ),
                    Some(event) if event.kind == 2 => (
                        if chat {
                            json!({"id":format!("chatcmpl-{job}"),"object":"chat.completion.chunk","model":model,"choices":[{"index":0,"delta":{},"finish_reason":if event.generated_tokens < max_tokens {"stop"}else{"length"}}]})
                        } else {
                            json!({"id":format!("cmpl-{job}"),"object":"text_completion","model":model,"choices":[{"index":0,"text":"","finish_reason":if event.generated_tokens < max_tokens {"stop"}else{"length"}}]})
                        },
                        1,
                    ),
                    _ => (json!({"error":{"code":"inference_failed"}}), 2),
                };
                Some((
                    Ok(Event::default().data(data.to_string())),
                    (events, next, job, model),
                ))
            },
        );
        return Sse::new(stream).into_response();
    }
    let mut output = String::new();
    let mut usage = Value::Null;
    let mut finish_reason = "length";
    while let Some(event) = events.recv().await {
        match event.kind {
            1 => output.push_str(&event.text),
            2 => {
                if event.generated_tokens < max_tokens {
                    finish_reason = "stop";
                }
                usage = json!({"prompt_tokens":event.input_tokens,"completion_tokens":event.generated_tokens,"total_tokens":event.input_tokens+event.generated_tokens});
                break;
            }
            _ => return error(StatusCode::BAD_GATEWAY, "inference_failed"),
        }
    }
    if usage.is_null() {
        return error(StatusCode::BAD_GATEWAY, "inference_stream_ended");
    }
    let choice = if chat {
        json!({"index":0,"message":{"role":"assistant","content":output},"finish_reason":finish_reason})
    } else {
        json!({"index":0,"text":output,"finish_reason":finish_reason})
    };
    Json(json!({"id":format!("dainet-{job}"),"object":if chat {"chat.completion"}else{"text_completion"},"model":model,"choices":[choice],"usage":usage})).into_response()
}
async fn models(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let roots = if let Some(registry) = &app.engine.registry {
        let Ok(store) = app.engine.store.lock() else {
            return error(StatusCode::SERVICE_UNAVAILABLE, "store_unavailable");
        };
        let Ok(registry) = registry.lock() else {
            return error(StatusCode::SERVICE_UNAVAILABLE, "registry_unavailable");
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        store
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|root| {
                store
                    .manifest(root)
                    .ok()
                    .and_then(|bytes| dainet_store::manifest::verify(&bytes).ok())
                    .and_then(|model| registry.status(&model, now).ok())
                    .is_some_and(|v| v.state == "admitted")
            })
            .collect::<Vec<_>>()
    } else {
        app.engine
            .config
            .gateway
            .as_ref()
            .map(|g| g.local_models.clone())
            .unwrap_or_default()
    };
    let mut models:Vec<_>=roots.iter().map(|root| {
        let model=app.engine.store.lock().ok().and_then(|store|store.manifest(root).ok()).and_then(|bytes|dainet_store::manifest::verify(&bytes).ok());
        json!({"id":root,"object":"model","owned_by":if app.engine.registry.is_some(){"controlled-quorum"}else{"local-test-policy"},"name":model.as_ref().map(|v|v.name.as_str()).unwrap_or("Stored model"),"architecture":model.as_ref().map(|v|v.architecture.as_str()).unwrap_or("unknown"),"runtime":model.as_ref().map(|v|v.runtime.as_str()).unwrap_or("unknown"),"strategies":model.as_ref().map(|v|v.strategies.clone()).unwrap_or_default(),"test_fixture":model.as_ref().is_some_and(|v|v.tested_compatibility.to_ascii_lowercase().contains("untrained protocol fixture"))})
    }).collect();
    if app.engine.config.mode != "private" {
        if let Ok(Some(state)) = crate::finality::settlement_state(&app.engine.config) {
            let root = format!("blake3:{}", hex::encode(&state.assignment.model));
            if state.policy_enabled && !roots.contains(&root) {
                models.push(json!({"id":root,"object":"model","owned_by":"public-governed-assignment","name":"Public reference model","architecture":"llama","runtime":"smollm2-135m-instruct-v1","strategies":["remote"],"test_fixture":false}));
            }
        }
    }
    Json(json!({"object":"list","data":models})).into_response()
}
async fn status(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let network = app
        .engine
        .network
        .as_ref()
        .map(|network| network.snapshot());
    let connected = network
        .as_ref()
        .map(|value| value.peers.iter().filter(|peer| peer.connected).count())
        .unwrap_or(0);
    let compute = network
        .as_ref()
        .map(|value| {
            value
                .peers
                .iter()
                .filter(|peer| peer.connected && peer.compute)
                .count()
        })
        .unwrap_or(0);
    let public = app.engine.config.mode != "private";
    let available = if public {
        crate::finality::settlement_state(&app.engine.config)
            .ok()
            .flatten()
            .map(|state| json!(state.available))
    } else {
        app.engine
            .ledger
            .as_ref()
            .and_then(|ledger| ledger.lock().ok())
            .and_then(|ledger| ledger.balance(&app.engine.identity.node_id()).ok())
            .map(|balance| json!(balance.available))
    };
    Json(json!({"version":1,"network_mode":app.engine.config.mode,"credit_kind":if public {"public-finalized"}else{"private-provisional"},"paused":*app.engine.paused.borrow(),"sharing":app.engine.config.sharing,"connected_peers":connected,"compute_peers":compute,"available_credits":available})).into_response()
}
async fn metrics(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorized(&headers, &app) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let m = &app.engine.metrics;
    let mut text=format!("dainet_inference_active {}\ndainet_inference_completed_total {}\ndainet_inference_failed_total {}\n",m.active.load(Ordering::Relaxed),m.completed.load(Ordering::Relaxed),m.failed.load(Ordering::Relaxed));
    if app.engine.refresh_credits().is_ok() {
        if let Some(ledger) = &app.engine.ledger {
            if let Ok(ledger) = ledger.lock() {
                if let Ok(b) = ledger.balance(&app.engine.identity.node_id()) {
                    text.push_str(&format!("dainet_credit_objects {}\ndainet_credit_disputed_jobs {}\ndainet_credit_deficit_accounts {}\ndainet_credit_reserved {}\n",b.objects,b.disputed_jobs,b.deficit_accounts,b.reserved));
                }
            }
        }
    }
    if let Ok(state) = app.engine.repair.lock() {
        text.push_str(&format!("dainet_replication_roots {}\ndainet_replication_live_copies {}\ndainet_replication_target_copies {}\ndainet_replication_repaired_bytes_total {}\ndainet_replication_challenges_total {}\n",state.health.len(),state.health.values().map(|h|h.live_replicas).sum::<usize>(),state.health.values().map(|h|h.target).sum::<u32>(),state.health.values().map(|h|h.repaired_bytes).sum::<u64>(),state.health.values().map(|h|h.successful_challenges).sum::<u64>()));
    }
    text.into_response()
}
pub async fn start(engine: Engine) -> Result<Option<tokio::task::JoinHandle<Result<()>>>> {
    let Some(config) = &engine.config.gateway else {
        return Ok(None);
    };
    config.validate()?;
    let token_path = engine.config.data_dir.join("api.token");
    if !token_path.exists() {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&token_path)?;
        file.write_all(hex::encode(rand::random::<[u8; 32]>()).as_bytes())?;
        file.sync_all()?;
    }
    let metadata = fs::symlink_metadata(&token_path)?;
    if !metadata.is_file()
        || metadata.mode() & 0o777 != 0o600
        || metadata.uid() != dainet_api::uid()
        || metadata.nlink() != 1
        || metadata.len() != 64
    {
        bail!("invalid API token file");
    }
    let token = fs::read_to_string(token_path)?;
    if !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("invalid API token file");
    }
    let listener = tokio::net::TcpListener::bind(&config.listen).await?;
    let app = App {
        engine,
        token: Arc::new(token),
    };
    let router = Router::new()
        .route("/", get(ui))
        .route("/ui/", get(ui))
        .route("/ui/style.css", get(ui_css))
        .route("/ui/completion.js", get(ui_completion_js))
        .route("/ui/response.js", get(ui_response_js))
        .route("/ui/app.js", get(ui_js))
        .route("/v1/models", get(models))
        .route("/v1/status", get(status))
        .route("/v1/chat/completions", post(chat))
        .route("/v1/completions", post(text))
        .route(
            "/v1/public/quotes",
            post(public::quote).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/v1/public/requests",
            get(public::list)
                .post(public::approve)
                .layer(DefaultBodyLimit::max(55_000)),
        )
        .route("/v1/public/requests/{intent}", get(public::status))
        .route(
            "/v1/public/requests/{intent}/cancel",
            post(public::cancel).layer(DefaultBodyLimit::max(128)),
        )
        .route("/metrics", get(metrics))
        .layer(DefaultBodyLimit::max(16384))
        .with_state(app);
    Ok(Some(tokio::spawn(async move {
        axum::serve(
            crate::limited_listener::Listener {
                inner: listener,
                capacity: Arc::new(tokio::sync::Semaphore::new(64)),
            },
            router,
        )
        .await?;
        Ok(())
    })))
}
