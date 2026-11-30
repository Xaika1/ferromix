# Сборка APK в GitHub Actions

`android.yml` — workflow для сборки FerroMix Remote на GitHub. Чтобы включить его, скопируйте файл в `.github/workflows/`:

```
mkdir -p .github/workflows && cp android/ci/android.yml .github/workflows/
git add .github/workflows/android.yml && git commit -m "CI: сборка APK" && git push
```

Для `git push` через `gh` нужен токен с правом `workflow`: `gh auth refresh -h github.com -s workflow`.

Подпись: секреты репозитория `ANDROID_KEYSTORE_B64` (keystore в base64) и `ANDROID_KEYSTORE_PASSWORD`. Без них APK подписывается временным ключом.

Локальная сборка: Android SDK в `~/Downloads/ferromix-android` (`. ~/Downloads/ferromix-android/env.sh`), затем в папке `android/`:

```
./gradlew assembleRelease -PversionName=0.3.0 -PversionCode=1
```

Ключ подписи для локальной сборки — файл `android/keystore.properties` (в git не попадает).
