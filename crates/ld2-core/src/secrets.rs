//! Хранение токенов в ОС-хранилище (ТЗ А4, НФР §8): macOS Keychain /
//! Windows Credential Manager / Secret Service. Токены и пароли **никогда**
//! не пишутся в конфиги и логи (protocol.md §4).
//!
//! В M0 — только smoke-тест DoD; публичный API задействуется с M1 (ФР-01,
//! экран входа и `auth.resume` — `transport` использует refresh-токен).

/// Фолбэк хранилища секретов для debug-сборок (M97).
///
/// В release секреты живут только в keyring (ТЗ A4). Но при локальной
/// разработке бинарь переподписывается ad-hoc на каждой сборке, и ACL
/// старой записи принадлежит прежней подписи: чтение/обновление падает
/// (`Invalid attempt to change the owner`), а запись — `errSecDuplicateItem`
/// («запись уже существует»). Поэтому в debug-сборке при ошибке keyring
/// секрет сохраняется в файл `dev-secrets.json` (права 0600) рядом с
/// данными приложения; путь можно переопределить `LD2_DEV_SECRETS`.
#[cfg(debug_assertions)]
mod dev_store {
    use std::collections::BTreeMap;
    use std::io::Write;
    use std::path::PathBuf;

    fn path() -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("LD2_DEV_SECRETS") {
            return Some(PathBuf::from(path));
        }
        crate::config::project_dirs()
            .ok()
            .map(|dirs| dirs.data_dir().join("dev-secrets.json"))
    }

    fn key(service: &str, host: &str, login: &str) -> String {
        format!("{service}|{host}|{login}")
    }

    fn read() -> BTreeMap<String, String> {
        path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write(map: &BTreeMap<String, String>) -> bool {
        let Some(path) = path() else { return false };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(json) = serde_json::to_string_pretty(map) else {
            return false;
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(mut file) => file
                .write_all(json.as_bytes())
                .and_then(|()| file.sync_all())
                .is_ok(),
            Err(_) => false,
        }
    }

    pub(super) fn get(service: &str, host: &str, login: &str) -> Option<String> {
        let mut map = read();
        map.remove(&key(service, host, login))
    }

    pub(super) fn set(service: &str, host: &str, login: &str, secret: &str) -> bool {
        let mut map = read();
        map.insert(key(service, host, login), secret.to_string());
        write(&map)
    }

    /// `true` — запись была и удалена из файла.
    pub(super) fn delete(service: &str, host: &str, login: &str) -> bool {
        let mut map = read();
        if map.remove(&key(service, host, login)).is_none() {
            return false;
        }
        write(&map)
    }
}

const SERVICE: &str = "ld2.client";

/// Ключ записи: `<host>:<login>` (одна запись на аккаунт/хост).
fn entry_key(host: &str, login: &str) -> String {
    format!("{host}:{login}")
}

pub fn set_token(host: &str, login: &str, token: &str) -> keyring::Result<()> {
    let entry = keyring::Entry::new(SERVICE, &entry_key(host, login))?;
    match entry.set_password(token) {
        Ok(()) => Ok(()),
        #[cfg(debug_assertions)]
        Err(error) => {
            if dev_store::set(SERVICE, host, login, token) {
                tracing::warn!(
                    "keyring: {error} — debug-сборка сохранила токен в dev-secrets.json (0600)"
                );
                Ok(())
            } else {
                Err(error)
            }
        }
        #[cfg(not(debug_assertions))]
        Err(error) => Err(error),
    }
}

pub fn get_token(host: &str, login: &str) -> keyring::Result<String> {
    #[cfg(debug_assertions)]
    if let Some(token) = dev_store::get(SERVICE, host, login) {
        return Ok(token);
    }
    let entry = keyring::Entry::new(SERVICE, &entry_key(host, login))?;
    entry.get_password()
}

pub fn delete_token(host: &str, login: &str) -> keyring::Result<()> {
    #[cfg(debug_assertions)]
    let dev_had = dev_store::delete(SERVICE, host, login);
    let entry = keyring::Entry::new(SERVICE, &entry_key(host, login))?;
    let result = entry.delete_credential();
    #[cfg(debug_assertions)]
    if dev_had && result.is_err() {
        return Ok(());
    }
    result
}

// ─── M16/F29j: «запомнить пароль» — отдельная запись от токена ──────────────

const PASSWORD_SERVICE: &str = "ld2.client.password";

pub fn set_password(host: &str, login: &str, password: &str) -> keyring::Result<()> {
    let entry = keyring::Entry::new(PASSWORD_SERVICE, &entry_key(host, login))?;
    match entry.set_password(password) {
        Ok(()) => Ok(()),
        #[cfg(debug_assertions)]
        Err(error) => {
            if dev_store::set(PASSWORD_SERVICE, host, login, password) {
                tracing::warn!(
                    "keyring: {error} — debug-сборка сохранила пароль в dev-secrets.json (0600)"
                );
                Ok(())
            } else {
                Err(error)
            }
        }
        #[cfg(not(debug_assertions))]
        Err(error) => Err(error),
    }
}

pub fn get_password(host: &str, login: &str) -> keyring::Result<String> {
    #[cfg(debug_assertions)]
    if let Some(password) = dev_store::get(PASSWORD_SERVICE, host, login) {
        return Ok(password);
    }
    let entry = keyring::Entry::new(PASSWORD_SERVICE, &entry_key(host, login))?;
    entry.get_password()
}

/// Удалить запомненный пароль; отсутствие записи — не ошибка.
pub fn delete_password(host: &str, login: &str) -> keyring::Result<()> {
    #[cfg(debug_assertions)]
    let dev_had = dev_store::delete(PASSWORD_SERVICE, host, login);
    let entry = keyring::Entry::new(PASSWORD_SERVICE, &entry_key(host, login))?;
    match entry.delete_credential() {
        Err(keyring::Error::NoEntry) => Ok(()),
        #[cfg(debug_assertions)]
        Err(_) if dev_had => Ok(()),
        other => other,
    }
}

/// Чтение записи с таймаутом: зависший диалог доступа macOS не должен
/// блокировать запуск приложения (инциденты M4/M5). Общий для токена
/// и запомненного пароля (D12).
fn get_with_timeout(
    service: &str,
    host: &str,
    login: &str,
    timeout: std::time::Duration,
) -> Option<String> {
    // M106-fix: dev-секрет читается без keyring — иначе на каждый запуск
    // всплывал диалог доступа macOS и старт ждал таймаут впустую.
    #[cfg(debug_assertions)]
    if let Some(secret) = dev_store::get(service, host, login) {
        return Some(secret);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let service = service.to_string();
    let host = host.to_string();
    let login = login.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(
            keyring::Entry::new(&service, &entry_key(&host, &login))
                .and_then(|entry| entry.get_password()),
        );
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(secret)) => Some(secret),
        Ok(Err(keyring::Error::NoEntry)) => {
            tracing::debug!("keyring: записи нет — нужен вход");
            None
        }
        Ok(Err(e)) => {
            tracing::warn!("keyring: ошибка чтения: {e}");
            None
        }
        Err(_) => {
            tracing::warn!(
                "keyring: нет ответа за {timeout:?} — стартую без чтения \
                 (диалог доступа macOS отложен)"
            );
            None
        }
    }
}

/// R5: запись/удаление с таймаутом — зависший диалог доступа macOS не
/// должен вешать UI-поток (чтение уже с таймаутом, D12). Таймаут —
/// `Ok(())`: операция, возможно, завершится позже в фоне.
fn write_with_timeout<F>(what: &str, timeout: std::time::Duration, op: F) -> keyring::Result<()>
where
    F: FnOnce() -> keyring::Result<()> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(op());
    });
    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(_) => {
            tracing::warn!("keyring: {what} не завершилась за {timeout:?} — пропущена");
            Ok(())
        }
    }
}

/// Запись токена с таймаутом (R5).
pub fn set_token_with_timeout(
    host: &str,
    login: &str,
    token: &str,
    timeout: std::time::Duration,
) -> keyring::Result<()> {
    let host = host.to_string();
    let login = login.to_string();
    let token = token.to_string();
    write_with_timeout("запись токена", timeout, move || {
        set_token(&host, &login, &token)
    })
}

/// Удаление токена с таймаутом (R5).
pub fn delete_token_with_timeout(
    host: &str,
    login: &str,
    timeout: std::time::Duration,
) -> keyring::Result<()> {
    let host = host.to_string();
    let login = login.to_string();
    write_with_timeout("удаление токена", timeout, move || {
        delete_token(&host, &login)
    })
}

/// Запись пароля с таймаутом (R5).
pub fn set_password_with_timeout(
    host: &str,
    login: &str,
    password: &str,
    timeout: std::time::Duration,
) -> keyring::Result<()> {
    let host = host.to_string();
    let login = login.to_string();
    let password = password.to_string();
    write_with_timeout("запись пароля", timeout, move || {
        set_password(&host, &login, &password)
    })
}

/// Удаление пароля с таймаутом (R5).
pub fn delete_password_with_timeout(
    host: &str,
    login: &str,
    timeout: std::time::Duration,
) -> keyring::Result<()> {
    let host = host.to_string();
    let login = login.to_string();
    write_with_timeout("удаление пароля", timeout, move || {
        delete_password(&host, &login)
    })
}

/// Чтение токена с таймаутом (D12).
pub fn get_token_with_timeout(
    host: &str,
    login: &str,
    timeout: std::time::Duration,
) -> Option<String> {
    get_with_timeout(SERVICE, host, login, timeout)
}

/// Чтение запомненного пароля с таймаутом (M16/F29j, паритет токена).
pub fn get_password_with_timeout(
    host: &str,
    login: &str,
    timeout: std::time::Duration,
) -> Option<String> {
    get_with_timeout(PASSWORD_SERVICE, host, login, timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smoke-тест DoD M0: запись → чтение → удаление в keychain.
    /// В окружениях без доступа к хранилищу (headless CI) — пропуск с пометкой.
    #[test]
    fn keyring_smoke() {
        let host = "ws://127.0.0.1:24817/ws";
        let login = format!("smoke-{}", std::process::id());

        match set_token(host, &login, "test-token-123") {
            Ok(()) => {
                assert_eq!(
                    get_token(host, &login).expect("чтение токена"),
                    "test-token-123"
                );
                delete_token(host, &login).expect("удаление токена");
                assert!(
                    get_token(host, &login).is_err(),
                    "после удаления чтение должно падать"
                );
                // M16/F29j: запомненный пароль — отдельная запись.
                set_password(host, &login, "pw-123").expect("запись пароля");
                assert_eq!(get_password(host, &login).expect("чтение пароля"), "pw-123");
                delete_password(host, &login).expect("удаление пароля");
                assert!(
                    get_password(host, &login).is_err(),
                    "пароль удалён — чтение падает"
                );
                tracing::info!("keyring smoke: ok");
            }
            Err(e) => {
                eprintln!("keyring smoke ПРОПУСК: окружение без хранилища ключей ({e})");
            }
        }
    }

    /// M97: dev-фолбэк пишет секрет в файл 0600 и читает его обратно,
    /// чтобы «Запомнить пароль» работал после переподписи debug-сборки.
    #[cfg(debug_assertions)]
    #[test]
    fn dev_store_roundtrip_uses_private_file() {
        let path = std::env::temp_dir().join(format!(
            "ld2-dev-secrets-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        ));
        std::env::set_var("LD2_DEV_SECRETS", &path);
        dev_store::delete("svc", "host", "login");
        assert_eq!(dev_store::get("svc", "host", "login"), None);
        assert!(dev_store::set("svc", "host", "login", "secret-1"));
        assert_eq!(
            dev_store::get("svc", "host", "login").as_deref(),
            Some("secret-1")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("файл создан")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "секрет только для владельца");
        }
        assert!(dev_store::delete("svc", "host", "login"));
        assert_eq!(dev_store::get("svc", "host", "login"), None);
        let _ = std::fs::remove_file(&path);
    }

    /// M10.3: обёртка чтения keyring обязана вернуться за таймаут даже при
    /// зависшем диалоге доступа (инцидент M4/M5).
    #[test]
    fn get_token_with_timeout_returns_none_for_missing_entry() {
        let start = std::time::Instant::now();
        let token = get_token_with_timeout(
            "ws://test-never:1/ws",
            "no-such-login",
            std::time::Duration::from_secs(2),
        );
        assert!(token.is_none(), "нет записи → None");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(3),
            "обёртка не зависает: {:?}",
            start.elapsed()
        );
    }
}
