<p align="center">
  <img src="data/icons/hicolor/scalable/apps/me.bojanowski.Gpxfilm.svg" width="128" height="128" alt="">
</p>

<h1 align="center">gpxfilm</h1>

<p align="center">gpxfilm zamienia trasę GPX z wycieczki, przejażdżki albo biegu w film.</p>

<p align="center">
  <a href="https://gpxfilm.bojanowski.me/pl/">Strona</a> ·
  <a href="#instalacja">Instalacja</a> ·
  <a href="README.md">English</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="website/screenshots/film-dark-pl.webp">
    <img src="website/screenshots/film-pl.webp" width="800" alt="Okno gpxfilm: klatka filmu z trasą na mapie gór, suwak czasu, a obok opcje.">
  </picture>
</p>

## Co robi

gpxfilm robi film z wycieczki, przejażdżki albo biegu na podstawie trasy GPX.
Trasa rysuje się na mapie terenu, z mijanymi schroniskami, przełęczami,
szczytami i wsiami, z profilem wysokości oraz rosnącym dystansem, sumą podejść
i czasem.

- **Intro i outro.** Film może się zacząć dolotem od mapy całego kraju do trasy
  i skończyć planszą z liczbami.
- **Zdjęcia i postoje.** Zdjęcia pojawiają się tam, gdzie je zrobiono, według
  godziny albo pozycji GPS. Na dłuższych postojach film się zatrzymuje.
- **Podkłady.** Rzeźba terenu, mapa turystyczna, zdjęcia satelitarne, urzędowe
  zdjęcia lotnicze albo adres własnej mapy.
- **Kolory i liczniki.** Trasę można pokolorować według nachylenia, prędkości,
  tętna albo wysokości, a liczniki mogą je pokazywać na bieżąco.
- **Eksport.** Do 4K i 60 klatek na sekundę, w H.264 albo HEVC, na procesorze
  albo na karcie graficznej (VAAPI), z muzyką, jeśli chcesz.
- **Różne pliki GPX.** Czyta pliki z wielu zegarków, telefonów i serwisów
  i pomija odskoki pozycji GPS.
- **Po polsku i po angielsku**, osobno w aplikacji i na filmie.

Programy są dwa: aplikacja `gpxfilm` dla GNOME i polecenie `gpxfilm-cli` z tym
samym silnikiem i większą liczbą opcji.

## Instalacja

### Z repozytorium bojanowski.me (zalecane)

gpxfilm jest dostępny jako Flatpak w repozytorium bojanowski.me, podpisanym
i wspólnym z innymi aplikacjami autora:

    flatpak install --user https://flatpak.bojanowski.me/me.bojanowski.Gpxfilm.flatpakref

Można też raz dodać repozytorium i instalować z niego:

    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak remote-add --user --if-not-exists bojanowski https://flatpak.bojanowski.me/bojanowski.flatpakrepo
    flatpak install --user bojanowski me.bojanowski.Gpxfilm

Aktualizacje przychodzą z `flatpak update` lub w GNOME Software; środowisko
GNOME i ffmpeg pochodzą z Flathuba.

### Wersja 0.2 w Pythonie

Pierwsza wersja gpxfilm, program w Pythonie z ustawieniami w przeglądarce, jest
na gałęzi [`python`](https://github.com/TomaszBojanowski/gpxfilm/tree/python).
Działa też na macOS i nie dostaje nowych funkcji:

    pipx install --force git+https://github.com/TomaszBojanowski/gpxfilm@python

Wersja 1.0 jest napisana od nowa i nie czyta `~/.config/gpxfilm.toml`.

## Polecenie

We Flatpaku jest też polecenie. Widzi tylko te pliki, na które mu pozwolisz,
tutaj z bieżącego katalogu:

    flatpak run --command=gpxfilm-cli --filesystem="$PWD" me.bojanowski.Gpxfilm trasa.gpx -o film.mp4

Niżej jest już tylko `gpxfilm-cli`:

    # Jedna klatka, żeby sprawdzić kadr i podpisy
    gpxfilm-cli trasa.gpx --frame-only klatka.png

    # Szybki szkic: 1280×720, 30 klatek na sekundę
    gpxfilm-cli trasa.gpx --draft -o szkic.mp4

    # 4K z intrem, outrem i zdjęciami lotniczymi
    gpxfilm-cli trasa.gpx -o film.mp4 --intro --outro --map aerial

    # Ze zdjęciami, licznikami i znacznikami kilometrów
    gpxfilm-cli trasa.gpx -o film.mp4 --photos ~/Obrazy/wycieczka --counters --km-markers

Wszystkie opcje wypisuje `gpxfilm-cli --help` (po angielsku).
`gpxfilm-cli check-sources` zadaje każdemu serwisowi map jedno małe pytanie
i mówi, które odpowiadają.

## Mapy i dane

gpxfilm pobiera teren, mapę i zdjęcia okolicy trasy z publicznych serwerów
i zachowuje je dla następnych filmów. **Plik GPX i Twoje zdjęcia nie są nigdzie
wysyłane**, ale serwery widzą, o jaki obszar chodzi, a przy intrze pytania
o szczyty i miejscowości w okolicy zawierają początek trasy. Każde zapytanie
podaje nazwę programu i adres tego projektu.

W Preferencjach, na stronie „Mapa i dane”, można podać własne serwery Nominatim
i Overpass, sprawdzić wszystkie serwery i wyczyścić pobrane dane.

| Co | Źródło |
|---|---|
| Teren | [Mapterhorn](https://mapterhorn.com/attribution/), z otwartych modeli wysokości |
| Drogi, woda, miejsca i szczyty | © autorzy [OpenStreetMap](https://www.openstreetmap.org/copyright), ODbL, przez Overpass i Nominatim |
| Mapa turystyczna | [OpenTopoMap](https://opentopomap.org/about), CC BY-SA |
| Zdjęcia satelitarne | [EOxCloudless](https://cloudless.eox.at/) 2016, EOX, CC BY 4.0, ze zmodyfikowanymi danymi Copernicus Sentinel |
| Zdjęcia lotnicze | instytucje publiczne poszczególnych krajów; film podaje tę, z której korzysta |
| Granice krajów | [Natural Earth](https://www.naturalearthdata.com/), domena publiczna |

Zdjęcia lotnicze obejmują te kraje: Argentyna, Austria, Belgia, Czechy,
Estonia, Finlandia, Francja, Hiszpania, Holandia, Japonia, Kanada (Ontario),
Liechtenstein, Luksemburg, Niemcy, Polska, Portugalia, Słowacja, Stany
Zjednoczone, Szwajcaria i Włochy (Tyrol Południowy i Trydent). Gdzie indziej
zastępują je zdjęcia satelitarne. Ich licencje są w
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

**Jeśli publikujesz film, zostaw widoczny podpis w jego rogu**: wymagają tego
licencje map. Film na mapie turystycznej jest na licencji CC BY-SA, tak jak sama
mapa.

## Budowanie

gpxfilm potrzebuje GTK 4.24, libadwaita 1.10, Rusta 1.92, Mesona, a do robienia
filmów ffmpeg z libx264. Zdjęcia HEIC, czyli format iPhone'ów, wymagają ffmpeg 8.1
z HEVC.

    meson setup build -Dprofile=development
    ninja -C build
    meson devenv -C build ./crates/gpxfilm

To wersja do prób, gpxfilm Devel. Do używania skonfiguruj budowanie
z `--buildtype=release`. Samo polecenie nie potrzebuje ani GTK, ani Mesona:

    cargo install --git https://github.com/TomaszBojanowski/gpxfilm gpxfilm-cli

O budowaniu Flatpaka i sprawdzeniach mówi [README.md](README.md#building).

## Jak powstał gpxfilm

gpxfilm powstał z pomocą AI.

## Licencja

© 2026 Tomasz Bojanowski. gpxfilm jest wolnym oprogramowaniem na licencji GNU
General Public License w wersji 3 lub nowszej; zobacz [LICENSE](LICENSE).
Biblioteki, kroje i dane, które zawiera, są wymienione z licencjami
w [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md), a dane testowe
w [tests/fixtures/SOURCES.md](tests/fixtures/SOURCES.md). Mapy i zdjęcia
zachowują licencje swoich źródeł.
