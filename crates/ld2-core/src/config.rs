//! Конфигурация клиента: `<config_dir>/config.toml` (ТЗ ФР-19).
//!
//! Максимум серверных лимитов живёт в `evt/session.start` (protocol.md §5) —
//! здесь только локальные настройки: хост, язык.

use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Dev-адрес мока (PLAN-M0.md Фаза 2). В release-сборке `ws://` запрещён (ТЗ §8).
pub const DEFAULT_HOST: &str = "ws://127.0.0.1:24817/ws";

/// Каталоги данных приложения (macOS: `~/Library/Application Support/ld2/...`).
pub fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("ru", "ld2", "ld2").context("не удалось определить каталоги данных")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// Адрес сервера: `wss://` в release, `ws://` — только dev/localhost.
    pub host: String,
    /// M19 (ADR-013, protocol.md §15): домен discovery — если задан
    /// (непуст), адрес берётся из `GET https://<домен>/.well-known/
    /// ld2.json`; пуст/нет — прямой режим через `host` (обратная
    /// совместимость).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Код языка UI: `ru` | `en` (D8: таблицы ru/en с M0).
    pub lang: String,
    /// Последний логин — предзаполнение формы и ключ keyring (ФР-01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_login: Option<String>,
    /// Тема UI: `dark` | `light` (ФР-19).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Масштаб шрифта 1.0…1.4 — min font scale 12px (НФР доступность).
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
    /// Размер шрифта **сообщений чата**, px (M14/F8: 10…20, дефолт 12).
    #[serde(default = "default_chat_font_px")]
    pub chat_font_px: f32,
    /// Размер шрифта **строк лога мира**, px (M14/F8: 10…20, дефолт 12).
    #[serde(default = "default_log_font_px")]
    pub log_font_px: f32,
    /// Высота фрейма журнала мира, px (M39: 60…240, дефолт 96).
    #[serde(default = "default_log_height_px")]
    pub log_height_px: f32,
    /// Цвет строк «урон по персонажу» в журнале, hex (M14/F13).
    #[serde(default = "default_log_damage_color")]
    pub log_damage_color: String,
    /// Цвет строк «успешная атака персонажа», hex (M14/F13).
    #[serde(default = "default_log_attack_color")]
    pub log_attack_color: String,
    /// Жирный шрифт строк урона (M14/F13).
    #[serde(default = "default_true")]
    pub log_damage_bold: bool,
    /// OS-уведомления (D7, feature-flag `desktop.notify`).
    #[serde(default = "default_true")]
    pub notify: bool,
    /// Лимит истории чата на канал (НФР §8, настраивается).
    #[serde(default = "default_chat_limit")]
    pub chat_limit: usize,
    /// Состояние UI: открытая вкладка листа (ФР-19: сохраняется).
    #[serde(default = "default_sheet_tab")]
    pub sheet_tab: String,
    /// Состояние UI: открытая вкладка рюкзака (M16/F29b: сохраняется).
    #[serde(default = "default_backpack_tab")]
    pub backpack_tab: String,
    /// M16/F29j: «запомнить пароль» — галочка на экране входа и
    /// предзаполнение поля. Сам пароль хранится ТОЛЬКО в keyring
    /// (protocol.md §4), в конфиг не попадает.
    #[serde(default)]
    pub remember_password: bool,
    /// Состояние UI: свёрнут ли пати-виджет (ФР-19).
    #[serde(default)]
    pub party_collapsed: bool,
    /// Состояние UI: свёрнутые группы навыков в окне персонажа
    /// (заказчик 2026-11-20): иды `skills.skill_group`.
    #[serde(default)]
    pub sheet_collapsed: Vec<String>,
    /// Состояние UI: свёрнут ли чат (заказчик 2026-11-20) — открывается
    /// кнопкой в статус-баре; после разворачивания высота 50 %.
    #[serde(default)]
    pub chat_collapsed: bool,
    /// Доля высоты колонки под чат: 0.30 исходно, 0.50 после
    /// разворачивания из статус-бара (заказчик).
    #[serde(default = "default_chat_height_pct")]
    pub chat_height_pct: f32,
    /// Мат-фильтр исходящих сообщений (заказчик; вкл/выкл в настройках).
    #[serde(default)]
    pub chat_mute_filter: bool,
    /// M56: одна общая сумка — поле больше не используется (оставлено
    /// для разбора старых `config.toml`).
    #[serde(default = "default_true")]
    pub backpack_show_all_bags: bool,
    /// M50 (заказчик): журнал мира — первой вкладкой блока чата
    /// (в этом режиме мир-лог не рисуется под описанием локации).
    #[serde(default)]
    pub journal_in_chat: bool,
    /// M49: раздел «Вдали» — группы локаций свёрнуты по умолчанию
    /// (заказчик); переключается в настройках.
    #[serde(default = "default_true")]
    pub afar_groups_collapsed: bool,
    /// M49: «Вдали» показывает только «живых» — игроков, монстров и
    /// животных, NPC; выключено — все объекты соседних локаций.
    #[serde(default = "default_true")]
    pub afar_only_living: bool,
    /// M49: показывать NPC в разделе «Вдали» (можно отключить).
    #[serde(default = "default_true")]
    pub afar_show_npcs: bool,
    /// M106: вид HP противников в списке/блоке цели: `numbers`, `bar`,
    /// `percents`, `numbers_percents`, `numbers_bar` (дефолт).
    #[serde(default = "default_enemy_hp_display")]
    pub enemy_hp_display: String,
    /// M106: показывать HP противников (горячая клавиша переключает).
    #[serde(default = "default_true")]
    pub enemy_hp_visible: bool,
    /// M106: HP в блоке цели — отдельная настройка (по умолчанию видно).
    #[serde(default = "default_true")]
    pub target_hp_visible: bool,
    /// M108: где всплывает урон игрока — у блока цели (`target`) или в
    /// списке существ (`list`); массовый урон всегда в списке.
    #[serde(default = "default_damage_float_place")]
    pub damage_float_place: String,
    /// M54 (заказчик): избранные рецепты окна станции (id рецептов);
    /// фильтр «Избранное» показывает только их.
    #[serde(default)]
    pub craft_favorites: Vec<String>,
    /// M64: назначенные ячейки нижней панели действий (ряды 0..3,
    /// ячейки 0..5). Хранится разреженно: незанятых записей нет.
    #[serde(default)]
    pub action_bar: Vec<ActionBinding>,
    /// Горячие клавиши — ремаппинг (ФР-19): см. [`Hotkeys`].
    #[serde(default)]
    pub hotkeys: Hotkeys,
}

fn default_theme() -> String {
    crate::domain::THEME_DARK.into()
}
fn default_chat_font_px() -> f32 {
    12.0
}

fn default_log_font_px() -> f32 {
    12.0
}

fn default_log_height_px() -> f32 {
    96.0
}

fn default_log_damage_color() -> String {
    "#e06c75".into()
}

fn default_log_attack_color() -> String {
    "#61afef".into()
}

/// Hex-цвет: `#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa`, `#` опционален.
/// Зеркало `ely::forms::parse_hex` — клиент принимает те же формы,
/// какие проходят sanitize (юнит-тест ниже).
pub fn is_hex_color(text: &str) -> bool {
    let digits = text.trim().trim_start_matches('#');
    matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

fn default_font_scale() -> f32 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_chat_limit() -> usize {
    5_000
}
fn default_sheet_tab() -> String {
    "skills".into()
}
fn default_backpack_tab() -> String {
    // Первая вкладка рюкзака — «Все предметы» (M16/F29g).
    "all".into()
}

/// Ремаппинг горячих клавиш (ФР-19): действие → спецификация вида
/// `alt+up` / `tab` (формат — [`crate::ui::hotkey`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hotkeys {
    /// Навигация: север.
    #[serde(default = "hk_alt_up")]
    pub nav_up: String,
    #[serde(default = "hk_alt_down")]
    pub nav_down: String,
    #[serde(default = "hk_alt_left")]
    pub nav_left: String,
    #[serde(default = "hk_alt_right")]
    pub nav_right: String,
    /// Цикл целей (Tab, ФР-05).
    #[serde(default = "hk_tab")]
    pub cycle_target: String,
    // ── M14/F4: боевые действия панели (цифры 1–6; Esc занят
    // диалогами, поэтому «Побег» — не Esc, а 4) ──
    /// Обычная атака (всегда первая кнопка панели).
    #[serde(default = "hk_space")]
    pub action_attack: String,
    /// Мощный удар (открывается владением мечом 5).
    #[serde(default = "hk_alt_digit2")]
    pub action_power_strike: String,
    /// Раскол (зарезервирован под cleave — кнопка скрыта).
    #[serde(default = "hk_alt_digit3")]
    pub action_cleave: String,
    /// Побег из боя.
    #[serde(default = "hk_alt_digit4")]
    pub action_flee: String,
    /// Руна посоха.
    #[serde(default = "hk_alt_digit5")]
    pub action_rune: String,
    /// Свиток/зелье (расходник).
    #[serde(default = "hk_alt_digit6")]
    pub action_consumable: String,
    // ── M15/F25: окно персонажа ──
    /// Открыть/закрыть окно персонажа.
    #[serde(default = "hk_char")]
    pub open_character: String,
    // ── M16/F29b: окно рюкзака ──
    /// Открыть/закрыть окно рюкзака (дефолт «i» — классика MMO).
    #[serde(default = "hk_backpack")]
    pub open_backpack: String,
    // ── M18/F36: окно квестов ──
    /// Открыть/закрыть окно квестов (дефолт «j» — journal).
    #[serde(default = "hk_quests")]
    pub open_quests: String,
    // ── M21: окно профессий ──
    /// Открыть/закрыть окно профессий (дефолт «p» — profession).
    #[serde(default = "hk_professions")]
    pub open_professions: String,
    // ── M26: окно карты мира ──
    /// Открыть/закрыть окно карты (дефолт «m» — map).
    #[serde(default = "hk_map")]
    pub open_map: String,
    /// M106: показать/скрыть HP противников (дефолт «h» — health).
    #[serde(default = "hk_toggle_enemy_hp")]
    pub toggle_enemy_hp: String,
}

fn hk_alt_up() -> String {
    "alt+up".into()
}
fn hk_alt_down() -> String {
    "alt+down".into()
}
fn hk_alt_left() -> String {
    "alt+left".into()
}
fn hk_alt_right() -> String {
    "alt+right".into()
}
fn hk_tab() -> String {
    "tab".into()
}
fn hk_digit1() -> String {
    "1".into()
}
/// M64: атака — пробел (цифры 1–5 заняты ячейками панели действий).
fn hk_space() -> String {
    "space".into()
}
/// M64: старые активки — alt+цифра (цифры 1–5 отданы панели).
fn hk_alt_digit2() -> String {
    "alt+2".into()
}
fn hk_alt_digit3() -> String {
    "alt+3".into()
}
fn hk_alt_digit4() -> String {
    "alt+4".into()
}
fn hk_alt_digit5() -> String {
    "alt+5".into()
}
fn hk_alt_digit6() -> String {
    "alt+6".into()
}
fn hk_char() -> String {
    "c".into()
}
fn hk_backpack() -> String {
    "i".into()
}
fn hk_quests() -> String {
    "j".into()
}
fn hk_professions() -> String {
    "p".into()
}

fn hk_map() -> String {
    "m".into()
}
fn hk_toggle_enemy_hp() -> String {
    "h".into()
}

/// M106: идентификаторы вида HP противников в `config.toml`.
pub const ENEMY_HP_NUMBERS: &str = "numbers";
pub const ENEMY_HP_BAR: &str = "bar";
pub const ENEMY_HP_PERCENTS: &str = "percents";
pub const ENEMY_HP_NUMBERS_PERCENTS: &str = "numbers_percents";
pub const ENEMY_HP_NUMBERS_BAR: &str = "numbers_bar";

/// M108: всплывающий урон — у цели (`target`) или в списке (`list`).
pub const DAMAGE_FLOAT_TARGET: &str = "target";
pub const DAMAGE_FLOAT_LIST: &str = "list";

/// M106: разобранный вид HP противников.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyHpMode {
    Numbers,
    Bar,
    Percents,
    NumbersPercents,
    NumbersBar,
}

/// M106: строка конфига → вид HP; неизвестное значение — дефолт.
pub fn enemy_hp_mode(value: &str) -> EnemyHpMode {
    match value {
        ENEMY_HP_NUMBERS => EnemyHpMode::Numbers,
        ENEMY_HP_BAR => EnemyHpMode::Bar,
        ENEMY_HP_PERCENTS => EnemyHpMode::Percents,
        ENEMY_HP_NUMBERS_PERCENTS => EnemyHpMode::NumbersPercents,
        _ => EnemyHpMode::NumbersBar,
    }
}

fn default_enemy_hp_display() -> String {
    ENEMY_HP_NUMBERS_BAR.into()
}

fn default_damage_float_place() -> String {
    DAMAGE_FLOAT_TARGET.into()
}

/// M108: строка конфига → место всплывающего урона (неизвестное — цель).
pub fn damage_float_place(value: &str) -> &'static str {
    if value == DAMAGE_FLOAT_LIST {
        DAMAGE_FLOAT_LIST
    } else {
        DAMAGE_FLOAT_TARGET
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            nav_up: hk_alt_up(),
            nav_down: hk_alt_down(),
            nav_left: hk_alt_left(),
            nav_right: hk_alt_right(),
            cycle_target: hk_tab(),
            action_attack: hk_space(),
            action_power_strike: hk_alt_digit2(),
            action_cleave: hk_alt_digit3(),
            action_flee: hk_alt_digit4(),
            action_rune: hk_alt_digit5(),
            action_consumable: hk_alt_digit6(),
            open_character: hk_char(),
            open_backpack: hk_backpack(),
            open_quests: hk_quests(),
            open_professions: hk_professions(),
            open_map: hk_map(),
            toggle_enemy_hp: hk_toggle_enemy_hp(),
        }
    }
}

/// Все действия ремаппинга: `(название, спецификация)` — для UI настроек.
impl Hotkeys {
    pub fn entries(&mut self) -> Vec<(&'static str, &mut String)> {
        vec![
            ("nav_up", &mut self.nav_up),
            ("nav_down", &mut self.nav_down),
            ("nav_left", &mut self.nav_left),
            ("nav_right", &mut self.nav_right),
            ("cycle_target", &mut self.cycle_target),
            ("action_attack", &mut self.action_attack),
            ("action_power_strike", &mut self.action_power_strike),
            ("action_cleave", &mut self.action_cleave),
            ("action_flee", &mut self.action_flee),
            ("action_rune", &mut self.action_rune),
            ("action_consumable", &mut self.action_consumable),
            ("open_character", &mut self.open_character),
            ("open_backpack", &mut self.open_backpack),
            ("open_quests", &mut self.open_quests),
            ("open_professions", &mut self.open_professions),
            ("open_map", &mut self.open_map),
            ("toggle_enemy_hp", &mut self.toggle_enemy_hp),
        ]
    }
}

/// Guard безопасности (НФР §8): в release-сборке `ws://` допустим только для
/// localhost (dev-мок); внешние `ws://` — запрещены, нужен `wss://`.
/// `release`-флаг вынесен параметром — тесты проверяют обе ветки.
pub fn host_allowed(host: &str, release: bool) -> bool {
    if !release {
        return true; // dev-сборка: любые адреса (ФР-19)
    }
    if !host.starts_with("ws://") {
        return true; // wss:// и прочее
    }
    // R2: сравнение по hostname целиком (substring пропускал
    // `localhost.evil.com`); схема → authority (без пути/query) →
    // userinfo → IPv6-скобки/порт разбираются явно.
    let rest = &host["ws://".len()..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let authority = match authority.rsplit_once('@') {
        Some((_, a)) => a, // user:pass@host
        None => authority,
    };
    let hostname = if let Some(stripped) = authority.strip_prefix('[') {
        match stripped.split_once(']') {
            Some((h, _)) => h,
            None => return false,
        }
    } else if let Some((h, _)) = authority.split_once(':') {
        h
    } else {
        authority
    };
    matches!(
        hostname.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

impl Config {
    /// Защита: пустой логин — не логин (иначе keyring ищет мусорную запись,
    /// а macOS может зависнуть на диалоге доступа — M4-инцидент).
    pub fn sanitize(self) -> Self {
        // Release-бинарник — guard действует; dev/тесты — без ограничений
        // (семантика host_allowed; обе ветки гоняются через sanitize_for).
        self.sanitize_for(!cfg!(debug_assertions))
    }

    /// sanitize с явным release-флагом. R2b: host из config.toml идёт в
    /// транспорт мимо UI-guard (ApplyHost) — валидируем здесь же:
    /// невалидный `ws://` (release) → сброс на дефолт с предупреждением.
    pub fn sanitize_for(mut self, release: bool) -> Self {
        if !host_allowed(&self.host, release) {
            tracing::warn!(
                "host '{}' не проходит guard ws:// (release) — сброшен на дефолт",
                self.host
            );
            self.host = DEFAULT_HOST.to_string();
        }
        if self.last_login.as_deref() == Some("") {
            self.last_login = None;
        }
        // НФР: min font scale 12px ≈ 1.0 от базы; потолок — 1.4 (чтение).
        self.font_scale = self.font_scale.clamp(1.0, 1.4);
        // M64: панель действий — только известные ряды/ячейки/виды,
        // без дублей (последняя привязка побеждает).
        self.action_bar.retain(|b| {
            b.bar < 3 && b.slot < 5 && matches!(b.kind.as_str(), "spell" | "item" | "skill")
        });
        let mut seen = std::collections::HashSet::new();
        self.action_bar.retain(|b| seen.insert((b.bar, b.slot)));
        // M64: миграция боевых хоткеев — цифры 1–5 отданы ячейкам
        // нижней панели действий; старые значения переносим на
        // альтернативные клавиши (атака — пробел).
        if self.hotkeys.action_attack == hk_digit1() {
            self.hotkeys.action_attack = hk_space();
        }
        for (value, alt) in [
            (&mut self.hotkeys.action_power_strike, hk_alt_digit2()),
            (&mut self.hotkeys.action_cleave, hk_alt_digit3()),
            (&mut self.hotkeys.action_flee, hk_alt_digit4()),
            (&mut self.hotkeys.action_rune, hk_alt_digit5()),
            (&mut self.hotkeys.action_consumable, hk_alt_digit6()),
        ] {
            if matches!(value.as_str(), "2" | "3" | "4" | "5" | "6") {
                *value = alt;
            }
        }
        // M14/F8: шрифты чата и лога — 10…20 px (за пределами — дефолт
        // диапазона, как у chat_limit).
        self.chat_font_px = self.chat_font_px.clamp(10.0, 20.0);
        self.log_font_px = self.log_font_px.clamp(10.0, 20.0);
        self.log_height_px = self.log_height_px.clamp(60.0, 240.0);
        // M14/F13: битый hex → дефолтный цвет (записан ColorPicker'ом
        // или отредактирован руками в config.toml).
        if !is_hex_color(&self.log_damage_color) {
            self.log_damage_color = default_log_damage_color();
        }
        if !is_hex_color(&self.log_attack_color) {
            self.log_attack_color = default_log_attack_color();
        }
        if !(100..=10_000).contains(&self.chat_limit) {
            self.chat_limit = default_chat_limit();
        }
        // Высота чата — доля колонки (заказчик): разумные границы.
        self.chat_height_pct = self.chat_height_pct.clamp(0.15, 0.9);
        if self.theme != "light" {
            self.theme = default_theme();
        }
        if enemy_hp_mode(&self.enemy_hp_display) == EnemyHpMode::NumbersBar
            && self.enemy_hp_display != ENEMY_HP_NUMBERS_BAR
        {
            self.enemy_hp_display = default_enemy_hp_display();
        }
        if self.damage_float_place != DAMAGE_FLOAT_LIST {
            self.damage_float_place = DAMAGE_FLOAT_TARGET.into();
        }
        self
    }
}

/// Дефолт высоты чата (30 % колонки — заказчик 2026-11-20).
fn default_chat_height_pct() -> f32 {
    0.30
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: DEFAULT_HOST.to_string(),
            domain: None,
            lang: "ru".to_string(),
            last_login: None,
            theme: default_theme(),
            font_scale: default_font_scale(),
            chat_font_px: default_chat_font_px(),
            log_font_px: default_log_font_px(),
            log_height_px: default_log_height_px(),
            log_damage_color: default_log_damage_color(),
            log_attack_color: default_log_attack_color(),
            log_damage_bold: true,
            notify: default_true(),
            chat_limit: default_chat_limit(),
            sheet_tab: default_sheet_tab(),
            backpack_tab: default_backpack_tab(),
            remember_password: false,
            party_collapsed: false,
            sheet_collapsed: Vec::new(),
            chat_collapsed: false,
            chat_height_pct: default_chat_height_pct(),
            chat_mute_filter: false,
            backpack_show_all_bags: true,
            journal_in_chat: false,
            afar_groups_collapsed: true,
            afar_only_living: true,
            afar_show_npcs: true,
            enemy_hp_display: default_enemy_hp_display(),
            enemy_hp_visible: true,
            damage_float_place: default_damage_float_place(),
            target_hp_visible: true,
            craft_favorites: Vec::new(),
            action_bar: Vec::new(),
            hotkeys: Hotkeys::default(),
        }
    }
}

/// Загрузка/сохранение `config.toml`; файл создаётся с дефолтом при первом запуске.
/// M64: привязка ячейки панели действий.
/// `bar`: 0 — «Приёмы» (магия), 1 — «Действия» (любое используемое),
/// 2 — «Зелье 1»/«Зелье 2»; `slot`: 0..5. `kind`: `spell` | `item` |
/// `skill`; `id` — идентификатор для клика (для `spell` —
/// `"{staff_uid}:{socket}"`, для `item` — `def_id`, для `skill` — id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionBinding {
    pub bar: u8,
    pub slot: u8,
    pub kind: String,
    pub id: String,
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn open() -> Result<Self> {
        let dirs = project_dirs()?;
        Ok(Self {
            path: dirs.config_dir().join("config.toml"),
        })
    }

    pub fn load(&self) -> Result<Config> {
        if !self.path.exists() {
            let cfg = Config::default();
            self.save(&cfg)?;
            tracing::info!("создан конфиг по умолчанию: {}", self.path.display());
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(&self.path)
            .with_context(|| format!("чтение конфига {}", self.path.display()))?;
        // R17: сбой разбора не должен делать запуск невозможным
        // (обрыв питания при записи) — битый файл уходит в .bak,
        // стартуем с дефолтом.
        let Ok(parsed) = toml::from_str::<Config>(&text) else {
            let backup = self.path.with_extension("bak.toml");
            let _ = std::fs::rename(&self.path, &backup);
            tracing::warn!(
                "конфиг {} не разобран — сохранён как {}, старт с дефолтом",
                self.path.display(),
                backup.display()
            );
            let cfg = Config::default();
            self.save(&cfg)?;
            return Ok(cfg);
        };
        Ok(parsed.sanitize())
    }

    pub fn save(&self, cfg: &Config) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(cfg).context("сериализация конфига")?;
        // R17: атомарная запись — temp+rename (обрыв питания не оставит
        // битый config.toml, R17-load подстрахует, если всё же).
        let tmp = self.path.with_extension("tmp.toml");
        std::fs::write(&tmp, text).with_context(|| format!("запись конфига {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("замена конфига {}", self.path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M49: новые настройки раздела «Вдали» — в старом файле их нет,
    /// дефолты дают свёрнутые группы и «только живые» с показом NPC.
    #[test]
    fn afar_settings_default_to_collapsed_living_with_npcs() {
        let parsed: Config =
            toml::from_str("host = \"ws://127.0.0.1:24817/ws\"\nlang = \"ru\"").expect("разбор");
        assert!(parsed.afar_groups_collapsed);
        assert!(parsed.afar_only_living);
        assert!(parsed.afar_show_npcs);
        // M50 (заказчик): «Журнал в чате» — по умолчанию выключен:
        // мир-лог остаётся под описанием локации.
        assert!(!parsed.journal_in_chat);
        // M54 (заказчик): избранных рецептов в старом файле нет —
        // список пуст, а не ошибка разбора.
        assert!(parsed.craft_favorites.is_empty());
        assert!(parsed.action_bar.is_empty(), "M64: панель действий пуста");
        assert_eq!(
            parsed.hotkeys.action_attack, "space",
            "M64: атака на пробеле"
        );
        assert_eq!(parsed.hotkeys.action_power_strike, "alt+2");
    }

    /// M4-инцидент: пустой last_login вёл к мусорному ключу keyring и
    /// зависанию на диалоге доступа macOS — санитайзим при чтении.
    #[test]
    fn empty_last_login_is_sanitized_to_none() {
        let parsed: Config =
            toml::from_str("host = \"ws://127.0.0.1:24817/ws\"\nlang = \"ru\"\nlast_login = \"\"")
                .expect("разбор");
        assert_eq!(parsed.sanitize().last_login, None, "пустой логин → None");
    }

    /// M9: расширенный конфиг переживает round-trip со старыми файлами
    /// M19 (§15): домен discovery — опциональное поле: старые конфиги
    /// без него разбираются (None = прямой режим), с ним — тоже.
    #[test]
    fn domain_is_optional_and_round_trips() {
        let old: Config = toml::from_str("host = \"ws://127.0.0.1:24817/ws\"\nlang = \"ru\"")
            .expect("разбор без domain");
        assert_eq!(old.domain, None, "старый конфиг — прямой режим");

        let with: Config = toml::from_str(
            "host = \"ws://127.0.0.1:24817/ws\"\nlang = \"ru\"\ndomain = \"game.example.com\"",
        )
        .expect("разбор с domain");
        assert_eq!(with.domain.as_deref(), Some("game.example.com"));

        // round-trip: сериализация не теряет домен.
        let text = toml::to_string(&with).expect("сериализация");
        let back: Config = toml::from_str(&text).expect("разбор обратно");
        assert_eq!(back.domain, with.domain);
    }

    /// Старые файлы конфига (новые поля — serde defaults).
    #[test]
    fn extended_config_defaults_from_old_file() {
        let old: Config =
            toml::from_str("host = \"ws://127.0.0.1:24817/ws\"\nlang = \"ru\"").expect("разбор");
        let cfg = old.sanitize();
        assert_eq!(cfg.theme, "dark");
        assert_eq!(cfg.font_scale, 1.0);
        assert!(cfg.notify, "D7: уведомления по умолчанию включены");
        assert_eq!(cfg.chat_limit, 5_000);
        assert_eq!(cfg.sheet_tab, "skills");
        assert!(!cfg.party_collapsed);
        assert_eq!(cfg.hotkeys.cycle_target, "tab");
        // M64: боевые хоткеи в старом конфиге берут новые дефолты —
        // атака на пробеле, активки на alt+цифрах (1–5 у панели).
        assert_eq!(cfg.hotkeys.action_attack, "space");
        assert_eq!(cfg.hotkeys.action_power_strike, "alt+2");
        assert_eq!(cfg.hotkeys.action_cleave, "alt+3");
        assert_eq!(cfg.hotkeys.action_flee, "alt+4");
        assert_eq!(cfg.hotkeys.action_rune, "alt+5");
        assert_eq!(cfg.hotkeys.action_consumable, "alt+6");
        // M15/F25: окно персонажа — дефолт в старом конфиге.
        assert_eq!(cfg.hotkeys.open_character, "c");
        // M16/F29b: окно рюкзака и его вкладка — дефолты старого файла.
        assert_eq!(cfg.hotkeys.open_backpack, "i");
        // M18/F36: окно квестов — дефолт старого файла.
        assert_eq!(cfg.hotkeys.open_quests, "j");
        assert_eq!(cfg.hotkeys.open_professions, "p", "окно профессий (M21)");
        // M26: окно карты мира.
        assert_eq!(cfg.hotkeys.open_map, "m", "окно карты (M26)");
        assert_eq!(cfg.backpack_tab, "all");
        // M28: в старом конфиге сумки показываются все (поведение по умолчанию).
        assert!(cfg.backpack_show_all_bags);
        // M16/F29j: «запомнить пароль» в старом конфиге выключено.
        assert!(!cfg.remember_password);
        // M14/F8: шрифты чата/лога в старом конфиге — дефолт 12 px.
        assert_eq!(cfg.chat_font_px, 12.0);
        assert_eq!(cfg.log_font_px, 12.0);
        // M39: высота журнала в старом конфиге — дефолт 96 px.
        assert_eq!(cfg.log_height_px, 96.0);
        // M14/F13: цвета/жирность строк боя в старом конфиге — дефолты.
        assert_eq!(cfg.log_damage_color, "#e06c75");
        assert_eq!(cfg.log_attack_color, "#61afef");
        assert!(cfg.log_damage_bold);
    }

    /// M14/F13: hex-цвета принимаются в 4 формах, битые — нет.
    #[test]
    fn hex_color_forms() {
        assert!(is_hex_color("#e06c75"));
        assert!(is_hex_color("e06c75"), "без решётки");
        assert!(is_hex_color("#f0c"), "короткая форма");
        assert!(is_hex_color("#f0ca"));
        assert!(is_hex_color("  #aabbcc  "), "пробелы по краям");
        assert!(!is_hex_color("#e06c7"), "5 цифр");
        assert!(!is_hex_color("#xyzxyz"), "не hex");
        assert!(!is_hex_color(""), "пусто");
        assert!(!is_hex_color("#e06c75zz"));
    }

    /// M14/F13: sanitize откатывает битые цвета на дефолт, валидные —
    /// не трогает (запись ColorPicker'ом проходит без изменений).
    #[test]
    fn sanitize_repairs_log_colors() {
        let bad = Config {
            log_damage_color: "pink".into(),
            log_attack_color: "12".into(),
            ..Config::default()
        }
        .sanitize();
        assert_eq!(bad.log_damage_color, "#e06c75");
        assert_eq!(bad.log_attack_color, "#61afef");

        let ok = Config {
            log_damage_color: "#00ff00".into(),
            log_attack_color: "abc".into(),
            ..Config::default()
        }
        .sanitize();
        assert_eq!(ok.log_damage_color, "#00ff00");
        assert_eq!(ok.log_attack_color, "abc");
    }

    /// M14/F8: sanitize клампит шрифты чата и лога в 10…20 px.
    #[test]
    fn sanitize_clamps_chat_and_log_font_px() {
        let def = Config::default();
        assert_eq!(def.chat_font_px, 12.0, "дефолт 12");
        assert_eq!(def.log_font_px, 12.0, "дефолт 12");
        assert_eq!(def.log_height_px, 96.0, "высота журнала — 96 px");

        let out_of_range = Config {
            chat_font_px: 1.0,
            log_font_px: 99.0,
            log_height_px: 1.0,
            ..Config::default()
        }
        .sanitize();
        assert_eq!(out_of_range.chat_font_px, 10.0, "пол 10 px");
        assert_eq!(out_of_range.log_font_px, 20.0, "потолок 20 px");
        assert_eq!(out_of_range.log_height_px, 60.0, "пол высоты 60 px");

        let in_range = Config {
            chat_font_px: 15.0,
            log_font_px: 17.0,
            log_height_px: 140.0,
            ..Config::default()
        }
        .sanitize();
        assert_eq!(in_range.chat_font_px, 15.0, "в диапазоне не трогаем");
        assert_eq!(in_range.log_font_px, 17.0, "в диапазоне не трогаем");
        assert_eq!(in_range.log_height_px, 140.0, "высота в диапазоне");
    }

    /// M9: sanitize чинит выходящие за пределы значения.
    #[test]
    fn sanitize_clamps_ranges() {
        let cfg: Config = toml::from_str::<Config>(
            "host = \"wss://x\"\nlang = \"ru\"\nfont_scale = 9.0\nchat_limit = 1\ntheme = \"rainbow\"",
        )
        .expect("разбор")
        .sanitize();
        assert_eq!(cfg.font_scale, 1.4, "потолок масштаба");
        assert_eq!(cfg.chat_limit, 5_000, "лимит вне диапазона → дефолт");
        assert_eq!(cfg.theme, "dark", "неизвестная тема → dark");
    }

    /// НФР безопасность: в release внешний ws:// запрещён, localhost и wss — ок.
    #[test]
    fn host_guard_blocks_external_ws_in_release() {
        assert!(host_allowed("wss://game.example/ws", true));
        assert!(
            host_allowed("ws://127.0.0.1:24817/ws", true),
            "localhost — dev-мок"
        );
        assert!(host_allowed("ws://localhost:24817/ws", true));
        assert!(
            !host_allowed("ws://evil.example/ws", true),
            "внешний ws:// запрещён"
        );
        // Dev-сборка — без ограничений (ФР-19).
        assert!(host_allowed("ws://evil.example/ws", false));
    }

    #[test]
    fn host_allowed_parses_authority_not_substring() {
        // R2: substring-проверка пропускала такие адреса.
        assert!(!host_allowed("ws://localhost.evil.com/ws", true));
        assert!(!host_allowed("ws://127.0.0.1.evil.com", true));
        assert!(!host_allowed("ws://fake-localhost:8080", true));
        // Регистр, порт, путь, userinfo, IPv6.
        assert!(host_allowed("ws://LOCALHOST:8080/ws", true));
        assert!(host_allowed("ws://user@127.0.0.1:24817/ws", true));
        assert!(host_allowed("ws://[::1]:8080/ws", true));
        assert!(!host_allowed("ws://[fe80::1]:8080/ws", true));
        // wss:// не ограничивается.
        assert!(host_allowed(
            "wsS://evil.example/ws".to_lowercase().as_str(),
            true
        ));
    }

    /// M64: привязки панели действий — только известные ряды, ячейки,
    /// виды; дубли ячеек отбрасываются.
    #[test]
    fn action_bar_bindings_are_sanitized() {
        let cfg = Config {
            action_bar: vec![
                ActionBinding {
                    bar: 0,
                    slot: 2,
                    kind: "spell".into(),
                    id: "staff:0".into(),
                },
                ActionBinding {
                    bar: 0,
                    slot: 2,
                    kind: "item".into(),
                    id: "potion_heal".into(),
                },
                ActionBinding {
                    bar: 5,
                    slot: 0,
                    kind: "item".into(),
                    id: "x".into(),
                },
                ActionBinding {
                    bar: 1,
                    slot: 0,
                    kind: "junk".into(),
                    id: "y".into(),
                },
            ],
            ..Config::default()
        };
        let clean = cfg.sanitize();
        assert_eq!(
            clean.action_bar.len(),
            1,
            "остаётся первая валидная привязка"
        );
        assert_eq!(clean.action_bar[0].kind, "spell");
    }

    #[test]
    fn sanitize_for_resets_blocked_host() {
        let evil = Config {
            host: "ws://evil.example/ws".into(),
            ..Config::default()
        };
        assert_eq!(evil.clone().sanitize_for(true).host, DEFAULT_HOST);
        assert_eq!(
            evil.sanitize_for(false).host,
            "ws://evil.example/ws",
            "dev-сборка не ограничивает (ФР-19)"
        );
        let ok = Config {
            host: "ws://localhost:24817/ws".into(),
            ..Config::default()
        };
        assert_eq!(ok.sanitize_for(true).host, "ws://localhost:24817/ws");
    }

    /// M106: вид HP противников по умолчанию — цифры и шкала; битое
    /// значение из config.toml нормализуется в дефолт, показ включён.
    #[test]
    fn enemy_hp_display_defaults_and_sanitizes() {
        let def = Config::default();
        assert_eq!(def.enemy_hp_display, ENEMY_HP_NUMBERS_BAR);
        assert!(def.enemy_hp_visible, "по умолчанию HP видно");
        assert!(def.target_hp_visible, "по умолчанию HP цели видно");
        assert_eq!(def.damage_float_place, DAMAGE_FLOAT_TARGET);
        assert_eq!(damage_float_place("list"), DAMAGE_FLOAT_LIST);
        assert_eq!(damage_float_place("what"), DAMAGE_FLOAT_TARGET);
        assert_eq!(enemy_hp_mode("percents"), EnemyHpMode::Percents);
        assert_eq!(enemy_hp_mode("unknown"), EnemyHpMode::NumbersBar);

        let cfg = Config {
            enemy_hp_display: "unknown".into(),
            ..Config::default()
        }
        .sanitize();
        assert_eq!(cfg.enemy_hp_display, ENEMY_HP_NUMBERS_BAR);
    }

    #[test]
    fn default_config_round_trip() {
        let cfg = Config::default();
        let text = toml::to_string_pretty(&cfg).expect("сериализация");
        let parsed: Config = toml::from_str(&text).expect("разбор");
        assert_eq!(cfg, parsed);
        assert_eq!(parsed.host, DEFAULT_HOST);
        assert_eq!(parsed.lang, "ru");
    }
}
