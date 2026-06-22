# 42skins

Просмотрщик скинов Minecraft с 3D-предпросмотром и анимациями — нативное
GNOME-приложение на Rust + GTK 4 / libadwaita. Только Wayland.

Авторы: **Claude & wioletowa**.

## Возможности

- **Сетка скинов** со статичными 3D-превью (как на NameMC), сортировка по имени
  и дате (кнопка над сеткой), офскрин-рендер миниатюр с кэшем на диск.
- **Живой 3D-предпросмотр**: орбитальная камера (ЛКМ — вращение, колесо — зум),
  модель из параллелепипедов с официальной UV-раскладкой, освещение Lambert.
- **Форматы** 64×64 и 64×32 (legacy), модели **classic** и **slim** (с
  автоэвристикой), второй слой (overlay) с прозрачностью.
- **5 анимаций**: T-pose, бег, ходьба, приседание, ползание.
- **Автоподгрузка**: папка отслеживается через `GFileMonitor` — новые/удалённые
  файлы появляются и пропадают сразу, без кнопки обновления.
- **Экспорт в PNG**: прозрачный фон, суперсэмплинг (SSAA ×2), целевое
  разрешение ~1024², контроль веса (~2 МБ), сохранение в настраиваемую папку +
  копирование в буфер обмена, уведомление `AdwToast`.
- **Адаптивность**: широкий режим — `GtkPaned` (сетка + предпросмотр),
  узкий (≤ 600px) — `AdwNavigationView` со стрелкой «Назад».
- Полная поддержка тем Adwaita и акцентных цветов.

## Зависимости (сборка)

- Rust (edition 2021), `cargo`
- GTK 4 (≥ 4.12), libadwaita (≥ 1.5)
- `libepoxy`, OpenGL (через `GtkGLArea`)
- `glib-compile-schemas` (из `glib2`)

## Запуск из исходников

```sh
cargo run
```

`build.rs` сам компилирует GSettings-схему во `OUT_DIR` и подставляет
`GSETTINGS_SCHEMA_DIR`, так что установка в систему для разработки не нужна.

## Установка схемы в систему (для нативного запуска без cargo)

```sh
sudo install -Dm644 data/org.nullnomads.Skins42.gschema.xml \
    /usr/share/glib-2.0/schemas/org.nullnomads.Skins42.gschema.xml
sudo glib-compile-schemas /usr/share/glib-2.0/schemas
```

## Flatpak

```sh
flatpak install org.gnome.Platform//47 org.gnome.Sdk//47 \
    org.freedesktop.Sdk.Extension.rust-stable//24.08
flatpak-builder --user --install --force-clean build-dir \
    build-aux/org.nullnomads.Skins42.json
flatpak run org.nullnomads.Skins42
```

> Манифест собирает с `--share=network` (cargo тянет крейты во время сборки).
> Для публикации на Flathub нужно перейти на офлайн-режим с
> `flatpak-cargo-generator` и `cargo-sources.json`.

## Структура

```
src/
├── main.rs            точка входа, форс Wayland, загрузка epoxy
├── app.rs             общее состояние, GSettings, GL-контекст, кэш миниатюр
├── config.rs          константы и типы настроек
├── data/              SkinObject (GObject) + библиотека (скан + GFileMonitor)
├── render/            модель, скин, скелет, анимации, glow-рендерер, миниатюры
└── ui/                окно, сетка, предпросмотр, настройки, About
```

## Замечания

- Только Wayland: при запуске форсируется `GDK_BACKEND=wayland`; без
  Wayland-сессии приложение завершается с понятной ошибкой.
- ID приложения — `org.nullnomads.Skins42` (компонент GApplication ID не может
  начинаться с цифры, поэтому не `42skins`).
- Перетаскивание файлов в окно не поддерживается (по ТЗ — только папка с
  автоподгрузкой).
