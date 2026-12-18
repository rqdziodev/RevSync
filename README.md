# RevSync

Natywna aplikacja dla Windows x64. Odczytuje kolorowy wskaźnik z obrazu okna lub monitora przez Windows Graphics Capture. Nie otwiera procesu gry, nie modyfikuje Roblox i nie zapisuje klatek. Po zbudowaniu działa offline.

## Uruchomienie

Rozpakuj archiwum wydania i uruchom `RevSync.exe`. Po lokalnej kompilacji otwórz `dist\RevSync.exe`. Wymagany jest Windows 10 z obsługą przechwytywania okien przez WGC (zalecany 22H2) lub Windows 11, działający sterownik graficzny i wyjście audio. Uruchom Roblox w oknie lub w trybie bez ramek. Nie minimalizuj gry, bo może przestać odświeżać obraz.

1. W RevSync otwórz **Kalibracja → Źródło** i wybierz konkretne okno gry. Wybór uruchomi przechwytywanie. Jeśli wybierzesz monitor, przesuń RevSync poza obrotomierz. Windows może zaznaczyć przechwytywane okno ramką. Przy odmowie dostępu sprawdź ustawienia prywatności systemu.
2. Wybierz **Powiększ i zaznacz**. Przeciągnij ramkę lub kliknij dwa przeciwległe narożniki obrotomierza. Prawy przycisk anuluje rozpoczęte zaznaczenie. Obejmij całą drogę wskaźnika. Dla paska ogranicz tło do minimum. Do zmiany zaznaczenia służy **Zmień obszar**.
3. Wybierz typ. Paski domyślnie rosną w prawo lub w górę. Dla wskazówki i łuku kliknij **Środek** i zaznacz oś obrotu. Użyj **Minimum** i **Maksimum**, klikając odpowiednie punkty na skali (zielony i pomarańczowy znacznik). Dla łuku klikaj środek grubości segmentu. Domyślnie skala biegnie zgodnie z ruchem zegara. **Odwróć kierunek** zmienia przebieg łuku lub zamienia końce paska.
4. Wybierz **Kolor** i kliknij widoczne wypełnienie lub wskazówkę. Ustaw rzeczywiste wartości krańcowe RPM. W trybie adaptacyjnym tolerancja reguluje zakres odcieni. Po jego wyłączeniu określa dopuszczalną różnicę w każdym kanale RGB. Większa czułość wymaga mniej zgodnych pikseli. Gdy odczyt skacze, zawęź obszar lub zmniejsz tolerancję. Po zmianie geometrii HUD ponów kalibrację.
5. Sprawdź odczyt przy różnych obrotach. Wybierz **Zapisz i wróć**. Ustawienia są też zapisywane automatycznie. **Stop** zwalnia źródło i wycisza dźwięk. **Start** łączy ponownie. Jeśli zmienił się tytuł okna, wybierz źródło ponownie.
6. Zminimalizuj RevSync. Kliknięcie ikony w zasobniku przywraca okno. Zamknięcie okna kończy pracę. Po uruchomieniu programu przechwytywanie wymaga działania użytkownika.

## Klasyczny obrotomierz analogowy

Zaznacz całą tarczę, łącznie z osią. W powiększonym widoku wybierz **Tarcza** i **Zamroź obraz**. Zatrzymuje to wyłącznie podgląd. Kliknij oś wskazówki. Program po każdym kliknięciu przejdzie do kolejnego punktu. Kliknij pierwszą i ostatnią kreskę podziałki. Biały łuk powinien przebiegać wzdłuż skali. W razie potrzeby wybierz **Odwróć kierunek**. Przykładowo dla tarczy 0–8 z mnożnikiem ×1000 ustaw 0 i 8000 RPM. Użyj **Kolor**, aby kliknąć środek widocznego ramienia wskazówki. Przy pobieraniu koloru tolerancja poniżej 12 zostanie ustawiona na 45. Każdy punkt można poprawić po wybraniu jego przycisku. Wybierz **Gotowe**, sprawdź zakres RPM i kliknij **Zapisz i wróć**. Program mierzy kąt według równomiernej skali, więc cyfry nie są potrzebne. Same kreski przy brzegu nie wystarczą do wykrycia. Jeżeli wskazówka jest widoczna wyłącznie przy zewnętrznym brzegu, ustaw punkty skrajne bliżej jej toru i sprawdź odczyt.

## Półprzezroczysty licznik

Opcja **Półprzezroczysty HUD** w kalibracji i ustawieniach domyślnie działa również przy wczytaniu konfiguracji z wcześniejszych wersji. RevSync porównuje odcień, a dla tarczy także kontrast wskazówki z tłem po obu stronach. WGC przekazuje obraz po połączeniu warstw gry. Całkowicie niewidocznej wskazówki nie da się odzyskać. Jeśli łapane są też fragmenty tła, spróbuj czułości 65–75% i tolerancji 30–45. Możesz wyłączyć tryb adaptacyjny dla jednolitego, nieprzezroczystego wskaźnika.

## Dźwięk

W ustawieniach wybierz **Importuj dźwięk** lub upuść plik na okno. Obsługiwane są WAV PCM, MP3 i OGG Vorbis, od 0,1 do 120 sekund, poniżej 100 MB. Dekoder miksuje kanały do mono. Używaj równej próbki bez ciszy i zmiany obrotów. Ustaw RPM odpowiadające nagraniu. **Odsłuch** zapętla próbkę w oryginalnym tempie. Import, odsłuch i usunięcie własnego pliku zatrzymują synchronizację. Wznów ją przyciskiem **Start**.

Program przechowuje jedną kopię w `%LOCALAPPDATA%\RevSync\sample.bin` i konfigurację w `settings.json`. Usunięcie własnej próbki przywraca proceduralny dźwięk R4 (3000 RPM). Po zmianie urządzenia wyjściowego zatrzymaj i uruchom synchronizację.

## Diagnostyka i ograniczenia

Pasek i łuk muszą tworzyć w przybliżeniu ciągłe wypełnienie od minimum. Całkowicie pusty pasek, wielokolorowe strefy, zmienny kolor, przezroczysty HUD i inne elementy o tym samym kolorze mogą powodować utratę lub błędny odczyt. Wskaźnik powinien mieć wyraźny kontrast. Przy utracie odczytu ostatnia wartość pozostaje aktywna przez 320 ms. Następnie głośność docelowa spada płynnie do zera przez 280 ms. W diagnostyce licznik zaników oznacza przerwy trwające co najmniej 600 ms. Licznik spóźnionych wywołań audio rośnie, gdy odstęp przekracza dwukrotny czas poprzedniego bufora plus 5 ms. Samo opóźnienie nie potwierdza słyszalnej przerwy. Wiarygodność to miara pokrycia kolorem, nie prawdopodobieństwo poprawności.

FPS opisuje klatki odebrane do analizy. Przed wyborem obszaru podgląd pełnego ekranu jest ograniczony do około 12 FPS. Dla wycinka limit dotyczy klatek dostarczanych przez Windows. Czas w diagnostyce obejmuje kopiowanie wycinka i analizę od wejścia do callbacku WGC. Nie obejmuje opóźnienia gry, kompozytora ani buforów urządzenia audio. 60–120 FPS i reakcja poniżej 50 ms są celami do pomiaru na sprzęcie docelowym.

## Budowanie

Zainstaluj Rust stable x86_64-pc-windows-msvc z rustfmt i Clippy, Visual Studio Build Tools z obsługą C++ dla desktopu oraz Windows SDK z rc.exe i fxc.exe. Pierwsze pobranie zależności Cargo wymaga internetu. W PowerShell w katalogu projektu wykonaj

```powershell
cargo fmt --all --check
cargo clippy --locked --workspace --release --all-targets
cargo test --locked --workspace --release
.\scripts\build.ps1
```

Skrypt kopiuje plik z osadzoną ikoną do `dist\RevSync.exe`. Dystrybucja nie wymaga Rust ani osobnych zasobów audio. Dodatkowe testy sprzętowe uruchamia się przez `cargo test --release --workspace -- --ignored --nocapture` przy otwartym oknie RevSync i dostępnym wyjściu dźwiękowym. Test okna pobiera wycinek samego RevSync. Test audio wysyła ciszę.

## Wydanie na GitHub

W katalogu z głównym plikiem `Cargo.toml` uruchom w PowerShell

```powershell
.\scripts\release.ps1
```

Skrypt odczytuje wersję z głównego manifestu, buduje zoptymalizowany plik EXE i tworzy w `dist` archiwum z programem i instrukcją. Dla wersji 1.0.3 wynikiem jest `dist\RevSync-v1.0.3-windows-x64.zip`.

Do repozytorium dodaj rozpakowane źródła razem z `Cargo.lock` i `.gitignore`. W katalogu głównym repozytorium powinny znajdować się `Cargo.toml` i `README.md`. Do wydania o tagu `v1.0.3` dołącz ZIP dla Windows. Skrypt nie publikuje plików w sieci.

## Moduły

- **capture** obsługuje WGC i pojedynczy wymieniany bufor najnowszej klatki.
- **rpm-detector** próbkuje przekroje pasków, promienie i łuki. Filtr uwzględnia odstęp między klatkami, potwierdza duże skoki i szybciej reaguje na spadki.
- **engine-core** steruje sesją, analizą, importem oraz zapisem ustawień.
- **audio-engine** dekoduje próbki i przez ringbuf przekazuje parametry do callbacku CPAL. Szybkość wynosi RPM / RPM próbki w zadanych granicach.
- **config** waliduje i zapisuje JSON. **ui** odpowiada za GPUI i zasobnik.
