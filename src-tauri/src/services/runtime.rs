use crate::models::{ComponentStage, ComponentStatus, JavaInstallation, RuntimeMode, Settings};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs::{self, File};
use std::io::Read;
#[cfg(windows)]
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use super::launch::transfer::{Hash, Transfer};
use super::storage::{canonical_path, validate_absolute_path};

pub const STATUS: ComponentStatus = ComponentStatus {
    name: "eekrRuntime",
    stage: ComponentStage::Available,
};
const JAVA_EXECUTABLE: &str = if cfg!(windows) { "java.exe" } else { "java" };
const MAX_CANDIDATES: usize = 96;
const MANAGED_MARKER: &str = ".eekrcraft-runtime";

#[derive(Deserialize)]
struct AdoptiumRelease {
    binary: AdoptiumBinary,
}

#[derive(Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

#[derive(Deserialize)]
struct AdoptiumPackage {
    name: String,
    link: String,
    checksum: String,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedRuntime {
    pub id: String,
    pub installation: JavaInstallation,
    pub size: u64,
}

pub async fn working_java(path: &Path) -> Result<JavaInstallation, String> {
    let metadata = verify(path).await?;
    let mut command = tokio::process::Command::new(&metadata.path);
    command
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let status = tokio::time::timeout(Duration::from_secs(12), command.status())
        .await
        .map_err(|_| "Проверка Java превысила время ожидания.".to_owned())?
        .map_err(|error| format!("Не удалось запустить Java: {error}"))?;
    if !status.success() {
        return Err(format!("Java завершила проверку с кодом {status}."));
    }
    Ok(metadata)
}

pub async fn choose_for_game(
    settings: &Settings,
    profile_override: Option<&str>,
    major: u16,
) -> Result<JavaInstallation, String> {
    let custom = profile_override
        .filter(|path| !path.is_empty())
        .or_else(|| {
            matches!(settings.runtime, RuntimeMode::Manual).then_some(settings.java_path.as_str())
        });
    if let Some(path) = custom {
        let java = working_java(Path::new(path)).await?;
        if java.major == major {
            return Ok(java);
        }
        return Err(format!(
            "Для этой версии Minecraft нужна Java {major}, выбрана Java {}.",
            java.major
        ));
    }
    let directory = settings.paths.runtime.clone();
    let paths = tokio::task::spawn_blocking(move || discover(&directory))
        .await
        .map_err(|error| error.to_string())?;
    let mut matching = Vec::new();
    for path in paths {
        if let Ok(java) = verify(&path).await
            && java.major == major
        {
            matching.push(java);
        }
    }
    matching.sort_by_cached_key(|java| {
        let is_managed = Path::new(&java.path).starts_with(&settings.paths.runtime);
        let preferred_source = match settings.runtime {
            RuntimeMode::Managed => is_managed,
            RuntimeMode::System => !is_managed,
            RuntimeMode::Manual => false,
        };
        let version: Vec<u32> = java
            .version
            .split(|ch: char| !ch.is_ascii_digit())
            .filter_map(|part| part.parse().ok())
            .collect();
        std::cmp::Reverse((preferred_source, version))
    });
    for candidate in matching {
        if let Ok(java) = working_java(Path::new(&candidate.path)).await {
            return Ok(java);
        }
    }
    if matches!(settings.runtime, RuntimeMode::Managed) {
        return install_managed(&settings.paths.runtime, major).await;
    }
    Err(format!(
        "Не найдена работающая Java {major}. Установите её в настройках запуска."
    ))
}

pub async fn install_managed(directory: &Path, major: u16) -> Result<JavaInstallation, String> {
    if !(8..=99).contains(&major) {
        return Err("Неизвестная основная версия Java.".into());
    }
    let (os, archive_extension) = match std::env::consts::OS {
        "windows" => ("windows", ".zip"),
        "linux" => ("linux", ".tar.gz"),
        "macos" => ("mac", ".tar.gz"),
        _ => return Err("На этой платформе автоматическая установка Java недоступна.".into()),
    };
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        "x86" => "x86",
        _ => return Err("Для этой архитектуры автоматическая установка Java недоступна.".into()),
    };
    let network = Transfer::new()?;
    let url = format!(
        "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture={architecture}&image_type=jre&os={os}&vendor=eclipse"
    );
    let mut releases: Vec<AdoptiumRelease> = network.metadata_or_empty(&url).await?;
    if releases.is_empty() {
        let url = url.replace("image_type=jre", "image_type=jdk");
        releases = network.metadata_or_empty(&url).await?;
    }
    let package = releases
        .into_iter()
        .next()
        .ok_or_else(|| {
            format!("Eclipse Adoptium не публикует Java {major} для {os} {architecture}.")
        })?
        .binary
        .package;
    if !package.name.ends_with(archive_extension)
        || !package
            .name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'))
        || reqwest::Url::parse(&package.link).ok().is_none_or(|url| {
            url.scheme() != "https"
                || url.host_str() != Some("github.com")
                || !url.path().starts_with(&format!(
                    "/adoptium/temurin{major}-binaries/releases/download/"
                ))
        })
    {
        return Err("Adoptium вернул неожиданный адрес или формат архива.".into());
    }
    let directory = directory.to_owned();
    let directory =
        tokio::task::spawn_blocking(move || super::storage::prepare_directory(&directory))
            .await
            .map_err(|error| error.to_string())??;
    let id = package.name.trim_end_matches(archive_extension);
    let destination = directory.join(id);
    if destination.exists() {
        return working_java(&managed_java_path(&destination)).await;
    }
    let staging = tempfile::tempdir_in(&directory).map_err(runtime_error)?;
    let archive_path = staging.path().join(&package.name);
    network
        .verified_download(
            &package.link,
            &archive_path,
            Hash::sha256(&package.checksum)?,
            Some(package.size),
        )
        .await?;
    let target = destination.clone();
    tokio::task::spawn_blocking(move || {
        let unpacked = staging.path().join("unpacked");
        fs::create_dir(&unpacked).map_err(runtime_error)?;
        extract_runtime(&archive_path, &unpacked)?;
        let roots: Vec<_> = fs::read_dir(&unpacked)
            .map_err(runtime_error)?
            .collect::<Result<_, _>>()
            .map_err(runtime_error)?;
        let home = roots
            .into_iter()
            .find(|entry| managed_java_path(&entry.path()).is_file())
            .map(|entry| entry.path())
            .ok_or_else(|| "В архиве отсутствует исполняемый комплект Java.".to_owned())?;
        let java = inspect_installation(&managed_java_path(&home))?;
        if java.major != major {
            return Err(format!(
                "Архив содержит Java {}, ожидалась Java {major}.",
                java.major
            ));
        }
        fs::write(home.join(MANAGED_MARKER), b"1").map_err(runtime_error)?;
        match fs::rename(&home, &target) {
            Ok(()) => Ok(()),
            Err(_) if target.exists() => Ok(()),
            Err(error) => Err(runtime_error(error)),
        }
    })
    .await
    .map_err(|error| error.to_string())??;
    working_java(&managed_java_path(&destination)).await
}

fn managed_java_path(directory: &Path) -> PathBuf {
    let mut directory = directory.to_owned();
    if cfg!(target_os = "macos") {
        directory = directory.join("Contents").join("Home");
    }
    directory.join("bin").join(JAVA_EXECUTABLE)
}

fn extract_runtime(archive: &Path, destination: &Path) -> Result<(), String> {
    let reader = File::open(archive).map_err(runtime_error)?;
    if cfg!(windows) {
        let mut archive = zip::ZipArchive::new(reader).map_err(|error| error.to_string())?;
        archive
            .extract(destination)
            .map_err(|error| error.to_string())?;
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(reader));
        archive.unpack(destination).map_err(runtime_error)?;
    }
    Ok(())
}

fn runtime_error(error: std::io::Error) -> String {
    format!("Ошибка работы с файлами Java: {error}")
}

pub async fn list_managed(directory: &Path) -> Result<Vec<ManagedRuntime>, String> {
    let directory = directory.to_owned();
    tokio::task::spawn_blocking(move || {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(runtime_error(error)),
        };
        let mut runtimes = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && path.join(MANAGED_MARKER).is_file()
                && let Ok(installation) = inspect_installation(&managed_java_path(&path))
            {
                runtimes.push(ManagedRuntime {
                    id: entry.file_name().to_string_lossy().into_owned(),
                    installation,
                    size: directory_size(&path)?,
                });
            }
        }
        runtimes.sort_by_key(|item| item.installation.major);
        Ok(runtimes)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub async fn remove_managed(
    directory: &Path,
    id: &str,
    protected_paths: Vec<String>,
) -> Result<(), String> {
    if !id.starts_with("OpenJDK")
        || id.len() > 200
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'))
    {
        return Err("Некорректный идентификатор установленной Java.".into());
    }
    let directory = directory.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let directory = canonical_path(&directory).map_err(runtime_error)?;
        let path = directory.join(id);
        let resolved = canonical_path(&path).map_err(runtime_error)?;
        if resolved != path
            || resolved.parent() != Some(&directory)
            || fs::read(resolved.join(MANAGED_MARKER)).as_deref().ok() != Some(b"1")
        {
            return Err("Выбрана папка за пределами управляемых установок Java.".into());
        }
        let installation = inspect_installation(&managed_java_path(&resolved))?;
        if !Path::new(&installation.path).starts_with(&resolved)
            || protected_paths.iter().any(|path| {
                canonical_path(Path::new(path)).is_ok_and(|path| path.starts_with(&resolved))
            })
        {
            return Err("Эта Java выбрана в настройках или в игровом профиле.".into());
        }
        fs::remove_dir_all(&resolved).map_err(runtime_error)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn directory_size(directory: &Path) -> Result<u64, String> {
    let mut total = 0u64;
    for entry in fs::read_dir(directory).map_err(runtime_error)? {
        let entry = entry.map_err(runtime_error)?;
        let kind = entry.file_type().map_err(runtime_error)?;
        if kind.is_dir() {
            total = total.saturating_add(directory_size(&entry.path())?);
        } else if kind.is_file() {
            total = total.saturating_add(entry.metadata().map_err(runtime_error)?.len());
        }
    }
    Ok(total)
}

pub fn discover(managed_directory: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for key in ["JAVA_HOME", "JDK_HOME", "JRE_HOME"] {
        if let Some(home) = env::var_os(key) {
            candidates.push(PathBuf::from(home).join("bin").join(JAVA_EXECUTABLE));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        candidates.extend(
            env::split_paths(&path)
                .take(MAX_CANDIDATES)
                .map(|folder| folder.join(JAVA_EXECUTABLE)),
        );
    }
    #[cfg(windows)]
    candidates.extend(registered_java_homes().map(|home| home.join("bin").join(JAVA_EXECUTABLE)));
    candidates.push(managed_directory.join("bin").join(JAVA_EXECUTABLE));
    for root in search_roots(managed_directory) {
        if validate_absolute_path(&root).is_err() {
            continue;
        }
        for child in fs::read_dir(root).into_iter().flatten().take(64).flatten() {
            let mut java_home = child.path();
            if cfg!(target_os = "macos") && java_home.extension().is_some_and(|ext| ext == "jdk") {
                java_home = java_home.join("Contents").join("Home");
            }
            candidates.push(java_home.join("bin").join(JAVA_EXECUTABLE));
        }
    }
    let mut unique = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|path| {
            validate_absolute_path(&path).ok()?;
            let canonical = canonical_path(&path).ok()?;
            validate_absolute_path(&canonical).ok()?;
            if canonical.is_file() && unique.insert(canonical.clone()) {
                return Some(canonical);
            }
            None
        })
        .take(MAX_CANDIDATES)
        .collect()
}

#[cfg(windows)]
fn registered_java_homes() -> impl Iterator<Item = PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };

    let mut homes = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].map(RegKey::predef) {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let access = KEY_READ | view;
            for entry in [
                r"SOFTWARE\JavaSoft\JDK",
                r"SOFTWARE\JavaSoft\JRE",
                r"SOFTWARE\JavaSoft\Java Development Kit",
                r"SOFTWARE\JavaSoft\Java Runtime Environment",
            ] {
                let Ok(registry) = root.open_subkey_with_flags(entry, access) else {
                    continue;
                };
                for version in registry.enum_keys().take(32).flatten() {
                    if let Ok(installation) = registry.open_subkey_with_flags(version, access)
                        && let Ok(home) = installation.get_value::<String, _>("JavaHome")
                    {
                        homes.push(PathBuf::from(home));
                    }
                }
            }
        }
    }
    homes.into_iter()
}

fn search_roots(managed_directory: &Path) -> Vec<PathBuf> {
    let mut roots = vec![managed_directory.to_owned()];
    #[cfg(windows)]
    {
        for folder in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(home) = env::var_os(folder) {
                let home = PathBuf::from(home);
                for vendor in [
                    "Java",
                    "Eclipse Adoptium",
                    "Eclipse Foundation",
                    "Microsoft",
                    "Amazon Corretto",
                    "BellSoft",
                    "Zulu",
                    "Semeru",
                ] {
                    let path = home.join(vendor);
                    if !roots.contains(&path) {
                        roots.push(path);
                    }
                }
            }
        }
        if let Some(home) = env::var_os("USERPROFILE") {
            roots.push(PathBuf::from(home).join(".jdks"));
        }
        if let Some(home) = env::var_os("LOCALAPPDATA") {
            let programs = PathBuf::from(home).join("Programs");
            roots.push(programs.join("Eclipse Adoptium"));
            roots.push(programs.join("Java"));
        }
    }
    #[cfg(not(windows))]
    {
        roots.extend(
            [
                "/usr/lib/jvm",
                "/usr/local/lib/jvm",
                "/Library/Java/JavaVirtualMachines",
            ]
            .map(PathBuf::from),
        );
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            roots.push(home.join(".jdks"));
            roots.push(home.join(".sdkman/candidates/java"));
            roots.push(home.join("Library/Java/JavaVirtualMachines"));
        }
    }
    roots
}

pub async fn verify(path: &Path) -> Result<JavaInstallation, String> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || inspect_installation(&path))
        .await
        .map_err(|error| format!("Не удалось завершить проверку Java: {error}"))?
}

fn inspect_installation(path: &Path) -> Result<JavaInstallation, String> {
    validate_absolute_path(path)?;
    if !named_java(path) {
        return Err(format!("Выберите исполняемый файл {JAVA_EXECUTABLE}."));
    }
    let path = canonical_path(path).map_err(|error| format!("Файл Java недоступен: {error}"))?;
    validate_absolute_path(&path)?;
    let java_home = path
        .parent()
        .filter(|part| {
            part.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
        })
        .and_then(Path::parent)
        .filter(|home| native_launcher(&path) && has_jvm(home))
        .ok_or_else(|| "Файл не входит в установленный исполняемый комплект Java.".to_owned())?;
    let release = release_version(&java_home.join("release")).or_else(|| {
        (java_home
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("jre")))
        .then(|| java_home.parent())
        .flatten()
        .and_then(|parent| release_version(&parent.join("release")))
    });
    let version = release
        .or_else(|| binary_version(&path))
        .ok_or_else(|| "В установленном комплекте Java не удалось определить версию.".to_owned())?;
    let major = version_major(&version)
        .ok_or_else(|| "Версия установленной Java имеет незнакомый формат.".to_owned())?;
    Ok(JavaInstallation {
        path: path.to_string_lossy().into_owned(),
        version,
        major,
        architecture: java_architecture(&path).map(str::to_owned),
    })
}

#[cfg(windows)]
fn java_architecture(path: &Path) -> Option<&'static str> {
    let mut file = regular_file(path).ok()?;
    let mut bytes = [0; 4];
    file.seek(SeekFrom::Start(0x3c)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    let pe_offset = u64::from(u32::from_le_bytes(bytes));
    file.seek(SeekFrom::Start(pe_offset)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    if bytes != *b"PE\0\0" {
        return None;
    }
    let mut code = [0; 2];
    file.read_exact(&mut code).ok()?;
    match u16::from_le_bytes(code) {
        0x014c => Some("x86"),
        0x8664 => Some("x86_64"),
        0xaa64 => Some("arm64"),
        _ => None,
    }
}

#[cfg(not(windows))]
fn java_architecture(path: &Path) -> Option<&'static str> {
    let release = path.parent()?.parent()?.join("release");
    let release = fs::read_to_string(release).ok()?;
    let arch = release
        .lines()
        .find_map(|line| line.strip_prefix("OS_ARCH="))?
        .trim_matches('"');
    match arch {
        "i386" | "i586" | "i686" | "x86" => Some("x86"),
        "amd64" | "x86_64" => Some("x86_64"),
        "aarch64" | "arm64" => Some("arm64"),
        _ => None,
    }
}

fn named_java(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(JAVA_EXECUTABLE))
}

fn native_launcher(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0) {
            return false;
        }
    }
    native_binary(path)
}

fn native_binary(path: &Path) -> bool {
    let Ok(mut file) = regular_file(path) else {
        return false;
    };
    let mut header = [0; 4];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    #[cfg(windows)]
    {
        header.starts_with(b"MZ") && has_pe_signature(&mut file)
    }
    #[cfg(not(windows))]
    {
        unix_binary(header)
    }
}

#[cfg(not(windows))]
fn unix_binary(header: [u8; 4]) -> bool {
    if cfg!(target_os = "macos") {
        return matches!(
            u32::from_be_bytes(header),
            0xfeed_face | 0xfeed_facf | 0xcefa_edfe | 0xcffa_edfe | 0xcafe_babe | 0xcafe_babf
        );
    }
    header == *b"\x7fELF"
}

#[cfg(windows)]
fn has_pe_signature(file: &mut File) -> bool {
    let mut buffer = [0; 4];
    if file.seek(SeekFrom::Start(0x3c)).is_err() || file.read_exact(&mut buffer).is_err() {
        return false;
    }
    let pe_offset = u64::from(u32::from_le_bytes(buffer));
    (0x40..=1_048_576).contains(&pe_offset)
        && file.seek(SeekFrom::Start(pe_offset)).is_ok()
        && file.read_exact(&mut buffer).is_ok()
        && buffer == *b"PE\0\0"
}

fn regular_file(path: &Path) -> std::io::Result<File> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(std::io::Error::other("expected regular file"));
    }
    File::open(path)
}

fn has_jvm(java_home: &Path) -> bool {
    #[cfg(windows)]
    for dir in ["bin", "jre/bin"] {
        for vm in ["server", "client", "default"] {
            if native_binary(&java_home.join(dir).join(vm).join("jvm.dll")) {
                return true;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let library = if cfg!(target_os = "macos") {
            "libjvm.dylib"
        } else {
            "libjvm.so"
        };
        for dir in ["lib", "jre/lib"] {
            let lib_dir = java_home.join(dir);
            if native_binary(&lib_dir.join("server").join(library))
                || fs::read_dir(&lib_dir)
                    .into_iter()
                    .flatten()
                    .take(32)
                    .flatten()
                    .any(|entry| {
                        ["server", "client"]
                            .iter()
                            .any(|vm| native_binary(&entry.path().join(vm).join(library)))
                    })
            {
                return true;
            }
        }
    }
    false
}

fn release_version(path: &Path) -> Option<String> {
    let mut contents = String::new();
    regular_file(path)
        .ok()?
        .take(16_384)
        .read_to_string(&mut contents)
        .ok()?;
    contents.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "JAVA_VERSION" {
            return None;
        }
        let version = value.trim().trim_matches('"');
        version_major(version)?;
        Some(version.to_owned())
    })
}

fn version_major(version: &str) -> Option<u16> {
    if version.is_empty()
        || version.len() > 64
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-+_".contains(&byte))
    {
        return None;
    }
    let value = version.strip_prefix("1.").unwrap_or(version);
    let end = value.bytes().take_while(u8::is_ascii_digit).count();
    if value
        .as_bytes()
        .get(end)
        .is_some_and(|byte| !b".-+_".contains(byte))
    {
        return None;
    }
    let major = value[..end].parse::<u16>().ok()?;
    if major == 0 {
        return None;
    }
    Some(major)
}

#[cfg(windows)]
fn binary_version(path: &Path) -> Option<String> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    use windows::core::{PCWSTR, w};

    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let path = PCWSTR(wide.as_ptr());
    // The UTF-16 path and version-resource buffer stay valid through all Win32 calls.
    unsafe {
        let size = GetFileVersionInfoSizeW(path, None);
        if size == 0 || size > 1_048_576 {
            return None;
        }
        let mut bytes = vec![0_u32; (size as usize).div_ceil(size_of::<u32>())];
        GetFileVersionInfoW(path, None, size, bytes.as_mut_ptr().cast()).ok()?;
        let mut info: *mut c_void = ptr::null_mut();
        let mut length = 0;
        if !VerQueryValueW(bytes.as_ptr().cast(), w!("\\"), &mut info, &mut length).as_bool()
            || info.is_null()
            || length < size_of::<VS_FIXEDFILEINFO>() as u32
        {
            return None;
        }
        let info = info.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        if info.dwSignature != 0xfeef_04bd {
            return None;
        }
        Some(format!(
            "{}.{}.{}.{}",
            info.dwProductVersionMS >> 16,
            info.dwProductVersionMS & 0xFFFF,
            info.dwProductVersionLS >> 16,
            info.dwProductVersionLS & 0xFFFF
        ))
    }
}

#[cfg(not(windows))]
fn binary_version(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_legacy_modern_and_early_access_versions() {
        assert_eq!(version_major("1.8.0_452"), Some(8));
        assert_eq!(version_major("17.0.15"), Some(17));
        assert_eq!(version_major("21-ea+14"), Some(21));
        assert_eq!(version_major("0.0.0"), None);
        assert_eq!(version_major("unknown"), None);
        assert_eq!(version_major("21unexpected"), None);
        assert_eq!(version_major("21\n22"), None);
    }

    #[tokio::test]
    async fn checks_installation_structure_before_reporting_version() {
        let directory = tempfile::tempdir().unwrap();
        let jdk = directory.path();
        let bin = jdk.join("bin");
        fs::create_dir(&bin).unwrap();
        let launcher = bin.join(JAVA_EXECUTABLE);
        fs::copy(env::current_exe().unwrap(), &launcher).unwrap();
        fs::write(jdk.join("release"), "JAVA_VERSION=\"21.0.7\"\n").unwrap();
        assert!(verify(&launcher).await.is_err());

        let library = if cfg!(windows) {
            jdk.join("bin/server/jvm.dll")
        } else if cfg!(target_os = "macos") {
            jdk.join("lib/server/libjvm.dylib")
        } else {
            jdk.join("lib/server/libjvm.so")
        };
        fs::create_dir_all(library.parent().unwrap()).unwrap();
        fs::write(&library, []).unwrap();
        assert!(verify(&launcher).await.is_err());
        fs::copy(env::current_exe().unwrap(), library).unwrap();
        let installation = verify(&launcher).await.unwrap();
        assert_eq!(installation.major, 21);
        assert_eq!(installation.version, "21.0.7");
        fs::write(&launcher, "not a native executable").unwrap();
        assert!(verify(&launcher).await.is_err());
    }
}
