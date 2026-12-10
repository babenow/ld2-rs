//! M109: правка `migrations/` должна пересобирать сервер — `sqlx::migrate!`
//! встраивает список миграций на этапе компиляции, а Cargo сам каталог не
//! отслеживает (иначе новая миграция не попадала в Docker-образ).
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
