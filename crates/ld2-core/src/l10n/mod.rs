//! Локализация UI: таблицы `ru`/`en` с первого коммита (решение D8, ADR-003).
//!
//! Согласованность языков гарантируется компилятором: `t()` — полный `match`
//! по `Key` в каждом языковом модуле, пропуск ключа = ошибка сборки.
//! Игровые тексты (бойлог, описания локаций) приходят с сервера и не локализуются.

pub mod en;
pub mod ru;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn from_code(code: &str) -> Self {
        match code {
            "en" => Self::En,
            _ => Self::Ru,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Ru => Self::En,
            Self::En => Self::Ru,
        }
    }
}

/// Строковые ключи UI (M0-шелл + M2: аккаунт/персонажи).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    AppTitle,
    // M33: премиум-аккаунт в title bar (золотым) и формы слова «день».
    PremiumLabel,
    PremiumTooltip,
    PremiumDayOne,
    PremiumDayFew,
    PremiumDayMany,
    /// M34: аккаунт вытеснен повторным входом (тост на экране входа).
    SessionReplaced,
    Subtitle,
    Exit,
    Language,
    Host,
    // M2: вход (ФР-01)
    LoginTitle,
    FieldLogin,
    FieldPassword,
    BtnLogin,
    BtnLogout,
    StatusConnecting,
    StatusOnline,
    StatusReconnecting,
    StatusAuthExpired,
    StatusStopped,
    ErrFillFields,
    // M13: регистрация (D35)
    RegisterTitle,
    RegisterSubtitle,
    FieldEmail,
    FieldPassword2,
    BtnRegister,
    RegisterSending,
    ErrRegisterFill,
    ErrPasswordMismatch,
    ErrBadEmail,
    ErrRetryAfter,
    // M2: персонажи (ФР-02)
    CharactersTitle,
    CharactersEmpty,
    SlotsUsed,
    SlotsFull,
    BtnEnter,
    BtnCreate,
    BtnDelete,
    BtnSwitchChar,
    CreateTitle,
    FieldCharName,
    NameTooShort,
    ProfileLabel,
    ProfileWarrior,
    ProfileArcher,
    ProfileMage,
    ProfileHint,
    // M18/F34: пол при создании персонажа.
    GenderLabel,
    GenderMale,
    GenderFemale,
    DeleteTitle,
    DeleteConfirm,
    DeleteTypeNick,
    DeleteTimerLabel,
    DeleteIn,
    DeleteCancelBtn,
    DeleteGameHint,
    Loading,
    LocationLabel,
    HpLabel,
    MpLabel,
    XpPoolLabel,
    // M3: мир (ФР-03, ФР-17)
    ExitsLabel,
    PlayersLabel,
    MonstersLabel,
    NpcsLabel,
    CorpsesLabel,
    MapLabel,
    SettingsLogHeight,
    Examine,
    // M35: карточка осмотра чужого персонажа (ПКМ).
    InspectTitle,
    InspectLevel,
    InspectEquipment,
    InspectNoEquipment,
    InspectProfessions,
    InspectNoProfessions,
    InspectRank,
    // M36: предупреждение о бездействии (AFK).
    AfkWarning,
    AfkOffline,
    /// M18/F35: пункт контекстного меню NPC — открыть диалог.
    BtnTalk,
    Attack,
    // M64: нижняя панель действий.
    ActionBarSpells,
    ActionBarActions,
    ActionPotion1,
    ActionPotion2,
    ActionAssignTitle,
    ActionAssignEmpty,
    ActionAssignClear,
    ActionAssignSpells,
    ActionAssignItems,
    ActionAssignSkills,
    EntityDetailTitle,
    AltNavHint,
    LootLabel,
    NoExits,
    CorpsePlayerHint,
    // M4: лист/инвентарь/смерть (ФР-04, ФР-06, ФР-07)
    SheetSkills,
    SheetAttrs,
    // M17/F30d: основные характеристики (харизма убрана)
    AttrStr,
    AttrDex,
    AttrVit,
    AttrInt,
    // M30: духовность — макс. мана и реген (character-params.md §1.1)
    AttrSpir,
    // M31: тултипы-описания атрибутов (character-params.md §1)
    AttrStrTip,
    AttrDexTip,
    AttrVitTip,
    AttrIntTip,
    AttrSpirTip,
    /// M31: потолок ранга навыка по уровню персонажа (строка навыка).
    SkillLevelCap,
    SheetInventory,
    MaxLabel,
    EquipLabel,
    EmptySlot,
    MenuUse,
    MenuEquip,
    MenuUnequip,
    MenuDrop,
    MenuDesc,
    DeathTitle,
    DeathLost,
    DeathConfirm,
    ItemDescTitle,
    ReqLabel,
    // M5: hotbar/улучшение/инкрустация (ФР-09, ФР-10)
    HotbarLabel,
    NoCharge,
    NotEnoughMp,
    UpgradeTitle,
    UpgradeBtn,
    ChanceLabel,
    CostLabel,
    BtnSocketing,
    SocketingTitle,
    InsertRune,
    ExtractRune,
    NoRunes,
    // M6: бой и статусы (ФР-05, ФР-11)
    TargetLabel,
    BtnFlee,
    TabHint,
    PowerStrike,
    StatusesTab,
    CrimeJournal,
    ReloadJournal,
    TotalLabel,
    TakeLoot,
    LootPlayerWarn,
    NoStatuses,
    // M18/F58f: активные баффы рун в окне персонажа (ADR-012 §6)
    BuffsHeader,
    NoBuffs,
    // M18/F58f: заполненность рюкзака в статус-баре (новая фича)
    BackpackUsage,
    // M18: подсказка выбора в слот окна инкрустации (по типу слота)
    PickRune,
    PickGem,
    // M19: discovery подключения (§15): поле домена и ошибки резолва
    SettingsDomain,
    DiscUnreachable,
    DiscBadDoc,
    DiscContract,
    DiscMinClient,
    DiscInsecure,
    StatusResolveFailed,
    // M20: окно выбора количества (переиспользуемое)
    QtyLabel,
    // M20: execute-диалог — отправка ввода
    DialogSend,
    // M20/F20b+c: группы сущностей и действия ресурсов/земли
    ResourcesLabel,
    ObjectsLabel,
    GatherBtn,
    PickUpBtn,
    ContainersLabel,
    // M18/F58f: описание руны — шанс авто-приёма и эффекты вместо JSON
    RuneProcChance,
    EffectBleed,
    EffectStun,
    EffectRoot,
    /// M48: категории монстров (значок в карточке).
    MonsterHumanoid,
    MonsterAnimal,
    MonsterUndead,
    MonsterOrc,
    MonsterTroll,
    MonsterGoblin,
    MonsterDragon,
    MonsterOgre,
    /// M48: бонус урона по монстрам (`damage_vs`).
    DamageVs,
    /// M48: категория-«все монстры».
    MonsterAll,
    PerSecond,
    JournalEmpty,
    DurHm,
    DurMs,
    DurS,
    // M7: квесты и профессии (ФР-12, ФР-08)
    QuestsTab,
    ProfessionsTab,
    // Отдельное окно профессий (подобно квестам/рюкзаку)
    ProfessionsPrimary,
    ProfessionsSecondary,
    ProfessionsNone,
    ProfPrimaryLimit,
    ResetProf,
    ResetProfConfirm,
    HkOpenProfessions,
    /// M26: строка настроек хоткея окна карты.
    HkOpenMap,
    // M21: карточка профессии — шкалы и ранги
    ProfSlotFirst,
    ProfSlotSecond,
    ProfLevelLabel,
    ProfRankUpBtn,
    ProfRankUpHint,
    // M22: снятие шкур
    SkinBtn,
    GutBtn,
    /// M24: руна чужого класса — кнопка каста недоступна.
    RuneWrongClass,
    /// M25: монстр атакует вас (строка в списке).
    MobAttacksYou,
    /// M25: монстр атакует игрока — `{name}`.
    MobAttacks,
    /// M25: босс готовит навык — `{name}`.
    MobCasting,
    /// M63: заголовок таблицы лута в описании монстра.
    CreatureLoot,
    /// M63: «Лута нет» — пустая таблица.
    CreatureNoLoot,
    /// M63: заголовок раздела снятия шкуры.
    CreatureSkin,
    /// M63: «Нужен кожевник, уровень {level}».
    CreatureSkinLevel,
    /// M47: заголовок раздела сущностей соседних локаций.
    AfarLabel,
    InnerLabel,
    DialogHistory,
    ProfRank1,
    ProfRank2,
    ProfRank3,
    ProfRank4,
    ProfRank5,
    TrackerLabel,
    TrackBtn,
    TrackedBtn,
    RewardLabel,
    BtnAccept,
    BtnTurnIn,
    BtnAbandon,
    StateAvailable,
    StateActive,
    StateTurnIn,
    StateDone,
    /// R12: незнакомая фаза квеста (сервер новее клиента).
    StateUnknown,
    /// R-чат (заказчик 2026-11-20): сворачивание чата (кнопка в шапке).
    ChCollapse,
    /// R-чат (заказчик 2026-11-20): мат-фильтр исходящих (настройки).
    MuteFilterLabel,
    /// M28: рюкзак показывает содержимое всех надетых сумок.
    SettingsShowAllBags,
    /// M50 (заказчик): журнал мира первой вкладкой блока чата.
    SettingsJournalInChat,
    /// M50: вкладка «Журнал» в блоке чата (мир-лог).
    WorldLogTab,
    /// M49: «Вдали» — группы свёрнуты по умолчанию (настройки).
    SettingsAfarCollapsed,
    /// M49: «Вдали» — только живые объекты (настройки).
    SettingsAfarLiving,
    /// M49: «Вдали» — показывать NPC (настройки).
    SettingsAfarNpcs,
    /// M49: взять цель «вдали» можно только с дальнобойным оружием.
    AfarNeedRanged,
    /// R-чат (заказчик 2026-11-20): канал группы без группы.
    ChNeedParty,
    /// M40/F40a: рейд-канал недоступен без рейда.
    ChNeedRaid,
    /// R-чат (заказчик 2026-11-20): канал гильдии без гильдии.
    ChNeedGuild,
    /// R-контент: эффект «горение» (burn) — метка в описании руны.
    EffectBurn,
    /// R-контент: «за тик» (burn с периодом из контента).
    PerTick,
    /// R-контент: метки статов руны (описание).
    StatCost,
    StatClass,
    /// R-UI (заказчик 2026-11-20): статус-бар логина/выбора — автор
    /// и версия клиента в центре.
    StatusBarAuthor,
    /// R-dnd (заказчик 2026-11-21): подтверждение выброса.
    DropConfirmTitle,
    DropConfirmHint,
    /// R-dnd: кнопка «Все» (весь стак на выброс).
    QtyAll,
    /// R-контент: руны-семейства (Искра/Око/Ярость) — названия.
    SpellFlameWord,
    SpellHawksEye,
    SpellWolvesRage,
    /// R-контент (заказчик): у воина/лучника это приём, не заклинание.
    SpellTechnique,
    RecipesLabel,
    BtnCraft,
    LearnLabel,
    NoRecipes,
    NoQuests,
    MissingIngredients,
    RankFmt,
    ProfBlacksmith,
    ProfAlchemist,
    ProfScribe,
    ProfWoodcarver,
    ProfTailor,
    ProfCook,
    ProfHerbalist,
    ProfMining,
    ProfWoodcutting,
    ProfSkinning,
    ProfLeatherworking,
    ProfFishing,
    ProfMedic,
    ProfJeweler,
    // M8: чат (ФР-13)
    ChLabel,
    ChSend,
    ChReply,
    ChFilter,
    ChEmpty,
    ChUnknownCmd,
    ChSystem,
    ChLocation,
    ChGlobal,
    ChParty,
    /// M40/F40a: вкладка рейд-чата.
    ChRaid,
    ChGuild,
    ChWhisper,
    // M8: группа, сделка, гильдия (ФР-14…16)
    PartyLabel,
    /// M40/F40a: кнопки превращения группы в рейд и обратно.
    PartyConvertRaidBtn,
    PartyConvertPartyBtn,
    /// M43: станция без изученной профессии/инструмента.
    StationNoProfession,
    StationNoTool,
    /// M43: окно крафта.
    CraftRank,
    CraftMaterials,
    CraftStation,
    CraftTool,
    CraftNoTool,
    CraftChance,
    /// M43e: шанс успеха крафта (может провалиться, как добыча).
    CraftSuccessChance,
    CraftDestroy,
    CraftNoMaterials,
    /// M43e: точная причина, почему крафт недоступен.
    CraftNeedRank,
    CraftNeedLevel,
    CraftLevel,
    CraftLevelShort,
    CraftWrongStation,
    CraftNeedTool,
    CraftMissingItem,
    CraftCreate,
    CraftCreateAll,
    CraftTime,
    CraftXp,
    CraftSelectHint,
    /// M43e: поиск и фильтр рецептов в окне станции.
    CraftSearch,
    CraftOnlyAvailable,
    /// M54 (заказчик): фильтр «Избранное», счётчик по материалам и
    /// переключатель избранного рецепта.
    CraftFavoritesOnly,
    CraftCanMake,
    CraftFavAdd,
    CraftFavRemove,
    CraftProgressLabel,
    CraftClearQueue,
    /// M57: предупреждение при закрытии окна профессии во время крафта.
    StationCloseTitle,
    StationCloseHint,
    CraftAbortQueue,
    CraftCritLog,
    CraftQueueClearedLog,
    CraftInterruptedLog,
    PartyCreateBtn,
    PartyInviteBtn,
    PartyKickBtn,
    PartyLeaveBtn,
    PartyLeader,
    PartyInviteFrom,
    PartyAcceptBtn,
    PartyDeclineBtn,
    PartyEmpty,
    TradeLabel,
    TradeYou,
    TradeThem,
    TradeGold,
    TradeSetGold,
    TradePropose,
    TradeAccept,
    TradeCancel,
    TradeAddItem,
    TradeValue,
    TradeWarn,
    TradeBtn,
    GuildTab,
    GuildNone,
    GuildCreateLbl,
    GuildCreateBtn,
    GuildJoinBtn,
    GuildLeaveBtn,
    GuildInviteBtn,
    GuildKickBtn,
    GuildRankLbl,
    GuildMembers,
    GuildBrowseLbl,
    GuildLogLbl,
    // M9: настройки (ФР-19)
    SettingsTitle,
    SettingsTheme,
    ThemeDark,
    ThemeLight,
    SettingsFont,
    SettingsChatLimit,
    SettingsNotify,
    SettingsHost,
    SettingsApply,
    SettingsWsWarn,
    SettingsWsDenied,
    SettingsHotkeys,
    HkNavUp,
    HkNavDown,
    HkNavLeft,
    HkNavRight,
    HkCycleTarget,
    HkPress,
    SettingsBtn,
    /// M26: тултип кнопки «Карта» в шапке.
    MapBtn,
    UpdateBadge,
    On,
    Off,
    BtnClose,
    /// M18/F54: «назад» в шапке окна заточки (список предметов).
    BtnBack,
    /// M18/F54: тип предмета «камень усиления».
    ItemTypeStone,
    /// M18/F54: качество камня усиления (`stats.quality`, % пункты).
    StatQuality,
    /// M18/F54: в списке нет предметов, доступных для заточки.
    SharpenNoItems,
    /// M18/F55: в списке нет выбранного камня (последний потрачен).
    SharpenNoStone,
    /// M18/F55: итог заточки на экране — успех (`{s}` = новый уровень).
    SharpenResultOk,
    /// M18/F55: итог заточки — провал, уровень не изменился.
    SharpenResultFail,
    /// M18/F55: итог заточки — провал, предмет разрушен.
    SharpenResultBroken,
    NotifyDeath,
    NotifyPartyInvite,
    NotifyGuildInvite,
    NotifyTradeOpen,
    NotifyWhisper,
    NotifyUpgrade,
    // M14 F1: шапка окна (бейджи локации)
    BadgePvp,
    BadgeSafe,
    // M14 F16: диалог таймера выхода
    ExitCountdown,
    ExitNowBtn,
    CancelBtn,
    // M14 F17: карточка навыка (иконка ⓘ)
    SkillInfoBtn,
    // M14 F21: предупреждения экрана входа (Caps/раскладка)
    WarnCaps,
    WarnRuLayout,
    // M14 F19: роли и модерация чата
    RolePlayer,
    RoleAdmin,
    RoleModerator,
    SystemChatLocked,
    ChDelete,
    // M14 F4: панель действий и хоткеи
    HkCleave,
    HkRune,
    // ── M15/F25: окно персонажа ──
    /// Заголовок кнопки/окна «Персонаж».
    BtnCharacter,
    /// Вкладка «Параметры» окна персонажа.
    SheetParams,
    /// Вкладка «Репутация» окна персонажа.
    SheetReputation,
    /// Строка хоткея «окно персонажа» в настройках.
    HkOpenCharacter,
    /// «Уровень {n}» — шкала опыта (tf).
    CharLevel,
    /// «Всего опыта» под шкалой.
    CharXpTotal,
    /// «Очки опыта» — свободный пул (D3/D4).
    CharXpPool,
    /// Заглушка вкладки, которую ещё не сделали (F26/F27).
    CharComingSoon,
    // ── M15/F26: вкладка «Параметры» (16 строк) ──
    ParAccuracy,
    ParDamage,
    ParCritChance,
    ParCritDamage,
    ParArmor,
    ParDodge,
    ParParry,
    ParParryChance,
    ParBlock,
    ParBlockChance,
    ParMagicDefense,
    ParMagicDodge,
    ParMagicResist,
    ParMagicDispel,
    ParMagicCritDamage,
    ParMagicCritChance,
    // M32: тултипы-описания производных параметров (формулы §4).
    ParAccuracyTip,
    ParDamageTip,
    ParCritChanceTip,
    ParCritDamageTip,
    ParArmorTip,
    ParDodgeTip,
    ParParryTip,
    ParParryChanceTip,
    ParBlockTip,
    ParBlockChanceTip,
    ParMagicDefenseTip,
    ParMagicDodgeTip,
    ParMagicResistTip,
    ParMagicDispelTip,
    ParMagicCritDamageTip,
    ParMagicCritChanceTip,
    // ── M15/F28: группы навыков (skills.md §3) ──
    SkillGroupWeapon,
    SkillGroupDefense,
    SkillGroupMagic,
    SkillGroupStealth,
    SkillGroupPractice,
    SkillGroupSocial,
    HkConsumable,
    HotbarNoTarget,
    HotbarCooldown,
    HotbarCdShort,
    // M14 F3: инвентарь/скроллы
    InventoryEmpty,
    // M14 F8: настройки шрифтов чата/лога
    SettingsChatFont,
    SettingsLogFont,
    // M14 F9: вкладка настроек
    SettingsGeneral,
    // M14 F11: вкладка «Подключение»
    SettingsConnection,
    SettingsChangeHost,
    // M14 F13: стиль строк боя в журнале
    SettingsLogDamageColor,
    SettingsLogAttackColor,
    SettingsDamageBold,
    // M14 F14: вкладка «Шрифты»
    SettingsFonts,
    // M16/F29g: вкладка «Все предметы» рюкзака (первая)
    BpTabAll,
    // M16/F29f: вкладка «Броня» рюкзака
    BpTabArmor,
    // M16/F29j: чекбокс «Запомнить пароль» на экране входа
    RememberPassword,
    // M16/F29e: переводы характеристик, редкостей, слотов и типов
    StatDamage,
    StatHeal,
    StatArmor,
    StatMagic,
    StatSpell,
    StatSchool,
    StatCharges,
    StatMax,
    SchoolFire,
    SchoolFrost,
    SchoolStorm,
    RarityCommon,
    RarityUncommon,
    RarityRare,
    RarityEpic,
    RarityLegendary,
    SlotHead,
    SlotBody,
    SlotMainHand,
    SlotStaff,
    SlotFeet,
    // M17/F30b: новые слоты и блокировка левой руки
    SlotShoulders,
    SlotBracers,
    SlotGloves,
    SlotLegs,
    SlotCloak,
    SlotRing1,
    SlotRing2,
    SlotAmulet,
    SlotOffHand,
    SlotArtifact1,
    SlotArtifact2,
    SlotBlocked,
    ItemTypeWeapon,
    ItemTypeStaff,
    ItemTypeWand,
    ItemTypePotion,
    ItemTypeRune,
    ItemTypeScroll,
    ItemTypeArmor,
    ItemTypeMoney,
    ItemTypeHerb,
    ItemTypeWoodOak,
    ItemTypeParchment,
    ItemTypeInk,
    ItemTypeFlask,
    ItemTypeChisel,
    ItemTypeQuill,
    // M17/F30b: новые типы предметов
    ItemTypeShield,
    ItemTypeArtifact,
    // M17/F30c: самоцветы и их статы
    ItemTypeGem,
    ItemTypeOre,
    ItemTypeRawGem,
    /// M48: шерсть, ткань, бинты и игла портного.
    ItemTypeWool,
    ItemTypeCloth,
    ItemTypeBandage,
    ItemTypeNeedle,
    BpTabGem,
    StatAttr,
    StatValue,
    // M16/F29d: группа «Атака» вкладки «Параметры»
    ParGroupAttack,
    // M16/F29b: окно рюкзака и его хоткей
    BackpackTitle,
    BpTabWeapon,
    BpTabPotion,
    BpTabMagic,
    BpTabMaterial,
    BpTabTool,
    /// M28/B1: вкладка сумок-контейнеров.
    BpTabBag,
    /// M28/B4: раздел «Рюкзак» и подпись пустого слота сумки.
    BpBackpackSection,
    BpBagSlot,
    /// M28: какие типы предметов принимает сумка.
    BpBagAccepts,
    /// M28: подписи типов для ограничений сумок.
    BagTypeAmmo,
    BagTypeHerb,
    BagTypeGem,
    /// M28/B8: спец-слоты под сумки и их подписи.
    BpBagSlotReagent,
    BpBagSlotQuiver,
    BpBagSlotKeyring,
    BpBagEmptySlot,
    /// M28/B8: пустой слот с названием роли/номера (тултип статус-бара).
    BpBagEmptyNamed,
    BpBagTip,
    BagTypeKey,
    BpTabOther,
    // M17/F30b: вкладка артефактов рюкзака
    BpTabArtifact,
    // M17/F30f: названия заклинаний (лог боя, статы предметов)
    SpellFireDart,
    SpellFrostBolt,
    SpellStormBolt,
    // M18/F58d: руны воина/лучника (ADR-012 §5).
    SpellPrecision,
    SpellFury,
    SpellFortitude,
    SpellHemorrhage,
    SpellConcussion,
    SpellEntangle,
    // M17/F30e: название ресурса класса (полоса слева)
    RageLabel,
    EnergyLabel,
    // M17/F30a: инкрустация руны из контекстного меню + каст-бар
    MenuInscribe,
    InscribePick,
    InscribeCasting,
    InscribeNoWeapons,
    BpCurrencies,
    HkOpenBackpack,
    // M18/F36: окно квестов (кнопка/хоткей, вкладки, статус-бар).
    HkOpenQuests,
    QuestsTabCurrent,
    QuestsTabDone,
    QuestsStatusCurrent,
    QuestsStatusDone,
    QuestsPick,
    // M18/F37: реплики персонажа в транскрипте диалога.
    DialogYou,
    // M18/F38: кнопка «Обучение» в статус-баре диалога (тренер).
    BtnTraining,
    // M18/F39: магазин NPC.
    BtnShop,
    BtnBuy,
    /// M69: продажа предмета торговцу.
    BtnSell,
    ShopBack,
    ShopOwned,
    /// M69: в режиме продажи нечего предложить.
    ShopSellEmpty,
    ShopEmpty,
    // M18/F41: надпись над вкладками магазина — вкладка это валюта.
    ShopCurrency,
    // M70: вкладки магазина, корзина и таймер склада.
    ShopTabGoods,
    ShopTabSell,
    /// M70b: третья вкладка магазина — выкуп проданного.
    ShopTabBuyback,
    /// M70c: товар распродан — клик заблокирован.
    ShopSoldOut,
    ShopBuybackEmpty,
    BtnBuyback,
    ShopRestockIn,
    ShopCartTitle,
    ShopCartEmpty,
    ShopBuyAll,
    CartAdd,
    // M18/F47: бонусы предмета в карточке (ADR-010).
    ItemBonuses,
    /// M39: персональный предмет (нельзя передавать).
    ItemPersonal,
    /// M69: ник владельца персонального предмета (`{name}`).
    ItemOwner,
    /// M69: строки истории изготовления (`{name}` мастер, `{date}`).
    ItemCraftAnvil,
    ItemCraftSmelter,
    ItemCraftOther,
    // M18/F44: обучение навыков в диалоге тренера (ADR-009).
    BtnTrain,
    SkillReady,
    TrainingPoints,
    TrainingGold,
    /// M43e: рецепты у тренера и статус изучения.
    TrainerRecipesTitle,
    LearnedLabel,
    RecipeLearnedLog,
    ScrollCasting,
    /// M43e: прогресс заказа-ремонта в диалоге.
    OrderProgressLabel,
    // M23: окно подятия предмета (лут трупа + рюкзак)
    PickupTitle,
    PickupEmpty,
    /// Кнопка «Взять всё» в статус-баре окна подятия.
    TakeAllBtn,
    /// Счётчик предметов в статус-баре окна подятия (`{n}`).
    PickupCount,
    // M24: админ-панель предметов
    AdminPanelTitle,
    AdminItemsSheet,
    AdminGodMode,
    AdminSearch,
    AdminInvSearch,
    AdminNothing,
    /// Чип «Все» в фильтре раритета (M24).
    RarityAll,
    AdminPlayerName,
    AdminTargetGo,
    /// Кнопка «Удалить все» (очистка цели) в админ-окне.
    AdminClearAll,
}
/// M48: ключ локализации категории монстра (`None` — неизвестная категория).
pub fn monster_category_key(category: &str) -> Option<Key> {
    use ld2_protocol::types::{
        MONSTER_ANIMAL, MONSTER_DRAGON, MONSTER_GOBLIN, MONSTER_HUMANOID, MONSTER_OGRE,
        MONSTER_ORC, MONSTER_TROLL, MONSTER_UNDEAD,
    };
    Some(match category {
        MONSTER_HUMANOID => Key::MonsterHumanoid,
        MONSTER_ANIMAL => Key::MonsterAnimal,
        MONSTER_UNDEAD => Key::MonsterUndead,
        MONSTER_ORC => Key::MonsterOrc,
        MONSTER_TROLL => Key::MonsterTroll,
        MONSTER_GOBLIN => Key::MonsterGoblin,
        MONSTER_DRAGON => Key::MonsterDragon,
        MONSTER_OGRE => Key::MonsterOgre,
        _ => return None,
    })
}

pub fn t(lang: Lang, key: Key) -> &'static str {
    match lang {
        Lang::Ru => ru::t(key),
        Lang::En => en::t(key),
    }
}

/// Строка с подстановкой плейсхолдеров `{name}`:
/// `tf(lang, Key::SlotsUsed, &[("used", "2"), ("limit", "8")])`.
/// Форматирование длительности (ФР-11/НФР): «{h}ч{m}м» / «{m}м{s}с» / «{s}с».
pub fn format_duration(lang: crate::l10n::Lang, secs: i64) -> String {
    use crate::l10n::{tf, Key};
    let secs = secs.max(0);
    let (h, m, s) = (
        secs / crate::domain::SECONDS_PER_HOUR,
        (secs % crate::domain::SECONDS_PER_HOUR) / crate::domain::SECONDS_PER_MINUTE,
        secs % crate::domain::SECONDS_PER_MINUTE,
    );
    if h > 0 {
        tf(
            lang,
            Key::DurHm,
            &[("h", &h.to_string()), ("m", &m.to_string())],
        )
    } else if m > 0 {
        tf(
            lang,
            Key::DurMs,
            &[("m", &m.to_string()), ("s", &s.to_string())],
        )
    } else {
        tf(lang, Key::DurS, &[("s", &s.to_string())])
    }
}

/// Округление вверх — для обратных отсчётов статусов.
pub fn format_duration_ceil(lang: crate::l10n::Lang, secs: i64) -> String {
    use crate::l10n::{tf, Key};
    if secs <= 0 {
        return tf(lang, Key::DurS, &[("s", "0")]);
    }
    let mins = (secs + crate::domain::SECONDS_PER_MINUTE - 1) / crate::domain::SECONDS_PER_MINUTE;
    if mins >= crate::domain::SECONDS_PER_MINUTE {
        tf(
            lang,
            Key::DurHm,
            &[
                ("h", &(mins / crate::domain::SECONDS_PER_MINUTE).to_string()),
                ("m", &(mins % crate::domain::SECONDS_PER_MINUTE).to_string()),
            ],
        )
    } else {
        tf(lang, Key::DurMs, &[("m", &mins.to_string()), ("s", "0")])
    }
}

/// Локализованное тело OS-уведомления (D7) — используется обоими клиентами.
pub fn notify_body(lang: Lang, kind: crate::store::NotifyKind) -> String {
    use crate::store::NotifyKind::*;
    let key = match kind {
        Death => Key::NotifyDeath,
        PartyInvite => Key::NotifyPartyInvite,
        GuildInvite => Key::NotifyGuildInvite,
        TradeOpen => Key::NotifyTradeOpen,
        Whisper => Key::NotifyWhisper,
        Upgrade => Key::NotifyUpgrade,
    };
    t(lang, key).to_string()
}

pub fn tf(lang: Lang, key: Key, subs: &[(&str, &str)]) -> String {
    let mut s = t(lang, key).to_string();
    for (name, value) in subs {
        // M14/F17: имя принимается и как `s`, и как `{s}`; шаблон хранит `{s}`
        // (раньше `{{s}}` не срабатывал — баг таймера).
        let name = name.trim_matches(|c| c == '{' || c == '}');
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KEYS: &[Key] = &[
        Key::AppTitle,
        Key::PremiumLabel,
        Key::PremiumTooltip,
        Key::PremiumDayOne,
        Key::PremiumDayFew,
        Key::PremiumDayMany,
        Key::SessionReplaced,
        Key::Subtitle,
        Key::Exit,
        Key::Language,
        Key::Host,
        Key::LoginTitle,
        Key::FieldLogin,
        Key::FieldPassword,
        Key::BtnLogin,
        Key::BtnLogout,
        Key::StatusConnecting,
        Key::StatusOnline,
        Key::StatusReconnecting,
        Key::StatusAuthExpired,
        Key::StatusStopped,
        Key::ErrFillFields,
        Key::RegisterTitle,
        Key::RegisterSubtitle,
        Key::FieldEmail,
        Key::FieldPassword2,
        Key::BtnRegister,
        Key::RegisterSending,
        Key::ErrRegisterFill,
        Key::ErrPasswordMismatch,
        Key::ErrBadEmail,
        Key::ErrRetryAfter,
        Key::CharactersTitle,
        Key::CharactersEmpty,
        Key::SlotsUsed,
        Key::SlotsFull,
        Key::BtnEnter,
        Key::BtnCreate,
        Key::BtnDelete,
        Key::BtnSwitchChar,
        Key::CreateTitle,
        Key::FieldCharName,
        Key::NameTooShort,
        Key::ProfileLabel,
        Key::ProfileWarrior,
        Key::ProfileArcher,
        Key::ProfileMage,
        Key::ProfileHint,
        Key::GenderLabel,
        Key::GenderMale,
        Key::GenderFemale,
        Key::DeleteTitle,
        Key::DeleteConfirm,
        Key::DeleteTypeNick,
        Key::DeleteTimerLabel,
        Key::DeleteIn,
        Key::DeleteCancelBtn,
        Key::DeleteGameHint,
        Key::Loading,
        Key::LocationLabel,
        Key::HpLabel,
        Key::MpLabel,
        Key::XpPoolLabel,
        Key::ExitsLabel,
        Key::PlayersLabel,
        Key::MonstersLabel,
        Key::NpcsLabel,
        Key::CorpsesLabel,
        Key::MapLabel,
        Key::SettingsLogHeight,
        Key::Examine,
        Key::InspectTitle,
        Key::InspectLevel,
        Key::InspectEquipment,
        Key::InspectNoEquipment,
        Key::InspectProfessions,
        Key::InspectNoProfessions,
        Key::InspectRank,
        Key::AfkWarning,
        Key::AfkOffline,
        Key::BtnTalk,
        Key::Attack,
        Key::ActionBarSpells,
        Key::ActionBarActions,
        Key::ActionPotion1,
        Key::ActionPotion2,
        Key::ActionAssignTitle,
        Key::ActionAssignEmpty,
        Key::ActionAssignClear,
        Key::ActionAssignSpells,
        Key::ActionAssignItems,
        Key::ActionAssignSkills,
        Key::EntityDetailTitle,
        Key::AltNavHint,
        Key::LootLabel,
        Key::NoExits,
        Key::CorpsePlayerHint,
        Key::SheetSkills,
        Key::SheetAttrs,
        // M17/F30d: основные характеристики (харизма убрана)
        Key::AttrStr,
        Key::AttrDex,
        Key::AttrVit,
        Key::AttrInt,
        Key::AttrSpir,
        Key::AttrStrTip,
        Key::AttrDexTip,
        Key::AttrVitTip,
        Key::AttrIntTip,
        Key::AttrSpirTip,
        Key::SkillLevelCap,
        Key::SheetInventory,
        Key::MaxLabel,
        Key::EquipLabel,
        Key::EmptySlot,
        Key::MenuUse,
        Key::MenuEquip,
        Key::MenuUnequip,
        Key::MenuDrop,
        Key::MenuDesc,
        Key::DeathTitle,
        Key::DeathLost,
        Key::DeathConfirm,
        Key::ItemDescTitle,
        Key::ReqLabel,
        Key::HotbarLabel,
        Key::NoCharge,
        Key::NotEnoughMp,
        Key::UpgradeTitle,
        Key::UpgradeBtn,
        Key::ChanceLabel,
        Key::CostLabel,
        Key::BtnSocketing,
        Key::SocketingTitle,
        Key::InsertRune,
        Key::ExtractRune,
        Key::NoRunes,
        Key::TargetLabel,
        Key::BtnFlee,
        Key::TabHint,
        Key::PowerStrike,
        Key::StatusesTab,
        Key::CrimeJournal,
        Key::ReloadJournal,
        Key::TotalLabel,
        Key::TakeLoot,
        Key::LootPlayerWarn,
        Key::NoStatuses,
        Key::BuffsHeader,
        Key::NoBuffs,
        Key::BackpackUsage,
        Key::PickRune,
        Key::PickGem,
        Key::SettingsDomain,
        Key::DiscUnreachable,
        Key::DiscBadDoc,
        Key::DiscContract,
        Key::DiscMinClient,
        Key::DiscInsecure,
        Key::StatusResolveFailed,
        Key::QtyLabel,
        Key::DialogSend,
        Key::ResourcesLabel,
        Key::ObjectsLabel,
        Key::GatherBtn,
        Key::PickUpBtn,
        Key::ContainersLabel,
        Key::RuneProcChance,
        Key::EffectBleed,
        Key::EffectStun,
        Key::EffectRoot,
        Key::MonsterHumanoid,
        Key::MonsterAnimal,
        Key::MonsterUndead,
        Key::MonsterOrc,
        Key::MonsterTroll,
        Key::MonsterGoblin,
        Key::MonsterDragon,
        Key::MonsterOgre,
        Key::DamageVs,
        Key::MonsterAll,
        Key::PerSecond,
        Key::JournalEmpty,
        Key::DurHm,
        Key::DurMs,
        Key::DurS,
        Key::QuestsTab,
        Key::ProfessionsTab,
        Key::ProfessionsPrimary,
        Key::ProfessionsSecondary,
        Key::ProfessionsNone,
        Key::ProfPrimaryLimit,
        Key::ResetProf,
        Key::ResetProfConfirm,
        Key::HkOpenProfessions,
        Key::HkOpenMap,
        Key::ProfSlotFirst,
        Key::ProfSlotSecond,
        Key::ProfLevelLabel,
        Key::ProfRankUpBtn,
        Key::ProfRankUpHint,
        Key::SkinBtn,
        Key::GutBtn,
        Key::RuneWrongClass,
        Key::MobAttacksYou,
        Key::MobAttacks,
        Key::MobCasting,
        Key::CreatureLoot,
        Key::CreatureNoLoot,
        Key::CreatureSkin,
        Key::CreatureSkinLevel,
        Key::AfarLabel,
        Key::InnerLabel,
        Key::DialogHistory,
        Key::ProfRank1,
        Key::ProfRank2,
        Key::ProfRank3,
        Key::ProfRank4,
        Key::ProfRank5,
        Key::TrackerLabel,
        Key::TrackBtn,
        Key::TrackedBtn,
        Key::RewardLabel,
        Key::BtnAccept,
        Key::BtnTurnIn,
        Key::BtnAbandon,
        Key::StateAvailable,
        Key::StateActive,
        Key::StateTurnIn,
        Key::StateDone,
        Key::StateUnknown,
        Key::ChCollapse,
        Key::MuteFilterLabel,
        Key::SettingsShowAllBags,
        Key::SettingsJournalInChat,
        Key::WorldLogTab,
        Key::SettingsAfarCollapsed,
        Key::SettingsAfarLiving,
        Key::SettingsAfarNpcs,
        Key::AfarNeedRanged,
        Key::ChNeedParty,
        Key::ChNeedRaid,
        Key::ChNeedGuild,
        Key::EffectBurn,
        Key::PerTick,
        Key::StatCost,
        Key::StatClass,
        Key::StatusBarAuthor,
        Key::DropConfirmTitle,
        Key::DropConfirmHint,
        Key::QtyAll,
        Key::SpellFlameWord,
        Key::SpellHawksEye,
        Key::SpellWolvesRage,
        Key::SpellTechnique,
        Key::RecipesLabel,
        Key::BtnCraft,
        Key::LearnLabel,
        Key::NoRecipes,
        Key::NoQuests,
        Key::MissingIngredients,
        Key::RankFmt,
        Key::ProfBlacksmith,
        Key::ProfAlchemist,
        Key::ProfScribe,
        Key::ProfWoodcarver,
        Key::ProfTailor,
        Key::ProfCook,
        Key::ProfHerbalist,
        Key::ProfMining,
        Key::ProfWoodcutting,
        Key::ProfSkinning,
        Key::ProfLeatherworking,
        Key::ProfFishing,
        Key::ProfMedic,
        Key::ProfJeweler,
        Key::ChLabel,
        Key::ChSend,
        Key::ChReply,
        Key::ChFilter,
        Key::ChEmpty,
        Key::ChUnknownCmd,
        Key::ChSystem,
        Key::ChLocation,
        Key::ChGlobal,
        Key::ChParty,
        Key::ChRaid,
        Key::ChGuild,
        Key::ChWhisper,
        Key::PartyLabel,
        Key::PartyConvertRaidBtn,
        Key::PartyConvertPartyBtn,
        Key::StationNoProfession,
        Key::StationNoTool,
        Key::CraftRank,
        Key::CraftMaterials,
        Key::CraftStation,
        Key::CraftTool,
        Key::CraftNoTool,
        Key::CraftChance,
        Key::CraftSuccessChance,
        Key::CraftDestroy,
        Key::CraftNoMaterials,
        Key::CraftNeedRank,
        Key::CraftNeedLevel,
        Key::CraftLevel,
        Key::CraftLevelShort,
        Key::CraftWrongStation,
        Key::CraftNeedTool,
        Key::CraftMissingItem,
        Key::CraftCreate,
        Key::CraftCreateAll,
        Key::CraftTime,
        Key::CraftXp,
        Key::CraftSelectHint,
        Key::CraftSearch,
        Key::CraftOnlyAvailable,
        Key::CraftFavoritesOnly,
        Key::CraftCanMake,
        Key::CraftFavAdd,
        Key::CraftFavRemove,
        Key::CraftProgressLabel,
        Key::CraftClearQueue,
        Key::StationCloseTitle,
        Key::StationCloseHint,
        Key::CraftAbortQueue,
        Key::CraftCritLog,
        Key::CraftQueueClearedLog,
        Key::CraftInterruptedLog,
        Key::PartyCreateBtn,
        Key::PartyInviteBtn,
        Key::PartyKickBtn,
        Key::PartyLeaveBtn,
        Key::PartyLeader,
        Key::PartyInviteFrom,
        Key::PartyAcceptBtn,
        Key::PartyDeclineBtn,
        Key::PartyEmpty,
        Key::TradeLabel,
        Key::TradeYou,
        Key::TradeThem,
        Key::TradeGold,
        Key::TradeSetGold,
        Key::TradePropose,
        Key::TradeAccept,
        Key::TradeCancel,
        Key::TradeAddItem,
        Key::TradeValue,
        Key::TradeWarn,
        Key::TradeBtn,
        Key::GuildTab,
        Key::GuildNone,
        Key::GuildCreateLbl,
        Key::GuildCreateBtn,
        Key::GuildJoinBtn,
        Key::GuildLeaveBtn,
        Key::GuildInviteBtn,
        Key::GuildKickBtn,
        Key::GuildRankLbl,
        Key::GuildMembers,
        Key::GuildBrowseLbl,
        Key::GuildLogLbl,
        Key::SettingsTitle,
        Key::SettingsTheme,
        Key::ThemeDark,
        Key::ThemeLight,
        Key::SettingsFont,
        Key::SettingsChatLimit,
        Key::SettingsNotify,
        Key::SettingsHost,
        Key::SettingsApply,
        Key::SettingsWsWarn,
        Key::SettingsWsDenied,
        Key::SettingsHotkeys,
        Key::HkNavUp,
        Key::HkNavDown,
        Key::HkNavLeft,
        Key::HkNavRight,
        Key::HkCycleTarget,
        Key::HkPress,
        Key::SettingsBtn,
        Key::MapBtn,
        Key::UpdateBadge,
        Key::On,
        Key::Off,
        Key::BtnClose,
        Key::BtnBack,
        Key::ItemTypeStone,
        Key::StatQuality,
        Key::SharpenNoItems,
        Key::SharpenNoStone,
        Key::SharpenResultOk,
        Key::SharpenResultFail,
        Key::SharpenResultBroken,
        Key::NotifyDeath,
        Key::NotifyPartyInvite,
        Key::NotifyGuildInvite,
        Key::NotifyTradeOpen,
        Key::NotifyWhisper,
        Key::NotifyUpgrade,
        Key::BadgePvp,
        Key::BadgeSafe,
        Key::ExitCountdown,
        Key::ExitNowBtn,
        Key::CancelBtn,
        Key::SkillInfoBtn,
        Key::WarnCaps,
        Key::WarnRuLayout,
        Key::RolePlayer,
        Key::RoleAdmin,
        Key::RoleModerator,
        Key::SystemChatLocked,
        Key::ChDelete,
        Key::HkCleave,
        Key::HkRune,
        Key::BtnCharacter,
        Key::SheetParams,
        Key::SheetReputation,
        Key::HkOpenCharacter,
        Key::CharLevel,
        Key::CharXpTotal,
        Key::CharXpPool,
        Key::CharComingSoon,
        Key::ParAccuracy,
        Key::ParDamage,
        Key::ParCritChance,
        Key::ParCritDamage,
        Key::ParArmor,
        Key::ParDodge,
        Key::ParParry,
        Key::ParParryChance,
        Key::ParBlock,
        Key::ParBlockChance,
        Key::ParMagicDefense,
        Key::ParMagicDodge,
        Key::ParMagicResist,
        Key::ParMagicDispel,
        Key::ParMagicCritDamage,
        Key::ParMagicCritChance,
        Key::ParAccuracyTip,
        Key::ParDamageTip,
        Key::ParCritChanceTip,
        Key::ParCritDamageTip,
        Key::ParArmorTip,
        Key::ParDodgeTip,
        Key::ParParryTip,
        Key::ParParryChanceTip,
        Key::ParBlockTip,
        Key::ParBlockChanceTip,
        Key::ParMagicDefenseTip,
        Key::ParMagicDodgeTip,
        Key::ParMagicResistTip,
        Key::ParMagicDispelTip,
        Key::ParMagicCritDamageTip,
        Key::ParMagicCritChanceTip,
        Key::SkillGroupWeapon,
        Key::SkillGroupDefense,
        Key::SkillGroupMagic,
        Key::SkillGroupStealth,
        Key::SkillGroupPractice,
        Key::SkillGroupSocial,
        Key::HkConsumable,
        Key::HotbarNoTarget,
        Key::HotbarCooldown,
        Key::HotbarCdShort,
        Key::InventoryEmpty,
        Key::SettingsChatFont,
        Key::SettingsLogFont,
        Key::SettingsGeneral,
        Key::SettingsConnection,
        Key::SettingsChangeHost,
        Key::SettingsLogDamageColor,
        Key::SettingsLogAttackColor,
        Key::SettingsDamageBold,
        Key::SettingsFonts,
        // M16/F29g: вкладка «Все предметы» рюкзака (первая)
        Key::BpTabAll,
        // M16/F29f: вкладка «Броня» рюкзака
        Key::BpTabArmor,
        // M16/F29j: чекбокс «Запомнить пароль» на экране входа
        Key::RememberPassword,
        // M16/F29e: переводы характеристик, редкостей, слотов и типов
        Key::StatDamage,
        Key::StatHeal,
        Key::StatArmor,
        Key::StatMagic,
        Key::StatSpell,
        Key::StatSchool,
        Key::StatCharges,
        Key::StatMax,
        Key::SchoolFire,
        Key::SchoolFrost,
        Key::SchoolStorm,
        Key::RarityCommon,
        Key::RarityUncommon,
        Key::RarityRare,
        Key::RarityEpic,
        Key::RarityLegendary,
        Key::SlotHead,
        Key::SlotBody,
        Key::SlotMainHand,
        Key::SlotStaff,
        Key::SlotFeet,
        // M17/F30b: новые слоты и блокировка левой руки
        Key::SlotShoulders,
        Key::SlotBracers,
        Key::SlotGloves,
        Key::SlotLegs,
        Key::SlotCloak,
        Key::SlotRing1,
        Key::SlotRing2,
        Key::SlotAmulet,
        Key::SlotOffHand,
        Key::SlotArtifact1,
        Key::SlotArtifact2,
        Key::SlotBlocked,
        Key::ItemTypeWeapon,
        Key::ItemTypeStaff,
        Key::ItemTypeWand,
        Key::ItemTypePotion,
        Key::ItemTypeRune,
        Key::ItemTypeScroll,
        Key::ItemTypeArmor,
        Key::ItemTypeMoney,
        Key::ItemTypeHerb,
        Key::ItemTypeWoodOak,
        Key::ItemTypeParchment,
        Key::ItemTypeInk,
        Key::ItemTypeFlask,
        Key::ItemTypeChisel,
        Key::ItemTypeQuill,
        // M17/F30b: новые типы предметов
        Key::ItemTypeShield,
        Key::ItemTypeArtifact,
        // M17/F30c: самоцветы и их статы
        Key::ItemTypeGem,
        Key::ItemTypeOre,
        Key::ItemTypeRawGem,
        Key::ItemTypeWool,
        Key::ItemTypeCloth,
        Key::ItemTypeBandage,
        Key::ItemTypeNeedle,
        Key::BpTabGem,
        Key::StatAttr,
        Key::StatValue,
        // M16/F29d: группа «Атака» вкладки «Параметры»
        Key::ParGroupAttack,
        // M16/F29b: окно рюкзака и его хоткей
        Key::BackpackTitle,
        Key::BpTabWeapon,
        Key::BpTabPotion,
        Key::BpTabMagic,
        Key::BpTabMaterial,
        Key::BpTabTool,
        Key::BpTabBag,
        Key::BpBackpackSection,
        Key::BpBagSlot,
        Key::BpBagAccepts,
        Key::BagTypeAmmo,
        Key::BagTypeHerb,
        Key::BagTypeGem,
        Key::BpBagSlotReagent,
        Key::BpBagSlotQuiver,
        Key::BpBagSlotKeyring,
        Key::BpBagEmptySlot,
        Key::BpBagEmptyNamed,
        Key::BpBagTip,
        Key::BagTypeKey,
        Key::BpTabOther,
        // M17/F30b: вкладка артефактов
        Key::BpTabArtifact,
        // M17/F30f: заклинания
        Key::SpellFireDart,
        Key::SpellFrostBolt,
        Key::SpellStormBolt,
        // M18/F58d: руны воина/лучника
        Key::SpellPrecision,
        Key::SpellFury,
        Key::SpellFortitude,
        Key::SpellHemorrhage,
        Key::SpellConcussion,
        Key::SpellEntangle,
        // M17/F30e: ресурсы по классам
        Key::RageLabel,
        Key::EnergyLabel,
        // M17/F30a: инкрустация руны + каст-бар
        Key::MenuInscribe,
        Key::InscribePick,
        Key::InscribeCasting,
        Key::InscribeNoWeapons,
        Key::BpCurrencies,
        Key::HkOpenBackpack,
        Key::HkOpenQuests,
        Key::QuestsTabCurrent,
        Key::QuestsTabDone,
        Key::QuestsStatusCurrent,
        Key::QuestsStatusDone,
        Key::QuestsPick,
        Key::DialogYou,
        Key::BtnTraining,
        Key::BtnShop,
        Key::BtnBuy,
        Key::BtnSell,
        Key::ShopBack,
        Key::ShopOwned,
        Key::ShopSellEmpty,
        Key::ShopEmpty,
        Key::ShopCurrency,
        Key::ShopTabGoods,
        Key::ShopTabSell,
        Key::ShopTabBuyback,
        Key::ShopSoldOut,
        Key::ShopBuybackEmpty,
        Key::BtnBuyback,
        Key::ShopRestockIn,
        Key::ShopCartTitle,
        Key::ShopCartEmpty,
        Key::ShopBuyAll,
        Key::CartAdd,
        Key::ItemBonuses,
        Key::ItemPersonal,
        Key::ItemOwner,
        Key::ItemCraftAnvil,
        Key::ItemCraftSmelter,
        Key::ItemCraftOther,
        Key::BtnTrain,
        Key::SkillReady,
        Key::TrainingPoints,
        Key::TrainingGold,
        Key::TrainerRecipesTitle,
        Key::LearnedLabel,
        Key::RecipeLearnedLog,
        Key::ScrollCasting,
        Key::OrderProgressLabel,
        Key::PickupTitle,
        Key::PickupEmpty,
        Key::TakeAllBtn,
        Key::PickupCount,
        Key::AdminPanelTitle,
        Key::AdminItemsSheet,
        Key::AdminGodMode,
        Key::AdminSearch,
        Key::AdminInvSearch,
        Key::AdminNothing,
        Key::RarityAll,
        Key::AdminPlayerName,
        Key::AdminTargetGo,
        Key::AdminClearAll,
    ];

    #[test]
    fn every_key_translated_on_every_lang() {
        for &key in ALL_KEYS {
            assert!(!t(Lang::Ru, key).is_empty(), "пустой RU: {key:?}");
            assert!(!t(Lang::En, key).is_empty(), "пустой EN: {key:?}");
        }
    }

    /// M14/F17: имя плейсхолдера допускается в скобках — вызовы
    /// `("{s}", …)` и `("s", …)` дают один результат.
    #[test]
    fn tf_accepts_braced_names() {
        let plain = tf(Lang::Ru, Key::ExitCountdown, &[("s", "7")]);
        let braced = tf(Lang::Ru, Key::ExitCountdown, &[("{s}", "7")]);
        assert_eq!(plain, braced, "обе формы имени эквивалентны");
        assert_eq!(braced, "Выход через 7 с", "подстановка: {braced}");
        assert!(!braced.contains('{'), "плейсхолдер заменён");
    }

    #[test]
    fn placeholders_consistent_between_langs() {
        // Плейсхолдеры должны совпадать в обоих языках — иначе format сломается.
        fn braces(s: &str) -> Vec<&str> {
            let mut found: Vec<&str> = s
                .split('{')
                .skip(1)
                .filter_map(|part| part.split('}').next())
                .collect();
            found.sort_unstable();
            found
        }
        for &key in ALL_KEYS {
            assert_eq!(
                braces(t(Lang::Ru, key)),
                braces(t(Lang::En, key)),
                "плейсхолдеры {key:?} расходятся"
            );
        }
    }

    #[test]
    fn tf_substitutes_placeholders() {
        let s = tf(Lang::Ru, Key::SlotsUsed, &[("used", "2"), ("limit", "8")]);
        assert_eq!(s, "2 из 8 слотов");
        let s = tf(Lang::Ru, Key::DeleteConfirm, &[("name", "Ким")]);
        assert!(
            s.contains("Ким") && !s.contains('{'),
            "плейсхолдер подставлен: {s}"
        );
    }

    #[test]
    fn lang_codes_round_trip() {
        assert_eq!(Lang::from_code("ru"), Lang::Ru);
        assert_eq!(Lang::from_code("en"), Lang::En);
        assert_eq!(Lang::from_code("de"), Lang::Ru, "неизвестный код → ru");
        assert_eq!(Lang::Ru.toggle(), Lang::En);
        assert_eq!(Lang::En.code(), "en");
    }
}
