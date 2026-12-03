# NFOLister.wlx
## Памятка разработчика

### Плагин, движок

Требование Windows ≥ 10 из-за языка Rust.  

Ресурс версии (VERSIONINFO): описание, версия из `Cargo.toml`, лицензия, исходное имя файла. Создаётся в `build.rs`, проверяется в workflow.  

Документ целиком (фон, свечение, блоки, текст) рисуется один раз в память; при прокрутке на экран копируется только видимая часть. Картинка рисуется заново только при смене файла, режима, темы, масштаба, кодировки, светлой/тёмной темы. Предел — 16 Мпикс (64 МБ); больший документ рисуется по-старому, по видимым строкам.

Размытие свечения считается в 2–4 потоках (замер: 1 поток 16,5 мс, 2 — 9,5 мс, 4 — 6–8 мс на картинку 1950×1110; больше 4 потоков выигрыша нет). GPU плагин не использует: после кэша прокрутка — копирование готовой картинки.

### Сборка

GitHub Actions:  
- `.github/workflows/prerelease.yml`
- `.github/workflows/release.yml`

Локально: `cargo build --release --target i686-pc-windows-msvc` (нужны Rust и Visual Studio Build Tools).

### Кодировки

- CP 437
- UTF-8
- UTF-16
- Windows-1252
- CP 437 in UTF-8
- CP 437 in UTF-16
- CP 437 double encoded
- CP 437 strict

### Интерфейс

Системные полосы прокрутки, в тёмной теме — тема `DarkMode_Explorer` для окна полосы.

При умолчательной `UITheme=tc` тема в Total Commander узнаётся по флагу `lcp_darkmode`, который Lister передаёт плагину при открытии файла и при переключении темы. Этот флаг появился в интерфейсе плагинов 2.12, поэтому введено требование Total Commander ≥ 10. Тема меняется сразу.

Шеврон на кнопках рисуется по точкам, GDI-линии сглаживания не имеют.

### `.ini` и настройки

Расположение:  

1. В первую очередь, в папке плагина, рядом с `.wlx`.
2. Во вторую очередь, рядом с `wincmd.ini`, путь читается в `%COMMANDER_INI%`.

Если плагин не находит `NFOLister.ini`, то создаёт его копированием из `NFOLister.sample.ini` по одному из перечисленных путей.

Чтение и запись `NFOLister.ini` своим кодом (`src/inifile.rs`), а не функциями Windows `GetPrivateProfileString`/`WritePrivateProfileString`. Эти функции не понимают UTF-8.  
Чтение: UTF-8 с BOM или без, UTF-16 LE с BOM. Файл, который не является UTF-8 (например, сохранён в Windows-1251), читается в кодировке ANSI системы — старые файлы продолжают работать.  
Запись: UTF-8 с BOM, переводы строк CRLF. Комментарии, пустые строки и порядок строк сохраняются, меняется только значение ключа. Новый ключ добавляется в конец своей секции, новая секция — в конец файла.  
`wincmd.ini` по-прежнему читается функциями Windows.  

`GlowRadius` по умолчанию 15, как в iNFekt.  
Шаги масштаба отображения 30%, 50%, 67%, 80%, 90%, 100%, 110%, 125%, 150%, 175%, 200%, 250%, 300%, 400% — как в браузерах. Статусная строка не масштабируется.  

Режим отображения, кодировка, масштаб и выбранная тема записываются один раз — при закрытии окна плагина, и только изменённые значения.  

### Экспорт

- As HTML / As HTML (Canvas) — из движка iNFekt (`nfo_html_exporter.rs`).
- As PNG / As PNG (transparent) — весь файл тем же кодом, что и окно (масштаб 100%, 96 DPI, сглаживание без ClearType); прозрачный — фон с alpha 0 (рисунок на чёрном и на белом, alpha из разницы); предел 32 767 пикселей по стороне и 64 Мпикс.
- As PDF / As PDF (DIN size) — векторная страница: блоки — прямоугольники, текст — встроенным шрифтом TrueType (выделяется и ищется), свечение — картинка с маской прозрачности; DIN — наименьший из A5…2A0, иначе рисунок + 50 pt (как в iNFekt 1.x), поля залиты цветом фона. Если шрифт нельзя встроить (лицензия или не TrueType) — страница одной картинкой.

В Rust-версии iNFekt экспорта PNG и PDF нет (`crates/infekt-cli/src/main.rs`, `first_unimplemented_output_option`); в iNFekt 1.x он был на Cairo. Теперь своя реализация (`src/export.rs`, `src/png.rs`, `src/pdf.rs`).

### Темы

Максимум 10: 5 в комплекте (2 встроенные и 3 пользовательские), 5 пользовательских можно добавить самостоятельно.  

Встроенные:  

1. `По умолчанию` (Default). Не отключается, не редактируется, не удаляется.
2. `Панели TC` (TC panels). Отключить и отредактировать можно, удалить нельзя. Вычисляется на основе данных из `wincmd.ini`. _См. далее._

Пользовательские (в комплекте):  

1. `DOS`. Как экраны времён DOS.
2. `ЭЛТ` (CRT). Как экраны электронно-лучевых трубок (Cathode Ray Tube).
3. `Кибердиско` (Cyberdisco). В стиле Synthwave, Retrowave.

Значения `#RRGGBB`. У LightGlow/DarkGlow `#RRGGBBAA` и `#RRGGBB`.  

#### `Панели TC`

| Ключ NFOLister.ini | Секция/Ключ wincmd.ini | По умолчанию |
| ------------------ | ---------------------- | ------------ |
| LightBack          | Colors/BackColor       | `#ffffff`    |
| LightText          | Colors/ForeColor       | `#000000`    |
| LightBlock         | см. вычисления         | `#171717`    |
| LightLink          | Lister/LinkColor       | `#0080ff`    |
| LightSelectionBack | см. вычисления         | `#000000`    |
| LightSelectionText | см. вычисления         | `#ffffff`    |
| LightGlow          | LightBlock & Alpha AA  | `#171717aa`  |
| DarkBack           | ColorsDark/BackColor   | `#202020`    |
| DarkText           | ColorsDark/ForeColor   | `#dcdcdc`    |
| DarkBlock          | см. вычисления         | `#d1d1d1`    |
| DarkLink           | ListerDark/LinkColor   | `#8080ff`    |
| DarkSelectionBack  | см. вычисления         | `#dcdcdc`    |
| DarkSelectionText  | см. вычисления         | `#202020`    |
| DarkGlow           | DarkBlock & Alpha AA   | `#d1d1d1aa`  |

Вычисления:  

- LightBlock:
  - если Colors/ForeColor Lum <= 100, то LightBlock = Colors/ForeColor + Lum 22;
  - если Colors/ForeColor Lum >= 140, то LightBlock = Colors/ForeColor - Lum 10;
  - если Colors/ForeColor Lum = от 101 до 139, то LightBlock = Colors/ForeColor.
- LightSelectionBack:
  - если Colors/InverseSelection = 0, то LightSelectionBack = Colors/BackColor
  - если Colors/InverseSelection = 1, то LightSelectionBack = Colors/MarkColor
- LightSelectionText:
  - если Colors/InverseSelection = 0, то LightSelectionText = Colors/MarkColor
  - если Colors/InverseSelection = 1, то LightSelectionText = Colors/CursorText
- LightGlow = LightBlock & Alpha AA

- DarkBlock:
  - если ColorsDark/ForeColor Lum <= 100, то DarkBlock = ColorsDark/ForeColor + Lum 22;
  - если ColorsDark/ForeColor Lum >= 140, то DarkBlock = ColorsDark/ForeColor - Lum 10;
  - если ColorsDark/ForeColor Lum = от 101 до 139, то DarkBlock = ColorsDark/ForeColor.
- DarkSelectionBack:
  - если ColorsDark/InverseSelection = 0, то DarkSelectionBack = ColorsDark/BackColor
  - если ColorsDark/InverseSelection = 1, то DarkSelectionBack = ColorsDark/MarkColor
- DarkSelectionText:
  - если ColorsDark/InverseSelection = 0, то DarkSelectionText = ColorsDark/MarkColor
  - если ColorsDark/InverseSelection = 1, то DarkSelectionText = ColorsDark/CursorText
- DarkGlow = DarkBlock & Alpha AA

Luminance (Lum) по системе HSL, шкала 0–240, как в диалоге «Цвет» Windows.  
Значения цветов в `wincmd.ini` десятичные (`2105376`) или `$BBGGRR`. При передаче в плагин преобразовываются в `#RRGGBB`.  

### Переводы интерфейса

Папка `langs` рядом с плагином, файлы `<код>.lng`, код — три латинские буквы (`rus`). Выбор — ключ `[Preferences] Language=rus` (по умолчанию `eng` — встроенный английский, файла не нужно). Автоопределения языка нет.  

Формат `.lng`: как ini — `Ключ=Текст`, строки с `;` — комментарии, строки `[...]` пропускаются. Пустой или пропущенный текст — встроенный английский, поэтому неполный перевод работает. `%1`, `%2` — значения, которые подставляет плагин (например, размер картинки); `\n` — перенос строки. Кодировка UTF-8 (BOM допустим).

Для перевода: надписи статусной строки, названия встроенных тем, кодировок, меню контекстное и Export, названия типов файлов в диалоге сохранения, сообщения об ошибках экспорта. Сообщения движка iNFekt об ошибках разбора файла остаются на английском.

### Заметки Claude


#### 0.9.0: чистка кода

Поведение не менялось. Убрано и объединено:
- **ini.** Нет запасного файла для записи: пишем только в цель, которую выбрал `paths::plan` (она уже проверена на запись). Перевод из ANSI — одна функция `wide::ansi_to_string`, вместо двух.
- **Кодировки.** Ключ перевода названия кодировки теперь в `config::CHARSETS`. Отдельный список `i18n::CHARSET_KEYS` удалён.
- **Отрисовка.** Общая функция `paint_document` (свечение и текст) вместо трёх копий: кэш, прямая отрисовка, экспорт PNG/PDF. Общая загрузка файла `load_nfo` вместо трёх копий.
- **Экспорт HTML** перенесён в `export.rs` и использует общие `ask_path` и `write_or_report`.
- **Проверки, которые не могут сработать:** индекс кодировки и темы (их дают только меню), `.max(1)` для высоты ячейки (она уже не меньше 1), повторная проверка `DebugLog` в `log::write`, лишние ветки в меню и окне сообщений.
- **Устаревшие комментарии:** `[Main]` → `[Preferences]`, ссылка на раздел README о полосах прокрутки, гипотеза о тёмных меню.
