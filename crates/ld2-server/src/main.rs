//! CLI реального сервера (PLAN-M12.1).
//!
//! Все настройки — в `server.toml` (D25): путь задаётся `--config` или
//! переменной окружения `LD2_SERVER_CONFIG` (только путь к файлу, не значение).

use std::path::PathBuf;
use std::process::ExitCode;

use ld2_server::config::{Config, ConfigError};
use tracing_subscriber::EnvFilter;

const HELP: &str = "\
ld2-server — реальный игровой сервер ld2 (docs/protocol.md, PostgreSQL)

Использование:
  ld2-server [--config PATH] [run]     запуск (значение по умолчанию)
  ld2-server [--config PATH] check     только проверить конфиг и выйти
  ld2-server [--config PATH] migrate   применить миграции и выйти
  ld2-server [--config PATH] revert    откатить ПОСЛЕДНЮЮ миграцию (одна
                                       версия вниз; данные откатываемой
                                       миграции теряются — up/down-пары)
  ld2-server [--config PATH] seed      применить сид контента в БД и выйти
                                       (работающий сервер не рестартует —
                                       см. hot reload `world.content_poll_s`)
  ld2-server --help                    эта справка

  --config PATH   путь к server.toml (по умолчанию ./server.toml;
                  альтернатива — переменная LD2_SERVER_CONFIG:
                  только путь к файлу, значение настройки — никогда)

Все настройки сервера — в файле конфига (D25); шаблон: server.example.toml.
";

#[derive(Clone, Copy)]
enum Command {
    Run,
    Check,
    Migrate,
    Revert,
    /// M27: применить сид контента в БД и выйти (без запуска сервера).
    Seed,
}

enum Args {
    Help,
    Parsed { command: Command, config: PathBuf },
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(std::env::args().skip(1))
}

/// Разбор аргументов из произвольного итератора (юнит-тесты без env).
fn parse_args_from<I>(mut args: I) -> Result<Args, String>
where
    I: Iterator<Item = String>,
{
    let mut command_name: Option<String> = None;
    let mut config: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Args::Help),
            "--config" => {
                let value = args.next().ok_or("--config: ожидается путь к файлу")?;
                config = Some(PathBuf::from(value));
            }
            "run" | "check" | "migrate" | "revert" | "seed" => {
                if command_name.is_some() {
                    return Err(format!("подкоманда указана дважды: {arg}"));
                }
                command_name = Some(arg);
            }
            other => return Err(format!("неизвестный аргумент {other} (см. --help)")),
        }
    }

    let command = match command_name.as_deref() {
        None | Some("run") => Command::Run,
        Some("check") => Command::Check,
        Some("migrate") => Command::Migrate,
        Some("revert") => Command::Revert,
        Some("seed") => Command::Seed,
        Some(other) => unreachable!("подкоманда проверена в цикле: {other}"),
    };
    let config = config
        .or_else(|| std::env::var_os("LD2_SERVER_CONFIG").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("server.toml"));
    Ok(Args::Parsed { command, config })
}

enum AppError {
    Usage(String),
    Config(ConfigError),
    Runtime(anyhow::Error),
}

impl From<String> for AppError {
    fn from(msg: String) -> Self {
        AppError::Usage(msg)
    }
}

impl From<ConfigError> for AppError {
    fn from(err: ConfigError) -> Self {
        AppError::Config(err)
    }
}

impl From<ld2_server::db::DbError> for AppError {
    fn from(err: ld2_server::db::DbError) -> Self {
        AppError::Runtime(anyhow::Error::new(err))
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Runtime(anyhow::Error::new(err))
    }
}

impl From<ld2_server::content::ContentError> for AppError {
    fn from(err: ld2_server::content::ContentError) -> Self {
        AppError::Runtime(anyhow::Error::new(err))
    }
}

async fn run() -> Result<(), AppError> {
    let (command, config_path) = match parse_args()? {
        Args::Help => {
            print!("{HELP}");
            return Ok(());
        }
        Args::Parsed { command, config } => (command, config),
    };

    // Fail-fast: без валидного конфига не запускаемся (D25), код выхода 2.
    let cfg = Config::load(&config_path)?;

    if matches!(command, Command::Check) {
        println!("конфиг {} валиден", config_path.display());
        return Ok(());
    }

    let filter =
        EnvFilter::try_new(&cfg.server.log_level).expect("log_level прошёл валидацию конфига");
    tracing_subscriber::fmt().with_env_filter(filter).init();

    // Откат — ДО connect(): тот сначала поднял бы схему вперёд (up).
    if matches!(command, Command::Revert) {
        return revert_one_step(&cfg).await;
    }

    let pool = ld2_server::db::connect(&cfg.database).await?;
    tracing::info!(
        "миграции применены, БД готова (пул: {} соед.)",
        cfg.database.max_connections
    );

    if matches!(command, Command::Migrate) {
        pool.close().await;
        return Ok(());
    }

    // M27: подкоманда `seed` — применить контент в БД и выйти. Работающий
    // сервер не рестартует: изменения из БД читаются на каждый запрос,
    // in-memory части подхватит hot reload (poll/SIGHUP/admin).
    if matches!(command, Command::Seed) {
        let seed = ld2_server::content::seed(&pool, &cfg.world.content_dir).await?;
        tracing::info!(
            "контент: {} (версия {}…)",
            if seed.applied {
                "сид применён"
            } else {
                "без изменений"
            },
            &seed.version[..12]
        );
        pool.close().await;
        return Ok(());
    }

    // Сид контента (D26): версия не изменилась → БД не трогается вообще
    // (ручные правки переживают перезапуск — критерий M12.3).
    let seed = ld2_server::content::seed(&pool, &cfg.world.content_dir).await?;
    tracing::info!(
        "контент: {} (версия {}…)",
        if seed.applied {
            "сид применён"
        } else {
            "без изменений"
        },
        &seed.version[..12]
    );

    // M28/B2: стартовые сумки существующим персонажам (идемпотентно).
    match ld2_server::db::items::ensure_bags(
        &pool,
        i32::try_from(cfg.gameplay.inventory.bag_slots).unwrap_or(0),
        ld2_server::db::items::STARTER_BAG_DEF,
    )
    .await
    {
        Ok(0) => {}
        Ok(n) => tracing::info!("сумки: выдан стартовый набор {n} персонажам"),
        Err(e) => tracing::warn!("сумки: не удалось выдать стартовый набор: {e}"),
    }

    let listener = tokio::net::TcpListener::bind(&cfg.server.bind).await?;
    let addr = listener.local_addr()?;
    tracing::info!(
        "сервер «{}» ({}) запускается: {addr}, ws → ws://{addr}/ws, \
         healthz → http://{addr}/healthz, контент {:?}, тик {} Гц, автосейв {} с, \
         hot reload {} с",
        cfg.server.name,
        cfg.server.region,
        cfg.world.content_dir,
        cfg.world.tick_hz,
        cfg.world.autosave_interval_s,
        cfg.world.content_poll_s
    );
    // M100: старые изученные рецепты → свитки (миграция 0052); item_defs
    // уже засеяны сидом выше.
    match ld2_server::db::craft::grant_migrated_scrolls(&pool).await {
        Ok(0) => {}
        Ok(n) => tracing::info!("рецепты: выдано свитков за старые рецепты — {n}"),
        Err(e) => tracing::warn!("рецепты: не удалось выдать свитки: {e}"),
    }

    let state = std::sync::Arc::new(ld2_server::state::AppState::new(cfg, pool, seed.version));

    // Живой мир: мобы из сида (эфемерны — D26/отклонение M12.5) + тик-луп
    // боя (D31): атаки, смерти, XP убийств (M12.5).
    ld2_server::tick::init(&state)
        .await
        .map_err(|e| AppError::Runtime(anyhow::Error::new(e)))?;
    tracing::info!("мир: мобов из сида — {}", {
        let world = state.world.lock().expect("мир");
        world.mob_count()
    });

    // M27 (hot reload, фаза 1): poll каталога + SIGHUP перечитывают
    // контент без рестарта (файлы, диалоги/магазины, кэш карты).
    ld2_server::reload::spawn_watcher(state.clone());

    ld2_server::app::serve(listener, state).await?;
    Ok(())
}

/// Откат **последней** применённой миграции (одна версия вниз): цель —
/// предыдущая применённая версия (или 0, если применена одна). Данные
/// откатываемых миграций удаляются безвозвратно.
async fn revert_one_step(cfg: &Config) -> Result<(), AppError> {
    let pool = ld2_server::db::pool(&cfg.database).await?;
    let map_err = |e: sqlx::Error| AppError::Runtime(anyhow::Error::new(e));

    // Свежая БД без лога миграций — откатывать нечего.
    let has_log: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(&pool)
        .await
        .map_err(map_err)?;
    let applied: Vec<i64> = if has_log {
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .map_err(map_err)?
    } else {
        Vec::new()
    };

    let target = match applied.as_slice() {
        [] => {
            tracing::info!("нет применённых миграций — откат не нужен");
            pool.close().await;
            return Ok(());
        }
        [_] => 0,
        rest => rest[rest.len() - 2],
    };
    sqlx::migrate!("./migrations")
        .undo(&pool, target)
        .await
        .map_err(|e| AppError::Runtime(anyhow::Error::new(e)))?;
    tracing::info!("откат до версии {target}: данные откатённых миграций удалены");
    pool.close().await;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(AppError::Usage(msg)) => {
            eprintln!("ошибка аргументов: {msg}\n\n{HELP}");
            ExitCode::from(2)
        }
        Err(AppError::Config(err)) => {
            eprintln!("{err}");
            ExitCode::from(2)
        }
        Err(AppError::Runtime(err)) => {
            eprintln!("{err:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> std::vec::IntoIter<String> {
        items
            .iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn seed_subcommand_parses() {
        match parse_args_from(argv(&["seed"])) {
            Ok(Args::Parsed { command, .. }) => assert!(matches!(command, Command::Seed)),
            _ => panic!("seed должна разбираться"),
        }
    }

    #[test]
    fn config_flag_combines_with_seed() {
        match parse_args_from(argv(&["--config", "custom.toml", "seed"])) {
            Ok(Args::Parsed { command, config }) => {
                assert!(matches!(command, Command::Seed));
                assert_eq!(config, PathBuf::from("custom.toml"));
            }
            _ => panic!("--config + seed должны разбираться"),
        }
    }

    #[test]
    fn unknown_argument_is_error() {
        assert!(parse_args_from(argv(&["seed", "--nope"])).is_err());
    }
}
