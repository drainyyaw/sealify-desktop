# soundcloud-dl

Библиотека и консольная утилита для публичных ссылок SoundCloud. Принимает ссылку на трек, плейлист или профиль. Пропускает короткие превью и записи с защитой DRM.

Из корня проекта:

```powershell
cargo run --locked -p soundcloud-dl -- https://soundcloud.com/forss/flickermood --out .\music --json
```

`--out` задаёт папку для записи. Без него файлы сохраняются в текущую папку. `--json` добавляет рядом с каждым треком файл с метаданными. Утилита собирает фрагменты AAC в `.m4a` без перекодирования и сохраняет MP3 как есть.

## Библиотека

Для одного трека вызовите [SoundCloud::resolve_track](src/client.rs), затем `download`. Для плейлиста или профиля используйте `SoundCloud::resolve_tracks`.

При вызове `download_into` временным файлом управляет вызывающий код. Переименуйте файл после успешной записи, удалите при ошибке или отмене.

## Проверка

```powershell
cargo test --locked -p soundcloud-dl
cargo test --locked -p soundcloud-dl --test transfer -- --nocapture --test-threads=1
```

[Тесты передачи](tests/transfer.rs) используют локальный HTTP-сервер. Они проверяют повторные запросы, отмену и порядок сборки фрагментов.
