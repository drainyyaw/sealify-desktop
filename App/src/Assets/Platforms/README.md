# Логотипы сервисов

[PlatformLogo.svelte](../../PlatformLogo.svelte) берёт контуры SVG из [marks.json](marks.json) и окрашивает их в цвет интерфейса. Для сборки плеера достаточно локальных файлов.

Для обновления запустите `node App/scripts/export-platforms.mjs` из корня проекта. Скрипт загрузит исходники, обновит `marks.json` и лицензию Audius, а отдельные SVG сохранит в `target/platforms/`.

## Источники

- [Simple Icons 16.41.0](https://github.com/simple-icons/simple-icons/tree/16.41.0/icons) (CC0): Apple Music, Internet Archive, Audiomack, Deezer, Discord, Genius, hearthis.at, Openverse, SoundCloud, Spotify, VK, YouTube и YouTube Music. У SoundCloud обрезаны поля сверху и снизу.
- [SoundCloud.svg](SoundCloud.svg): отдельная версия из Simple Icons 14 (CC0) с упрощённой волной для маленьких значков.
- [Яндекс Музыка](https://music.yandex.ru/favicon.svg): звезда без фона.
- [Audius](https://github.com/AudiusProject/apps/blob/4181c36e6283ef30d05e677f8b8c03650a068850/packages/harmony/src/assets/icons/AudiusLogo.svg): одноцветный знак. [Лицензия Apache 2.0](Audius-LICENSE.txt).
- [Jamendo](https://www.jamendo.com/): шестиугольник из `svg-symbol-logo` без надписи.
- [ccMixter](https://ccmixter.org/mixter-files/images/cc-mixter-logo-new.png): упрощённый векторный контур пластинки.

Названия и товарные знаки принадлежат их владельцам.
