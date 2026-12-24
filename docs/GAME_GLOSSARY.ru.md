# Русский глоссарий StarScreen по `global.ini`

Справочник для переводчиков: какие игровые термины StarScreen должны совпадать с русской
локализацией Star Citizen. Это только документация. Игровые файлы не копируются в репозиторий
и не читаются рантаймом: веб-панель по-прежнему использует только
`bridge/assets/i18n/en.json` и `bridge/assets/i18n/ru.json` (плюс `bridge/assets/app.html`).
В `app.html` русских игровых терминов нет (только самоназвание языка «Русский»), поэтому он
не менялся.

## Источники и как сверялось

- Английский оригинал игры: `D:\StarCitizen\LIVE\data\Localization\english\global.ini`
  (94 919 строк-ключей).
- Русская локализация игры: перевод сообщества VERSiKit
  `C:\!Projects\StarCitizenLocalServer_Cloud\versekit-ru\ru-updates\local-ru-dev.4-20261219-145039\data-before\global.ini`
  (94 907 ключей; официального русского файла в установленной игре нет). Значения
  сопоставлялись **English value → Russian value по одинаковому ключу**; общих ключей —
  94 907. В 18 625 из них русское значение совпадает с английским (имена, бренды,
  непереведённые строки) — они не считались переводом и оставлены как есть.
- Временный Python-скрипт (в `TEMP`, в репозиторий не попадает) извлёк из UI-префиксов
  (`ui_`, `hud_`, `scan_data_`, `hud_mining_`, `hud_scanning_`, `refinery_ui_`,
  `crafting_ui_`, `mobiGlas_`, `pause_Options`, `mineabletype_`, `PIT_`, `item_Type` и т. п.)
  **7 988 уникальных пар** «короткая английская строка → русская» (8 891 ключ). Из них
  **349 пар** встречаются в английском тексте панели; все они прогнаны на наличие русского
  термина в соответствующей строке `ru.json`. Кроме того, 53 ключа StarScreen целиком
  совпадают по английскому значению с игровой UI-строкой. Расхождения просмотрены вручную
  с учётом контекста, рода/падежа и длины строки; исправлены только явные расхождения.
- Итог правки: **36 строк (36 ключей) в `bridge/assets/i18n/ru.json`**, 19 позиций
  глоссария ниже. Ключи, плейсхолдеры, HTML-разметка и английский `en.json` не менялись.

Для краткости в первом столбце указан один характерный ключ `global.ini`; термин сверялся по
всем совпавшим ключам.

## Исправленные термины

| English game term (пример ключа `global.ini`) | Русский из `global.ini` | Где применено в `ru.json` | Было → стало |
|---|---|---|---|
| Quantum Travel (`Hints_Quantum_Travel_Title`) | КВАНТОВОЕ ПЕРЕМЕЩЕНИЕ | `opt.qt_theme_colors`, `opt.qt_theme_colors.note`, `opt.situation.note`, `cp.reacts.note` | квантовый туннель / квантовый переход / квантовый прыжок / совершаете прыжок → квантовое перемещение |
| Jump Tunnel (`jump_point_status_label`) | ПРЫЖКОВЫЙ ТУННЕЛЬ | `opt.qt_theme_colors.note` | червоточина → прыжковый туннель |
| Game Telemetry (`pause_OptionsGameTelemetryEnabled,P`) | Игровая телеметрия | `intro.p1_html`, `intro.p2`, `tcfg.title`, `tcfg.note`, `patch.note`, `opt.other_tools.note` | телеметрия игры → игровая телеметрия; `Game Telemetry` в подсказке → «Игровую телеметрию» |
| Game Telemetry Passphrase (`pause_OptionsGameTelemetryPassphrase,P`) | Кодовая фраза игровой телеметрии | `opt.passphrase` | Пароль телеметрии → Кодовая фраза игровой телеметрии |
| Local Services Access (`pause_OptionsLocalServicesAccess,P`), External (`pause_OptionsLocalServicesAccess_External,P`) | Доступ к локальным службам; Внешний | `opt.addr.note` | Local Services Access = External → «Доступ к локальным службам» = «Внешний» |
| Crew Seat (`port_NameSeatCrew`) | КРЕСЛО ЭКИПАЖА | `opt.crew_seat`, `wall.crew_note` | место в экипаже → кресло экипажа |
| Mining Laser Heads (`ui_Mining_Laser_Heads`), Mining Laser (`ui_Mining_MiningLaser`) | ГОЛОВКИ ДОБЫВАЮЩЕГО ЛАЗЕРА; ДОБЫВАЮЩИЙ ЛАЗЕР | `ref.calc.laser`, `mc.laser_none`, `ref.calc_note`, `mc.verdict_line` | Лазерная головка → Головка добывающего лазера; лазеры → добывающие лазеры |
| Mining Modules (`item_TypeMiningModifier`) | МОДУЛИ ДОБЫЧИ | `ref.calc.modules` | Модули → Модули добычи |
| Mining Gadgets (`ui_Mining_Gadgets`), Gadget (`PIT_Weapon_Gadget`) | УСТРОЙСТВА ДЛЯ ДОБЫЧИ; УСТРОЙСТВО | `ref.calc.gadget`, `mc.best_gadget` | Гаджет на астероиде → Устройство для добычи на астероиде; Лучший гаджет → Лучшее устройство для добычи |
| Charge Level (`hud_mining_power_chargelevel`), Optimal Charge Window (`hud_mining_modifier_optimal_window_size`) | УРОВЕНЬ НАГРЕВА; ОКНО ОПТ. НАГР. | `ref.calc_note`, `mc.window`, `ref.materials_note_html` | окно заряда → окно нагрева; шкала заряда → шкала нагрева |
| Overcharge (`hud_mining_power_overcharge`), Overcharge Rate (`hud_mining_stats_overcharge_rate`) | ПЕРЕГРУЗКА; СКОР. ПЕРЕГР. | `mc.overcharge_tail`, `mc.overcharge_rate` | перезаряд → перегрузка; скорость перезаряда → скорость перегрузки |
| Clustering (`hud_mining_stats_cluster_factor`) | КЛАСТЕРИЗАЦИЯ | `mm.window` | скопление → кластеризация |
| Inert Materials (`hud_mining_empty_elements`), Inert (`refinery_ui_Manifest_Inert`) | ИНЕРТНЫЕ МАТЕРИАЛЫ; ИНЕРТНЫЕ | `mc.inert_label`, `mc.inert` | Инертный материал → Инертные материалы; Инерт → Инертные |
| Yield (`refinery_ui_JobCard_Table_Yield`) | ДОХОД | `mc.bonus`, `mc.bonus_simple`, `ref.materials_note_html` | бонус выхода → бонус дохода; выход переработки → доход от переработки; способ → метод (по `refinery_ui_WorkOrderCard_ProcessSelection`) |
| Ship Mining (`mobiglas_ui_ShipMining`) | ДОБЫЧА НА КОРАБЛЕ | `ref.rock_note1_html`, `ref.find_note` | корабельная добыча → добыча на корабле; минералы корабельной добычи → минералы для добычи на корабле |
| Salvage (`mobiglas_ui_Salvage`), Salvageable Material (`ui_weapons_salvage_readout_material`) | УТИЛИЗАЦИЯ; УТИЛИЗИРУЕМЫЕ МАТЕРИАЛЫ | `ref.lead`, `ref.rock_note1_html`, `ref.find_note` | обломки → утилизируемые материалы / утилизация; разобрать → утилизировать |
| Deposit (`hud_mining_rock_name_1,P`, `hud_scanning_cat_mineable_properties`) | МЕСТОРОЖДЕНИЕ | `ref.rock_note1_html` | залежи → месторождения |
| Wikelo (`TheCollector_From`, реплики `PU_Collector_*`) | ВИКЕЛО (в репликах — Викело) | `ref.lead`, `ref.wikelo_title`, `ref.wikelo_note` | Wikelo → Викело |
| Flight Recorder (`mission_item_0084`) | Бортовой самописец | `opt.record` | Запись полётов → Бортовой самописец |

## Проверено и оставлено без изменений

- Уже совпадали с `global.ini`: `Корабль`, `КОРПУС`, `ЩИТЫ`, `ЭМИ`, `БРОНЯ`, `РАКЕТЫ`,
  `НЕСТАБИЛЬНОСТЬ`, `СОПРОТИВЛЕНИЕ`, `МАССА`, `ПЛОТНОСТЬ`, `КАЧЕСТВО`, `СИГНАТУРА`,
  `АСТЕРОИД`, `РУДА`, `ПЕРЕРАБОТКА`, `ХРАНИЛИЩЕ`, `МАТЕРИАЛЫ`, `ЧЕРТЕЖИ`, `ИЗГОТОВЛЕНИЕ`,
  `НАВИГАЦИЯ`, `ПУНКТ НАЗНАЧЕНИЯ`, `МАРШРУТ`, `КРЫЛО`, `ФЛОТ`, `ЭКИПАЖ`, `ПОЛЁТ`, `ТОПЛИВО`,
  `ЗАПРАВКА`, `ДОБЫЧА`, `РУЧНАЯ ДОБЫЧА`, `ПРЫЖКОВАЯ ТОЧКА`, `СЫРЬЁ`,
  `МОДУЛЬ`, `СЛОТ`, `ЗВЁЗДНАЯ КАРТА`, `КОНТРАКТЫ`, `ТОВАРЫ`, `ЦЕНА`, `СТАНЦИЯ`,
  `РЕСУРСЫ`, `ИНВЕНТАРЬ`, `СКЛАД`, `ПИТАНИЕ`, `VTOL`.
  В частности, `Raw Materials` → `СЫРЬЁ` и `Refined Product` / `Refined Material` →
  `Очищенный продукт` / `ПЕРЕРАБОТАННЫЙ МАТЕРИАЛ`: варианты «Сырьё /SCU» и «Очищенное /SCU»
  в калькуляторе оставлены, так как соответствуют русской терминологии переработки.
- Имена и бренды, одинаковые в английском и русском `global.ini`, оставлены: `Stanton`,
  `microTech`, `Lorville`, `ARC-L1`, `Daymar`, `Polaris`, `Drake`, `Aegis`, `Hadanite`,
  `Quantainium`, `Taranite`, `Carinite`, `mobiGlas`.
- Примеры поиска и фильтра, которые сопоставляются с английскими данными игры, намеренно
  оставлены по-английски: `Quantainium`, `Hadanite`, `Pitambu`, `Taranite` (`ref.hv.ph`,
  `ref.ph.material`) и `Polaris, armor, Carinite` (`ref.wk.ph`). Это значения для поиска,
  а не подписи интерфейса (у `Pitambu` в `global.ini` есть «Питамбу», но фильтр StarScreen
  ищет по английскому имени).
- Не переводились идентификаторы и единицы: `SCU`, `aUEC`, `AU`, `NAV`, `OPS`, `WING`,
  `TRADE`, `CMBT`, `Mission`, `Game.log`, `VTOL`, `ROC`, `mobiGlas`.
- Вне этой правки остались подписи опций самого StarScreen и прошивки, которых нет в
  `global.ini` (`Combat log from Game.log`, `Screen effects`), английские фразы-команды
  распознавателю, юридические тексты и данные, приходящие из bridge (названия предметов,
  кораблей, мест, статусы добычи). Они переводятся отдельно, если/когда bridge научится
  отдавать ключи вместо готовых английских строк.

## Ограничения

- Глоссарий отражает состояние `global.ini` на момент сверки (русский файл
  `local-ru-dev.4-20261219-145039`); после обновления игры или русского пакета таблицу
  стоит прогнать заново.
- Сверка идёт по совпавшим ключам; строки, которых нет в русском файле, и значения,
  оставленные переводчиками без перевода, не дают русского термина.
- Это только терминологическая правка каталога веб-панели. Rust-bridge, прошивка, Android,
  desktop-panel и голосовые ответы не менялись.
