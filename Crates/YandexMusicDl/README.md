# yandex-music-dl

Библиотека и консольная утилита для Яндекс Музыки. Команда `search` ищет альбомы. Для загрузки укажите ID трека или ссылку на трек или альбом.

Из корня проекта:

```powershell
cargo run --locked -p yandex-music-dl -- search "che sayso says"
cargo run --locked -p yandex-music-dl -- 100878385 --out .\music
```

Без входа доступны только 30-секундные фрагменты. Для полной записи нужен доступ к треку через аккаунт Яндекса. Утилита читает OAuth-токен из переменной окружения `YM_TOKEN`.

В приложении используйте [YandexMusic](src/client.rs): `search_albums` для поиска, `resolve` для разбора ссылки и `download` для сохранения трека.
