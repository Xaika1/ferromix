# Сборка APK в GitHub Actions

Workflow сборки APK: `.github/workflows/android.yml` (уже включён). Запускается при изменениях в `android/`, вручную (Actions → Android app → Run workflow) и при публикации релиза — тогда APK прикладывается к релизу.

Подпись: секреты репозитория `ANDROID_KEYSTORE_B64` (keystore в base64) и `ANDROID_KEYSTORE_PASSWORD`. Без них APK подписывается временным ключом.

Локальная сборка: Android SDK в `~/Downloads/ferromix-android` (`. ~/Downloads/ferromix-android/env.sh`), затем в папке `android/`:

```
./gradlew assembleRelease -PversionName=0.3.0 -PversionCode=1
```

Ключ подписи для локальной сборки — файл `android/keystore.properties` (в git не попадает).
