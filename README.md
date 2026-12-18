# RevSync

**Dźwięk silnika, który podąża za obrotami w grach samochodowych na Robloxie.**

RevSync obserwuje obrotomierz na ekranie i dopasowuje do niego brzmienie silnika. Kiedy dodajesz gazu, dźwięk staje się wyższy, a po zmianie biegu opada razem z obrotami. RevSync odtwarza wyłącznie nagrania z Twojej biblioteki.

**Windows 10 i 11 x64** · Bez instalacji · Bez konta · Działa w tle

[Pobieranie](#pobieranie) · [Pierwsza jazda](#pierwsza-jazda) · [Jazda](#jazda) · [Biblioteka](#biblioteka) · [Rozwiązywanie problemów](#rozwiązywanie-problemów)

## Pobieranie

1. Na stronie projektu na GitHubie otwórz **Releases** i wybierz najnowsze wydanie.
2. W sekcji **Assets** pobierz plik z końcówką **`windows-x64.zip`**. Dla wersji 1.3.1 to `RevSync-v1.3.1-windows-x64.zip`.
3. Rozpakuj ZIP do dowolnego folderu i uruchom **`RevSync.exe`**.

Jeśli w pobranym folderze widzisz `Cargo.toml` i katalog `crates`, masz kod źródłowy. Wróć do **Assets** i wybierz paczkę dla Windows.

## Pierwsza jazda

Uruchom grę w oknie lub w trybie pełnoekranowym bez ramek. Wsiądź do auta i poczekaj, aż pojawi się obrotomierz. W zakładce **Biblioteka** wybierz nagranie lub kliknij **Dodaj pliki**, aby zaimportować dźwięk silnika.

1. W RevSync otwórz **Kalibracja → Źródło** i wybierz okno Roblox. Podgląd uruchomi się automatycznie.
2. Kliknij **Powiększ i zaznacz**. Przeciągnij ramkę wokół całego obrotomierza. Możesz też kliknąć dwa przeciwległe narożniki. Prawy przycisk myszy anuluje rozpoczęte zaznaczenie.
3. Dopasuj ustawienia do wyglądu licznika. Poniżej znajdziesz instrukcje dla tarczy, paska i łuku.
4. Sprawdź odczyt na biegu jałowym, a potem lekko dodaj gazu. Jeśli obroty w RevSync rosną i opadają razem ze wskaźnikiem w grze, kliknij **Zapisz i wróć**.

**Podczas jazdy możesz zminimalizować RevSync.** Kliknij ikonę obok zegara Windows, żeby przywrócić okno. Zostaw grę widoczną, bo po jej zminimalizowaniu obraz może przestać się odświeżać. Przy kolejnym uruchomieniu RevSync wczyta kalibrację. Kliknij **Start**, żeby wznowić synchronizację.

### Tarcza ze wskazówką

W powiększonym podglądzie wybierz **Tarcza → Zamroź obraz**. Zatrzymasz tylko podgląd. Nie musisz rozpędzać silnika do maksymalnych obrotów.

| Krok | Gdzie kliknąć |
| --- | --- |
| **1. Oś** | W punkt, wokół którego obraca się wskazówka. |
| **2. Początek** | W pierwszą kreskę skali, zwykle przy zerze. |
| **3. Koniec** | W ostatnią kreskę skali. Czerwone pole może zaczynać się wcześniej. |
| **4. Kolor** | W środek ramienia wskazówki, z dala od osi i krawędzi. |

Biały łuk powinien biec wzdłuż podziałki. Jeśli przechodzi przez pustą część tarczy, kliknij **Odwróć kierunek**. Aby poprawić pojedynczy punkt, wybierz jego przycisk i kliknij ponownie.

Kliknij **Gotowe** i ustaw zakres obrotów. Jeśli na tarczy widzisz skalę **0–8** i oznaczenie **×1000**, ustaw **0–8000 RPM**. RevSync mierzy kąt wskazówki i zakłada równomierną skalę. Same cyfry na wyświetlaczu nie wystarczą.

### Pasek lub łuk

Wróć z powiększonego widoku do **Kalibracji** i wybierz typ wskaźnika.

| Typ | Jak ustawić |
| --- | --- |
| **Poziomy** lub **Pionowy** | Obejmij cały pasek z jak najmniejszą ilością tła. Ustaw **Minimum** i **Maksimum** na jego końcach. |
| **Łuk** | Zaznacz **Środek** okręgu, a potem początek i koniec łuku. Klikaj w połowie grubości wypełnienia. |

Wybierz **Kolor** i kliknij wypełniony fragment. Ustaw zakres RPM. Jeśli wskazanie maleje podczas dodawania gazu, użyj **Odwróć kierunek**.

## Profile kalibracji i RPM (.txt)

W zakładkach **Kalibracja** i **Ustawienia** znajdziesz dwa przyciski.

- **Zapisz .txt** — po zaznaczeniu licznika i ustawieniu skali zapisz profil pod własną nazwą, np. `Coupe-9000.txt`. Możesz wysłać ten plik znajomemu.
- **Wczytaj .txt** — wybierz profil, sprawdź podsumowanie i potwierdź zmianę. Jeśli chcesz zachować obecną kalibrację, najpierw zapisz ją do osobnego pliku.

Profil zawiera położenie licznika, tryb odczytu, środek i punkty skali, kierunek, kolor, tolerancję, czułość, tryb półprzezroczystego HUD i kontrolę widoczności z opcjonalnym wzorcem krawędzi. Przenosi też zakres RPM, referencyjne RPM aktywnej próbki, granice szybkości odtwarzania, wygładzanie i czas przetrzymania obrotów przy zmianie biegu.

Dźwięki, nazwy plików, ścieżki, źródło obrazu, głośność, tłumienie kabiny i limit FPS zostają na Twoim komputerze. **Przed importem wybierz dźwięk**, dla którego chcesz ustawić referencyjne RPM.

Najlepiej użyć tego samego układu HUD i rodzaju źródła obrazu co autor profilu. Pozycje są względne. Jeśli przy innej skali interfejsu licznik wypada poza zaznaczeniem, popraw obszar w zakładce **Kalibracja**. Zmiana już wybranego źródła resetuje obszar, więc wybierz je przed importem.

Plik to tekst UTF-8 w formacie JSON (do 32 KB). Błędne wartości i nieobsługiwane wersje profilu zostaną odrzucone przed zmianą ustawień.

## Jazda

### Zmiana biegu

Kiedy obroty szybko spadają, np. z 7000 do 4500 RPM, RevSync na moment utrzymuje poprzednią wysokość dźwięku, a potem płynnie przechodzi do nowej. Na pulpicie nadal widzisz aktualny odczyt. W **Jazda → Przetrzymanie obrotów** wybierz od 0 do 220 ms. Domyślna wartość to 95 ms, a 0 wyłącza efekt. Przejście po przetrzymaniu trwa 70 ms.

Program wnioskuje o zmianie biegu z kilku kolejnych pomiarów. Nie zna numeru biegu. Bardzo gwałtowne hamowanie lub skok błędnego odczytu mogą przypominać zmianę biegu.

### F6 · Dźwięk w kabinie

Po uruchomieniu RevSync słyszysz tryb **Na zewnątrz**. Naciśnij **F6**, aby przełączyć się na **Kabinę**. Silnik zabrzmi ciszej i łagodniej. Kolejne naciśnięcie F6 przywróci brzmienie zewnętrzne. Nie musisz zapisywać widoków z gry.

- Skrót działa globalnie, również po zminimalizowaniu RevSync. Przytrzymanie klawisza nie powtarza przełączenia. F6 zmienia tylko dźwięk, kamerę przełączasz w grze.
- Bieżący tryb sprawdzisz na pulpicie RevSync i w opisie ikony w zasobniku. Możesz go też zmienić przyciskiem na pulpicie lub w zakładce **Jazda**.
- Ustaw **Jazda → Tłumienie w kabinie** powyżej 0%, żeby usłyszeć różnicę. Efekt działa również w **Odsłuchu**.
- Jeśli Windows nie udostępnia F6, zamknij drugą kopię programu lub zwolnij skrót w innej aplikacji i wybierz **Jazda → Spróbuj ponownie**. Dopóki skrót jest zarejestrowany, inne programy mogą nie otrzymywać F6.

W obu trybach licznik musi być widoczny w skalibrowanym obszarze.

### Czy licznik nadal jest widoczny?

Opcja **Jazda → Kontrola licznika** domyślnie działa automatycznie. RevSync szuka stałych krawędzi w obszarze obrotomierza. Jeśli detektor myli tło z tarczą, przy widocznym liczniku kliknij **Kalibracja → Zapamiętaj licznik**. Wzorzec zostanie zachowany na następne uruchomienie. **Usuń wzorzec** przywraca automatyczne uczenie.

Po kilku kolejnych niedopasowaniach zobaczysz **Licznik niewidoczny** i dźwięk szybciej wygaśnie. Po powrocie licznika i wiarygodnych RPM synchronizacja wznowi się sama. Gdy nie ma wystarczająco dużo stałych detali, program polega na odczycie wskaźnika. Dla prostego paska bez ramki możesz wyłączyć kontrolę w zakładce **Jazda**.

## Biblioteka

Każde konto Windows ma własną bibliotekę. Możesz dodać wiele nagrań i przełączać je podczas jazdy. Bez wybranego nagrania możesz kalibrować licznik i odczytywać RPM w ciszy.

1. Wybierz **Biblioteka → Dodaj pliki**. Zaznacz kilka nagrań naraz lub przeciągnij je na okno aplikacji. Pierwszy poprawnie zaimportowany dźwięk stanie się aktywny.
2. Kliknij nazwę na liście, żeby zmienić silnik. Na pulpicie możesz użyć strzałek **◀ / ▶** obok nazwy lub wejść do biblioteki przez **Moje dźwięki**. Zmiana nagrania nie zatrzymuje przechwytywania obrazu.
3. Ustaw **Próbka · RPM** dla aktywnego nagrania. Jeśli silnik w nagraniu pracował przy 3500 RPM, wybierz 3500. RevSync zapamiętuje tę wartość oddzielnie dla każdego dźwięku.
4. Aby porównać nagrania bez gry, włącz **Odsłuch** i klikaj nazwy. Odsłuch przełącza aplikację z synchronizacji na odtwarzanie w oryginalnym tempie. Po zakończeniu odsłuchu kliknij **Start**, żeby wrócić do jazdy.

Wyszukiwarka filtruje nazwy i rozszerzenia plików. Wyczyść pole, aby znów zobaczyć wszystkie nagrania. Lista jest uporządkowana alfabetycznie i podzielona na strony.

### Jakie pliki dodać?

Najlepiej brzmi silnik pracujący na stałych obrotach. Unikaj nagrań z ciszą na początku lub końcu i zmianami biegów w środku pętli. RevSync obsługuje **WAV PCM, MP3 i OGG Vorbis**. Każdy plik może trwać od 0,1 do 120 sekund i musi mieć mniej niż 100 MB.

### Co dzieje się z plikami?

- RevSync kopiuje próbki do `%LOCALAPPDATA%\RevSync\sounds`. Usunięcie pliku źródłowego nie wpływa na odtwarzanie.
- Jeśli dwa różne nagrania mają tę samą nazwę, drugie dostanie numer, np. `V8 (2).wav`. Ponowny import identycznego pliku o tej samej nazwie wykorzysta istniejącą kopię.
- **Usuń** wymaga potwierdzenia i usuwa tylko kopię z biblioteki. Po usunięciu aktywnego nagrania odtwarzanie ustaje do czasu wybrania kolejnego pliku.
- Przy pierwszym uruchomieniu po aktualizacji z 1.1.x program kopiuje dotychczasowe nagranie do biblioteki. Poprzedni plik `sample.bin` pozostaje na dysku dla starszej wersji.

## Rozwiązywanie problemów

| Co się dzieje | Co sprawdzić |
| --- | --- |
| **Brak obrazu** | Przywróć okno gry i wybierz je ponownie w **Kalibracja → Źródło**. Sprawdź uprawnienia przechwytywania w Windows. Możesz też wybrać monitor. |
| **Brak odczytu RPM** | Otwórz **Diagnostykę**. Sprawdź, czy widać cały ruch wskaźnika. Po zmianie rozdzielczości lub układu licznika użyj **Zmień obszar**. |
| **Obroty skaczą, gdy zmienia się tło** | Włącz **Półprzezroczysty HUD**. Zacznij od czułości **65–75%** i tolerancji **30–45**. Pobierz kolor z wnętrza wskazówki. |
| **Dźwięk przerywa** | Włącz **Odsłuch**. Jeśli pętla brzmi płynnie, sprawdź podczas jazdy licznik **Zaniki sygnału** w diagnostyce. Jeśli rośnie, popraw zaznaczenie i kolor. |
| **Dźwięk reaguje za wolno** | Zmniejsz **Wygładzanie** na pulpicie. Gdy dźwięk drży przy stałych obrotach, zwiększ je o kilka milisekund. |
| **Po zmianie słuchawek nic nie słychać** | Sprawdź wyjście audio w Windows, a następnie kliknij **Stop** i **Start**. |
| **Słychać dwa silniki** | RevSync odtwarza dźwięk niezależnie od gry. Jeśli gra na to pozwala, ścisz jej własny silnik. |

### Jak działa półprzezroczysty HUD?

Ta opcja jest domyślnie włączona. RevSync porównuje odcienie, a przy tarczy sprawdza też kontrast wskazówki z tłem po obu stronach. Jeśli wskazówka całkowicie zleje się z tłem, odczyt może zaniknąć. Przy krótkiej przerwie program podtrzymuje ostatnią wartość przez 320 ms, a następnie płynnie wycisza dźwięk przez 280 ms.

<details>
<summary>Jak czytać diagnostykę?</summary>

- **Surowe RPM** pokazuje wynik analizy obrazu. **Wygładzone RPM** steruje odtwarzaniem.
- **Wiarygodność** opisuje dopasowanie pikseli do wskaźnika. Nie jest procentową gwarancją poprawności.
- **Zaniki sygnału** liczą utraty odczytu prowadzące do wyciszenia. Przy rozpoznanym zniknięciu licznika wyciszenie następuje szybciej.
- **Spóźnione wywołania audio** pomagają odróżnić problem z obsługą urządzenia od utraty obrazu. Pojedyncze opóźnienie może być niesłyszalne.
- **FPS** dotyczy klatek analizowanych przez RevSync. Czas analizy obejmuje pobranie wycinka i obliczenia, bez opóźnienia gry i urządzenia audio.

</details>

## Prywatność

RevSync korzysta z mechanizmu przechwytywania obrazu w Windows. Do odczytu RPM używa obszaru obrotomierza. W konfiguracji może zapisać wzorzec krawędzi licznika. Nie zapisuje nagrań, nie przesyła obrazu do internetu, nie odczytuje pamięci Roblox i nie modyfikuje plików gry.

Ustawienia i biblioteka nagrań znajdują się w `%LOCALAPPDATA%\RevSync`. Aby otworzyć ten folder, wklej ścieżkę w pasek adresu Eksploratora plików.

## Budowanie ze źródeł

<details>
<summary>Instrukcja dla programistów i tworzenie paczki ZIP</summary>

Projekt korzysta z Rust i GPUI. Przygotuj Rust stable dla `x86_64-pc-windows-msvc` z rustfmt i Clippy, Visual Studio Build Tools z obsługą aplikacji klasycznych w C++ oraz Windows SDK z `rc.exe` i `fxc.exe`. Pierwsze pobranie zależności Cargo wymaga internetu.

W PowerShell, w katalogu z głównym plikiem `Cargo.toml`, uruchom

```powershell
cargo fmt --all --check
cargo clippy --locked --workspace --release --all-targets
cargo test --locked --workspace --release
.\scripts\build.ps1
```

Skrypt zapisze program w `dist\RevSync.exe`. Aby zbudować program i spakować go z README do archiwum dla Windows, uruchom

```powershell
.\scripts\release.ps1
```

Archiwum znajdziesz w `dist`. Skrypt pobiera numer wersji z głównego manifestu i nie publikuje plików w sieci.

Testy obrazu i audio wymagają otwartego okna RevSync i dostępnego wyjścia audio. Test skrótu wykonaj osobno po zamknięciu RevSync, gdy klawisz F6 jest dostępny. Test obrazu pobiera wycinek okna RevSync, a test audio wysyła ciszę.

```powershell
cargo test --release -p capture -p audio-engine -- --ignored --nocapture
# Po zamknięciu aplikacji
cargo test --release -p ui -- --ignored --nocapture
```

</details>
