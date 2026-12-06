use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, Response, StatusCode, Url, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, watch},
    time::timeout,
};
use uuid::Uuid;

use crate::models::{Account, AccountKind, AppState, ComponentStage, ComponentStatus};

use super::{core::Core, launch::LaunchAccount};

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrAccounts",
    stage: ComponentStage::Available,
};
const MS_AUTHORIZE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const MS_TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const MS_SCOPE: &str = "XboxLive.signin offline_access";
const MC: &str = "https://api.minecraftservices.com";
const CREDENTIAL_SERVICE: &str = "io.eekr.craft.microsoft";

#[derive(Default)]
pub struct MicrosoftAuth {
    active: Mutex<Option<watch::Sender<bool>>>,
    credentials: Mutex<()>,
}

#[derive(Deserialize)]
struct MicrosoftTokens {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct MinecraftToken {
    access_token: String,
}

#[derive(Deserialize)]
struct MinecraftProfile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<MinecraftSkin>,
}

#[derive(Deserialize)]
struct MinecraftSkin {
    state: String,
    url: String,
}

struct Verified {
    account: Account,
    session: LaunchAccount,
}

pub fn validate_name(name: &str) -> Result<(), String> {
    if !(3..=16).contains(&name.len())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(
            "Никнейм должен содержать от 3 до 16 латинских букв, цифр или знаков _.".into(),
        );
    }
    Ok(())
}

fn client_id() -> Result<String, String> {
    let value = std::env::var("EEKR_MICROSOFT_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("EEKR_MICROSOFT_CLIENT_ID").map(str::to_owned))
        .unwrap_or_default();
    Uuid::parse_str(value.trim()).map(|id| id.to_string()).map_err(|_| {
        "Вход в eekrCraft станет доступен после одобрения приложения Microsoft. Для игры сейчас можно войти в официальном Minecraft Launcher.".into()
    })
}

pub fn microsoft_login_available() -> bool {
    client_id().is_ok()
}

#[tauri::command]
pub fn open_official_minecraft(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url("https://www.minecraft.net/download", None::<&str>)
        .map_err(|_| "Не удалось открыть страницу Minecraft Launcher.".into())
}

fn http() -> Result<Client, String> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("eekrCraft/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Не удалось создать защищённое соединение.".into())
}

async fn json_response<T: DeserializeOwned>(
    response: Result<Response, reqwest::Error>,
    service: &str,
) -> Result<T, String> {
    let response = response.map_err(|error| {
        if error.is_timeout() {
            format!("{service} не ответил вовремя.")
        } else {
            format!("Не удалось подключиться к {service}.")
        }
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "{service} вернул HTTP {}.",
            response.status().as_u16()
        ));
    }
    response
        .json()
        .await
        .map_err(|_| format!("{service} вернул неверный формат данных."))
}

async fn microsoft_tokens(http: &Client, form: &[(&str, &str)]) -> Result<MicrosoftTokens, String> {
    let response = http.post(MS_TOKEN).form(form).send().await;
    if let Ok(response) = &response
        && matches!(
            response.status(),
            StatusCode::UNAUTHORIZED | StatusCode::BAD_REQUEST
        )
    {
        return Err("Microsoft отклонил сессию. Выполните вход повторно и проверьте Client ID и адрес перенаправления.".into());
    }
    json_response(response, "Microsoft").await
}

async fn exchange(
    http: &Client,
    client_id: String,
    tokens: &MicrosoftTokens,
    progress: &impl Fn(&str),
) -> Result<Verified, String> {
    progress("Xbox Live");
    let xbl: Value = json_response(
        http.post("https://user.auth.xboxlive.com/user/authenticate")
            .json(&json!({
                "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com",
                    "RpsTicket": format!("d={}", tokens.access_token) },
                "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"
            }))
            .send()
            .await,
        "Xbox Live",
    )
    .await?;
    let token = field(&xbl, "/Token", "Xbox Live")?;
    progress("Xbox Security Token Service");
    let xsts_response = http
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [token] },
            "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"
        }))
        .send()
        .await;
    if let Ok(response) = &xsts_response
        && response.status() == StatusCode::UNAUTHORIZED
    {
        return Err("Xbox не разрешил вход. Проверьте, что у аккаунта есть профиль Xbox и ему разрешён доступ к Minecraft.".into());
    }
    let xsts: Value = json_response(xsts_response, "Xbox XSTS").await?;
    let token = field(&xsts, "/Token", "Xbox XSTS")?;
    let uhs = field(&xsts, "/DisplayClaims/xui/0/uhs", "Xbox XSTS")?;
    let xuid = xsts
        .pointer("/DisplayClaims/xui/0/xid")
        .and_then(Value::as_str)
        .map(str::to_owned);
    progress("Minecraft Services");
    let minecraft_response = http
        .post(format!("{MC}/authentication/login_with_xbox"))
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{token}") }))
        .send()
        .await;
    if let Ok(response) = &minecraft_response
        && response.status() == StatusCode::FORBIDDEN
    {
        return Err("Minecraft Services отклонил вход. Уточните, одобрен ли Client ID eekrCraft для Minecraft API.".into());
    }
    let minecraft: MinecraftToken = json_response(minecraft_response, "Minecraft Services").await?;
    progress("Проверка права доступа к Minecraft: Java Edition");
    let owned: Value = json_response(
        http.get(format!("{MC}/entitlements/mcstore"))
            .bearer_auth(&minecraft.access_token)
            .send()
            .await,
        "Minecraft Entitlements",
    )
    .await?;
    if !owned["items"].as_array().is_some_and(|items| {
        items.iter().any(|entry| {
            matches!(
                entry.get("name").and_then(Value::as_str),
                Some("game_minecraft" | "product_minecraft")
            )
        })
    }) {
        return Err(
            "Для этого аккаунта не подтверждено право доступа к Minecraft: Java Edition.".into(),
        );
    }
    let profile: MinecraftProfile = json_response(
        http.get(format!("{MC}/minecraft/profile"))
            .bearer_auth(&minecraft.access_token)
            .send()
            .await,
        "Профиль Minecraft",
    )
    .await?;
    validate_name(&profile.name)?;
    let uuid = Uuid::parse_str(&profile.id)
        .map_err(|_| "Minecraft вернул некорректный UUID.".to_owned())?
        .simple()
        .to_string();
    let skin_url = profile
        .skins
        .into_iter()
        .find(|skin| skin.state == "ACTIVE")
        .and_then(|skin| trusted_skin_url(&skin.url));
    Ok(Verified {
        account: Account {
            kind: AccountKind::Microsoft,
            name: profile.name.clone(),
            id: uuid.clone(),
            skin_url,
        },
        session: LaunchAccount {
            name: profile.name,
            uuid,
            access_token: minecraft.access_token,
            xuid,
            client_id: Some(client_id),
        },
    })
}

fn trusted_skin_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    let texture = url.path().strip_prefix("/texture/")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str() != Some("textures.minecraft.net")
        || !(32..=64).contains(&texture.len())
        || !texture.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(format!("https://textures.minecraft.net/texture/{texture}"))
}

fn field<'a>(json: &'a Value, pointer: &str, service: &str) -> Result<&'a str, String> {
    json.pointer(pointer)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{service} вернул неполные данные."))
}

async fn callback(listener: TcpListener, state: &str) -> Result<String, String> {
    timeout(Duration::from_secs(300), async {
        loop {
            let (mut socket, _) = listener
                .accept()
                .await
                .map_err(|_| "Локальный вход был прерван.")?;
            if let Ok(Ok(Some(answer))) =
                timeout(Duration::from_secs(3), read_callback(&mut socket, state)).await
            {
                return answer;
            }
        }
    })
    .await
    .map_err(|_| "Время ожидания входа истекло.".to_owned())?
}

async fn read_callback(
    socket: &mut TcpStream,
    state: &str,
) -> Result<Option<Result<String, String>>, std::io::Error> {
    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while request.len() < 8192 && !request.windows(4).any(|window| window == b"\r\n\r\n") {
        let count = socket.read(&mut chunk).await?;
        if count == 0 {
            return Ok(None);
        }
        request.extend_from_slice(&chunk[..count]);
    }
    let first = String::from_utf8_lossy(&request);
    let target = first
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("GET "))
        .and_then(|line| line.split_once(' '))
        .map(|(target, _)| target);
    let answer = target.and_then(|target| {
        if !target.starts_with("/?") {
            return None;
        }
        let url = Url::parse(&format!("http://localhost{target}")).ok()?;
        let query = url.query_pairs().collect::<Vec<_>>();
        let value = |key| {
            query
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.to_string())
        };
        if value("state").as_deref() != Some(state) {
            return None;
        }
        Some(
            value("code")
                .filter(|code| !code.is_empty())
                .ok_or_else(|| "Microsoft не выдал разрешение на вход.".to_owned()),
        )
    });
    let (status, page) = if answer.as_ref().is_some_and(Result::is_ok) {
        (
            "200 OK",
            "Microsoft has returned to eekrCraft. You can close this tab.",
        )
    } else {
        (
            "400 Bad Request",
            "This eekrCraft authentication request was not accepted.",
        )
    };
    socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\r\n{page}", page.len()).as_bytes()).await?;
    Ok(answer)
}

async fn authorize(
    app: &AppHandle,
    progress: &impl Fn(&str),
) -> Result<(Verified, String), String> {
    let client_id = client_id()?;
    let http = http()?;
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "Не удалось открыть локальный порт входа.".to_owned())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let redirect = format!("http://localhost:{port}");
    let state = Uuid::new_v4().simple().to_string();
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse(MS_AUTHORIZE).map_err(|error| error.to_string())?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client_id.as_str()),
        ("redirect_uri", &redirect),
        ("response_type", "code"),
        ("scope", MS_SCOPE),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("prompt", "select_account"),
    ]);
    progress("Ожидание входа в браузере");
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| "Не удалось открыть системный браузер.".to_owned())?;
    let code = callback(listener, &state).await?;
    progress("Проверка сессии Microsoft");
    let tokens = microsoft_tokens(
        &http,
        &[
            ("client_id", &client_id),
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
            ("scope", MS_SCOPE),
        ],
    )
    .await?;
    let verified = exchange(&http, client_id, &tokens, progress).await?;
    let refresh_token = tokens
        .refresh_token
        .ok_or_else(|| "Microsoft не выдал токен обновления сессии.".to_owned())?;
    Ok((verified, refresh_token))
}

async fn credentials<T: Send + 'static>(
    id: String,
    operation: impl FnOnce(keyring::Entry) -> keyring::Result<T> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(move || {
        let entry = keyring::Entry::new(CREDENTIAL_SERVICE, &id)?;
        operation(entry)
    })
    .await
    .map_err(|_| "Не удалось открыть системное хранилище.".to_owned())?
    .map_err(|error| match error {
        keyring::Error::NoEntry => "Войдите в этот аккаунт Microsoft повторно.".to_owned(),
        _ => "Системное хранилище аккаунтов недоступно.".to_owned(),
    })
}

impl MicrosoftAuth {
    pub async fn session(&self, account: &Account) -> Result<LaunchAccount, String> {
        if account.kind != AccountKind::Microsoft {
            return Err(
                "Для запуска Minecraft выберите Microsoft-аккаунт с подтверждённым правом доступа."
                    .into(),
            );
        }
        let _credentials = self.credentials.lock().await;
        let client_id = client_id()?;
        let refresh_token = credentials(account.id.clone(), |entry| entry.get_password()).await?;
        let http = http()?;
        let tokens = microsoft_tokens(
            &http,
            &[
                ("client_id", &client_id),
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh_token),
                ("scope", MS_SCOPE),
            ],
        )
        .await?;
        let verified = exchange(&http, client_id, &tokens, &|_| {}).await?;
        if verified.account.id != account.id {
            return Err("Microsoft вернул другой игровой аккаунт. Выполните вход повторно.".into());
        }
        if let Some(new_token) = tokens.refresh_token {
            credentials(account.id.clone(), move |entry| {
                entry.set_password(&new_token)
            })
            .await?;
        }
        Ok(verified.session)
    }
}

#[tauri::command]
pub async fn microsoft_login(
    app: AppHandle,
    core: State<'_, Core>,
    auth: State<'_, MicrosoftAuth>,
    progress: Channel<String>,
) -> Result<Account, String> {
    let mut active = auth.active.lock().await;
    if active.is_some() {
        return Err("Вход через Microsoft уже начат.".into());
    }
    let (sender, mut cancellation) = watch::channel(false);
    *active = Some(sender);
    drop(active);
    let notify = |stage: &str| {
        let _ = progress.send(stage.to_owned());
    };
    let result = tokio::select! {
        biased;
        _ = cancellation.changed() => Err("Вход через Microsoft отменён.".into()),
        result = authorize(&app, &notify) => result,
    };
    let result = match result {
        Ok((verified, token)) => {
            let _credentials = auth.credentials.lock().await;
            async {
                credentials(verified.account.id.clone(), move |entry| {
                    entry.set_password(&token)
                })
                .await?;
                let state = core.save_microsoft(verified.account.clone()).await?;
                let _ = app.emit("launcher-state-changed", state);
                Ok(verified.account)
            }
            .await
        }
        Err(error) => Err(error),
    };
    *auth.active.lock().await = None;
    result
}

#[tauri::command]
pub async fn cancel_microsoft_login(auth: State<'_, MicrosoftAuth>) -> Result<(), String> {
    if let Some(sender) = auth.active.lock().await.as_ref() {
        let _ = sender.send(true);
    }
    Ok(())
}

#[tauri::command]
pub async fn add_guest_account(
    app: AppHandle,
    core: State<'_, Core>,
    name: String,
) -> Result<AppState, String> {
    let state = core.add_guest(name).await?;
    let _ = app.emit("launcher-state-changed", &state);
    Ok(state)
}

#[tauri::command]
pub async fn select_account(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<AppState, String> {
    let state = core.select_account(id).await?;
    let _ = app.emit("launcher-state-changed", &state);
    Ok(state)
}

#[tauri::command]
pub async fn remove_account(
    app: AppHandle,
    core: State<'_, Core>,
    auth: State<'_, MicrosoftAuth>,
    id: String,
) -> Result<AppState, String> {
    let _credentials = auth.credentials.lock().await;
    let state = core.state().await?;
    let account = state
        .accounts
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| "Аккаунт не найден.".to_owned())?;
    if state.completion.is_some() && state.accounts.len() == 1 {
        return Err("Добавьте другой аккаунт, прежде чем удалить текущий.".into());
    }
    if account.kind == AccountKind::Microsoft {
        credentials(id.clone(), |entry| match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            result => result,
        })
        .await?;
    }
    let state = core.remove_account(&id).await?;
    let _ = app.emit("launcher-state-changed", &state);
    Ok(state)
}
