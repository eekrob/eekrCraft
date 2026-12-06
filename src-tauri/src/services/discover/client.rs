use std::io;
use std::path::Path;
use std::time::Duration;

use reqwest::{Client, Response, StatusCode, Url, redirect};
use serde::de::DeserializeOwned;
use sha1::Sha1;
use sha2::{Digest, Sha512};
use tempfile::{NamedTempFile, TempPath};
use tokio::io::AsyncWriteExt;

use super::{Discover, db, install::Job, model::*};

const API: &str = "https://api.modrinth.com/v2";
const METADATA_LIMIT: usize = 16 * 1024 * 1024;
const IMAGE_LIMIT: usize = 8 * 1024 * 1024;
const DOWNLOAD_LIMIT: u64 = 1024 * 1024 * 1024;

pub fn http() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("eekrob/eekrCraft/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !transfer_host(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| error.to_string())
}

impl Discover {
    pub async fn search(&self, request: SearchRequest) -> Result<SearchPage, String> {
        let query = request.query.trim();
        if query.chars().count() > 150 || request.offset > 10_000 {
            return Err("Слишком длинный запрос или слишком большая страница.".into());
        }
        let sort = match request.sort.as_str() {
            "relevance" | "downloads" | "follows" | "newest" | "updated" => request.sort.as_str(),
            _ => return Err("Неизвестная сортировка каталога.".into()),
        };
        let mut facets = vec![vec![format!("all_project_types:{}", request.kind.api())]];
        for (facet, value) in [
            ("versions", request.minecraft),
            ("categories", request.loader),
            ("categories", request.category),
            ("license", request.license),
        ] {
            if let Some(value) = value.filter(|item| !item.is_empty()) {
                if value.len() > 96
                    || !value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+: ()".contains(&byte))
                {
                    return Err("Недопустимый фильтр каталога.".into());
                }
                facets.push(vec![format!("{facet}:{value}")]);
            }
        }
        let environments: &[&str] = match request.environment.as_deref() {
            None | Some("") => &[],
            Some("client") => &[
                "client_and_server",
                "client_only",
                "client_only_server_optional",
                "singleplayer_only",
                "client_or_server",
                "client_or_server_prefers_both",
            ],
            Some("server") => &[
                "client_and_server",
                "server_only",
                "server_only_client_optional",
                "dedicated_server_only",
                "client_or_server",
                "client_or_server_prefers_both",
            ],
            Some(_) => return Err("Неизвестная среда проекта.".into()),
        };
        if !environments.is_empty() {
            facets.push(
                environments
                    .iter()
                    .map(|value| format!("environment:{value}"))
                    .collect(),
            );
        }
        let encoded = serde_json::to_string(&facets).map_err(|error| error.to_string())?;
        self.api(
            "/search",
            &[
                ("query", query),
                ("facets", &encoded),
                ("index", sort),
                ("offset", &request.offset.to_string()),
                ("limit", "16"),
            ],
            300,
        )
        .await
    }

    pub async fn project(&self, id: &str) -> Result<Project, String> {
        validate_id(id)?;
        self.api(&format!("/project/{id}"), &[], 1800).await
    }

    pub async fn members(&self, id: &str) -> Result<Vec<Member>, String> {
        validate_id(id)?;
        self.api(&format!("/project/{id}/members"), &[], 1800).await
    }

    pub async fn version(&self, id: &str) -> Result<Version, String> {
        validate_id(id)?;
        self.api(&format!("/version/{id}"), &[], 3600).await
    }

    pub async fn versions(
        &self,
        id: &str,
        minecraft: Option<&str>,
        loader: Option<&str>,
    ) -> Result<Vec<Version>, String> {
        validate_id(id)?;
        let encoded_minecraft = minecraft.map(|item| serde_json::json!([item]).to_string());
        let encoded_loader = loader.map(|item| serde_json::json!([item]).to_string());
        let mut query = Vec::new();
        if let Some(value) = encoded_minecraft.as_deref() {
            query.push(("game_versions", value));
        }
        if let Some(value) = encoded_loader.as_deref() {
            query.push(("loaders", value));
        }
        self.api(&format!("/project/{id}/version"), &query, 900)
            .await
    }

    async fn api<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        ttl: i64,
    ) -> Result<T, String> {
        let url = Url::parse_with_params(&format!("{API}{path}"), query)
            .map_err(|error| error.to_string())?;
        let cached = db::get_cache(&*self.db()?, url.as_str());
        if let Some(value) = cached
            .as_ref()
            .filter(|(_, age)| (0..ttl).contains(age))
            .and_then(|(body, _)| serde_json::from_slice(body).ok())
        {
            return Ok(value);
        }
        let request = async {
            let _slot = self
                .slots
                .acquire()
                .await
                .map_err(|error| error.to_string())?;
            let response = self.fetch(url.clone(), true).await?;
            let body = limited(response, METADATA_LIMIT).await?;
            let value = serde_json::from_slice(&body)
                .map_err(|error| format!("Modrinth вернул неожиданные данные: {error}"))?;
            db::put_cache(&*self.db()?, url.as_str(), &body);
            Ok(value)
        }
        .await;
        request.or_else(|error| {
            cached
                .and_then(|(body, _)| serde_json::from_slice(&body).ok())
                .ok_or(error)
        })
    }

    pub async fn image(&self, source: &str) -> Result<Vec<u8>, String> {
        let url = parse_https(source)?;
        if url.host_str() != Some("cdn.modrinth.com") || !url.path().starts_with("/data/") {
            return Err("Неподдерживаемый адрес изображения Modrinth.".into());
        }
        if let Some((bytes, _)) = db::get_cache(&*self.db()?, url.as_str()) {
            return Ok(bytes);
        }
        let _slot = self
            .slots
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        let response = self.fetch(url.clone(), false).await?;
        if !matches!(
            response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/avif")
        ) {
            return Err("Modrinth вернул неподдерживаемое изображение.".into());
        }
        let bytes = limited(response, IMAGE_LIMIT).await?;
        db::put_cache(&*self.db()?, url.as_str(), &bytes);
        Ok(bytes)
    }

    async fn fetch(&self, url: Url, api: bool) -> Result<Response, String> {
        for retry in 0..3 {
            let result = self.client.get(url.clone()).send().await;
            match result {
                Ok(response) if response.status().is_success() => return Ok(response),
                Ok(response)
                    if retry < 2
                        && (response.status().is_server_error()
                            || response.status() == StatusCode::TOO_MANY_REQUESTS) =>
                {
                    let retry_seconds =
                        ["retry-after", "x-ratelimit-reset"]
                            .into_iter()
                            .find_map(|header| {
                                response
                                    .headers()
                                    .get(header)?
                                    .to_str()
                                    .ok()?
                                    .parse::<u64>()
                                    .ok()
                            });
                    let seconds = retry_seconds.unwrap_or(1 << retry);
                    if seconds > 15 {
                        return Err("Modrinth ограничил число запросов. Повторите позже.".into());
                    }
                    tokio::time::sleep(Duration::from_secs(seconds.max(1))).await;
                }
                Ok(response) => {
                    let status = response.status();
                    return Err(if status == StatusCode::TOO_MANY_REQUESTS {
                        "Modrinth ограничил число запросов. Повторите позже.".into()
                    } else if api && status == StatusCode::GONE {
                        "Эта версия API Modrinth больше не поддерживается.".into()
                    } else {
                        format!("Запрос к Modrinth не выполнен (HTTP {}).", status.as_u16())
                    });
                }
                Err(error) if retry == 2 => return Err(format!("Нет связи с Modrinth: {error}")),
                Err(_) => tokio::time::sleep(Duration::from_secs(1 << retry)).await,
            }
        }
        Err("Нет связи с Modrinth.".into())
    }

    pub async fn transfer(
        &self,
        url: &str,
        hashes: &Hashes,
        size: u64,
        folder: &Path,
        job: &Job,
        mut progress: TransferProgress,
    ) -> Result<TempPath, String> {
        let url = parse_https(url)?;
        if !transfer_host(&url)
            || hashes.sha512.len() != 128
            || !hashes.sha512.bytes().all(|byte| byte.is_ascii_hexdigit())
            || size == 0
            || size > DOWNLOAD_LIMIT
        {
            return Err("Источник, размер или контрольная сумма файла недопустимы.".into());
        }
        let _slot = job
            .wait(async {
                self.slots
                    .acquire()
                    .await
                    .map_err(|error| error.to_string())
            })
            .await?;
        let mut response = job.wait(self.fetch(url, false)).await?;
        if response
            .content_length()
            .is_some_and(|length| length != size)
        {
            return Err(format!("Неверный размер файла «{}».", progress.file));
        }
        let (file, path) = NamedTempFile::new_in(folder)
            .map_err(io_error)?
            .into_parts();
        let mut writer = tokio::fs::File::from_std(file);
        let mut sha512 = Sha512::new();
        let mut sha1 = Sha1::new();
        let mut last_update = std::time::Instant::now();
        while let Some(chunk) = job
            .wait(async { response.chunk().await.map_err(|error| error.to_string()) })
            .await?
        {
            progress.bytes += chunk.len() as u64;
            if progress.bytes > size {
                return Err(format!("Неверный размер файла «{}».", progress.file));
            }
            sha512.update(&chunk);
            sha1.update(&chunk);
            writer.write_all(&chunk).await.map_err(io_error)?;
            if last_update.elapsed() >= Duration::from_millis(100) {
                job.send(progress.clone());
                last_update = std::time::Instant::now();
            }
        }
        writer.sync_all().await.map_err(io_error)?;
        if progress.bytes != size
            || !digest_hex(&sha512.finalize()).eq_ignore_ascii_case(&hashes.sha512)
            || hashes.sha1.as_ref().is_some_and(|expected| {
                !digest_hex(&sha1.finalize()).eq_ignore_ascii_case(expected)
            })
        {
            return Err(format!(
                "Контрольная сумма файла «{}» не совпала.",
                progress.file
            ));
        }
        job.send(progress);
        Ok(path)
    }
}

async fn limited(mut response: Response, max: usize) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|length| length > max as u64)
    {
        return Err("Ответ Modrinth слишком велик.".into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Не удалось прочитать ответ Modrinth: {error}"))?
    {
        if body.len() + chunk.len() > max {
            return Err("Ответ Modrinth слишком велик.".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    {
        return Err("Некорректный идентификатор проекта Modrinth.".into());
    }
    Ok(())
}

pub fn parse_https(source: &str) -> Result<Url, String> {
    let url = Url::parse(source).map_err(|_| "Некорректный адрес ссылки.")?;
    if url.scheme() != "https"
        || url.username() != ""
        || url.password().is_some()
        || url.host_str().is_none()
        || url.port().is_some()
    {
        return Err("Разрешены только обычные HTTPS-ссылки.".into());
    }
    Ok(url)
}

fn transfer_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "cdn.modrinth.com"
                    | "cdn-raw.modrinth.com"
                    | "github.com"
                    | "raw.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
                    | "gitlab.com"
            )
        )
}

pub fn io_error(error: io::Error) -> String {
    format!("Файловая операция Modrinth не выполнена: {error}")
}

pub fn digest_hex(data: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(data.len() * 2);
    for &byte in data {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}
