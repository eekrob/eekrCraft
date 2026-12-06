use reqwest::{Client, Response, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

const METADATA_LIMIT: u64 = 64 * 1024 * 1024;
const FILE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
pub(super) const CANCELLED: &str = "Операция отменена.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Signal {
    Continue,
    Cancel,
    Stop,
}

pub(super) type SignalReceiver = watch::Receiver<Signal>;

pub(super) fn check(signal: &SignalReceiver) -> Result<(), String> {
    if *signal.borrow() == Signal::Cancel {
        return Err(CANCELLED.into());
    }
    Ok(())
}

pub(super) async fn interrupted(signal: &mut SignalReceiver) -> Signal {
    loop {
        let value = *signal.borrow_and_update();
        if value != Signal::Continue {
            return value;
        }
        if signal.changed().await.is_err() {
            return Signal::Cancel;
        }
    }
}

#[derive(Clone)]
pub(crate) struct Transfer {
    client: Client,
}

impl Transfer {
    pub(crate) fn new() -> Result<Self, String> {
        Client::builder()
            .user_agent(concat!("eekrCraft/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .map(|client| Self { client })
            .map_err(|error| format!("Не удалось настроить сеть: {error}"))
    }

    async fn get(&self, url: &str, signal: &SignalReceiver) -> Result<Response, String> {
        let url = Url::parse(url).map_err(|_| "Некорректный адрес загрузки.".to_owned())?;
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return Err("Для загрузок требуются защищённые адреса HTTPS.".into());
        }
        let mut signal = signal.clone();
        tokio::select! {
            _ = interrupted(&mut signal) => Err(CANCELLED.into()),
            result = self.client.get(url).send() => result
                .and_then(Response::error_for_status)
                .map_err(|error| format!("Не удалось получить файл: {error}")),
        }
    }

    pub(super) async fn bytes(
        &self,
        url: &str,
        signal: &SignalReceiver,
    ) -> Result<Vec<u8>, String> {
        let mut response = self.get(url, signal).await?;
        let mut bytes = Vec::new();
        let mut signal = signal.clone();
        loop {
            let chunk = tokio::select! {
                _ = interrupted(&mut signal) => return Err(CANCELLED.into()),
                result = response.chunk() => result.map_err(|error| error.to_string())?,
            };
            let Some(chunk) = chunk else { break };
            if bytes.len() as u64 + chunk.len() as u64 > METADATA_LIMIT {
                return Err("Метаданные превышают допустимый размер.".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub(crate) async fn metadata<T: DeserializeOwned>(&self, url: &str) -> Result<T, String> {
        let (_sender, signal) = watch::channel(Signal::Continue);
        self.json(url, &signal).await
    }

    pub(super) async fn json<T: DeserializeOwned>(
        &self,
        url: &str,
        signal: &SignalReceiver,
    ) -> Result<T, String> {
        serde_json::from_slice(&self.bytes(url, signal).await?)
            .map_err(|error| format!("Получены некорректные метаданные: {error}"))
    }

    async fn maven_hash(&self, url: &str, signal: &SignalReceiver) -> Result<Hash, String> {
        if let Ok(bytes) = self.bytes(&format!("{url}.sha1"), signal).await {
            let text = String::from_utf8_lossy(&bytes);
            if let Some(hash) = text.split_whitespace().next()
                && let Ok(hash) = Hash::sha1(hash)
            {
                return Ok(hash);
            }
        }
        let bytes = self.bytes(&format!("{url}.sha256"), signal).await?;
        let text = String::from_utf8_lossy(&bytes);
        Hash::sha256(text.split_whitespace().next().unwrap_or_default())
    }

    pub(super) async fn maven_file(
        &self,
        url: &str,
        path: &Path,
        size: Option<u64>,
        signal: &SignalReceiver,
    ) -> Result<(), String> {
        check(signal)?;
        let filename = path
            .file_name()
            .ok_or_else(|| "Отсутствует имя для файла библиотеки.".to_owned())?;
        let cache = path.with_file_name(format!("{}.checksum.json", filename.to_string_lossy()));
        if let Ok(Checksum {
            url: original,
            hash,
        }) = super::read_json::<Checksum>(&cache).await
            && original == url
            && verify_existing(path, &hash, size, signal).await?
        {
            return Ok(());
        }
        let hash = self.maven_hash(url, signal).await?;
        let contents = serde_json::to_vec(&Checksum {
            url: url.into(),
            hash: hash.clone(),
        })
        .map_err(|error| error.to_string())?;
        self.file(url, path, hash, size, signal).await?;
        tokio::task::spawn_blocking(move || super::write_atomic(&cache, &contents))
            .await
            .map_err(|error| error.to_string())?
    }

    pub(crate) async fn metadata_or_empty<T>(&self, url: &str) -> Result<T, String>
    where
        T: DeserializeOwned + Default,
    {
        let (_sender, signal) = watch::channel(Signal::Continue);
        match self.json(url, &signal).await {
            Ok(data) => Ok(data),
            Err(error) if error.contains("404 Not Found") => Ok(T::default()),
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn verified_download(
        &self,
        url: &str,
        destination: &Path,
        digest: Hash,
        size: Option<u64>,
    ) -> Result<(), String> {
        let (_sender, signal) = watch::channel(Signal::Continue);
        self.file(url, destination, digest, size, &signal).await
    }

    pub(super) async fn file(
        &self,
        url: &str,
        destination: &Path,
        hash: Hash,
        size: Option<u64>,
        signal: &SignalReceiver,
    ) -> Result<(), String> {
        check(signal)?;
        super::super::storage::validate_absolute_path(destination)?;
        let parent = destination
            .parent()
            .ok_or_else(|| "У файла отсутствует папка назначения.".to_owned())?;
        ensure_directory(parent).await?;
        if verify_existing(destination, &hash, size, signal).await? {
            return Ok(());
        }
        let size_limit = size.unwrap_or(FILE_LIMIT);
        if size_limit > FILE_LIMIT {
            return Err("Файл превышает лимит загрузки.".into());
        }
        let mut response = self.get(url, signal).await?;
        let staged = NamedTempFile::new_in(parent).map_err(file_error)?;
        let mut writer = tokio::fs::File::from_std(staged.reopen().map_err(file_error)?);
        let mut hasher = hash.hasher();
        let mut written = 0u64;
        let mut signal = signal.clone();
        loop {
            let chunk = tokio::select! {
                _ = interrupted(&mut signal) => return Err(CANCELLED.into()),
                result = response.chunk() => result.map_err(|error| error.to_string())?,
            };
            let Some(chunk) = chunk else { break };
            written += chunk.len() as u64;
            if written > size_limit {
                return Err(format!(
                    "Размер скачанного файла «{}» превышает ожидаемый.",
                    destination.display()
                ));
            }
            hasher.update(&chunk);
            writer.write_all(&chunk).await.map_err(file_error)?;
        }
        if size.is_some_and(|size| size != written) || !hash.matches(hasher) {
            return Err(format!(
                "Файл «{}» не прошёл проверку целостности.",
                destination.display()
            ));
        }
        writer.flush().await.map_err(file_error)?;
        writer.sync_all().await.map_err(file_error)?;
        drop(writer);
        check(&signal)?;
        staged
            .persist(destination)
            .map_err(|error| file_error(error.error))?;
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) enum Hash {
    Sha1(String),
    Sha256(String),
}

#[derive(Deserialize, Serialize)]
struct Checksum {
    url: String,
    hash: Hash,
}

impl Hash {
    pub(crate) fn sha1(value: &str) -> Result<Self, String> {
        validate_hash(value, 40).map(Self::Sha1)
    }

    pub(crate) fn sha256(value: &str) -> Result<Self, String> {
        validate_hash(value, 64).map(Self::Sha256)
    }

    fn hasher(&self) -> Hasher {
        match self {
            Self::Sha1(_) => Hasher::Sha1(Sha1::new()),
            Self::Sha256(_) => Hasher::Sha256(Sha256::new()),
        }
    }

    fn matches(&self, hasher: Hasher) -> bool {
        match (self, hasher) {
            (Self::Sha1(expected), Hasher::Sha1(hasher)) => {
                matches_hex(expected, &hasher.finalize())
            }
            (Self::Sha256(expected), Hasher::Sha256(hasher)) => {
                matches_hex(expected, &hasher.finalize())
            }
            _ => false,
        }
    }
}

fn matches_hex(expected: &str, digest: &[u8]) -> bool {
    const HEX: &[u8] = b"0123456789abcdef";
    expected.len() == 2 * digest.len()
        && expected
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .zip(digest)
            .all(|(pair, byte)| {
                pair[0] == HEX[usize::from(byte >> 4)] && pair[1] == HEX[usize::from(byte & 0x0f)]
            })
}

enum Hasher {
    Sha1(Sha1),
    Sha256(Sha256),
}

impl Hasher {
    fn update(&mut self, data: &[u8]) {
        match self {
            Self::Sha1(hasher) => hasher.update(data),
            Self::Sha256(hasher) => hasher.update(data),
        }
    }
}

fn validate_hash(value: &str, length: usize) -> Result<String, String> {
    if value.len() != length || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Источник вернул неверную контрольную сумму.".into());
    }
    Ok(value.to_ascii_lowercase())
}

pub(super) async fn verify_existing(
    path: &Path,
    hash: &Hash,
    size: Option<u64>,
    signal: &SignalReceiver,
) -> Result<bool, String> {
    let metadata = match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(file_error(error)),
    };
    if is_link(&metadata) || !metadata.is_file() {
        return Err(format!("Ожидался обычный файл «{}».", path.display()));
    }
    if metadata.len() > FILE_LIMIT || size.is_some_and(|size| metadata.len() != size) {
        return Ok(false);
    }
    let mut buffer = vec![0; 128 * 1024];
    let mut file = tokio::fs::File::open(path).await.map_err(file_error)?;
    let mut hasher = hash.hasher();
    loop {
        check(signal)?;
        let count = file.read(&mut buffer).await.map_err(file_error)?;
        if count == 0 {
            return Ok(hash.matches(hasher));
        }
        hasher.update(&buffer[..count]);
    }
}

pub(super) async fn materialize_asset(
    source: &Path,
    destination: &Path,
    hash: &Hash,
    size: u64,
    signal: &SignalReceiver,
) -> Result<(), String> {
    super::super::storage::validate_absolute_path(destination)?;
    if verify_existing(destination, hash, Some(size), signal).await? {
        return Ok(());
    }
    let parent = destination
        .parent()
        .ok_or_else(|| "Папка ресурсов недоступна.".to_owned())?;
    ensure_directory(parent).await?;
    let staged = NamedTempFile::new_in(parent).map_err(file_error)?;
    tokio::fs::copy(source, staged.path())
        .await
        .map_err(file_error)?;
    check(signal)?;
    staged
        .persist(destination)
        .map_err(|error| file_error(error.error))?;
    Ok(())
}

fn is_link(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

pub(super) async fn ensure_directory(path: &Path) -> Result<(), String> {
    if let Ok(metadata) = tokio::fs::symlink_metadata(path).await {
        if metadata.is_dir() && !is_link(&metadata) {
            return Ok(());
        }
        return Err(format!("Ожидалась обычная папка «{}».", path.display()));
    }
    let mut missing = Vec::new();
    for ancestor in path.ancestors() {
        match tokio::fs::symlink_metadata(ancestor).await {
            Ok(metadata) if metadata.is_dir() && !is_link(&metadata) => break,
            Ok(_) => return Err(format!("Ожидалась обычная папка «{}».", ancestor.display())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => missing.push(ancestor),
            Err(error) => return Err(file_error(error)),
        }
    }
    for directory in missing.into_iter().rev() {
        match tokio::fs::create_dir(directory).await {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let metadata = tokio::fs::symlink_metadata(directory)
                    .await
                    .map_err(file_error)?;
                if !metadata.is_dir() || is_link(&metadata) {
                    return Err(format!(
                        "Ожидалась обычная папка «{}».",
                        directory.display()
                    ));
                }
            }
            Err(error) => return Err(file_error(error)),
        }
    }
    Ok(())
}

pub(super) fn relative_path(value: &str) -> Result<PathBuf, String> {
    if value.is_empty()
        || value.contains([':', '\\', '\0'])
        || value.split('/').any(|part| {
            part.is_empty() || part.ends_with(['.', ' ']) || part.chars().any(|ch| ch.is_control())
        })
    {
        return Err(format!("Недопустимый путь игрового файла «{value}»."));
    }
    let path = Path::new(value);
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("Недопустимый путь игрового файла «{value}»."));
    }
    Ok(path.to_owned())
}

pub(super) fn file_error(error: io::Error) -> String {
    format!("Ошибка работы с файлами Minecraft: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repairs_a_corrupt_local_asset_copy() {
        let directory = tempfile::tempdir().unwrap();
        let object = directory.path().join("object");
        let target = directory.path().join("legacy").join("resource");
        tokio::fs::write(&object, b"hello").await.unwrap();
        tokio::fs::create_dir(target.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&target, b"other").await.unwrap();
        let (_sender, signal) = watch::channel(Signal::Continue);
        let hash = Hash::sha1("aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d").unwrap();
        materialize_asset(&object, &target, &hash, 5, &signal)
            .await
            .unwrap();
        assert_eq!(tokio::fs::read(&target).await.unwrap(), b"hello");
    }
}
