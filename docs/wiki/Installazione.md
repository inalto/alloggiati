# Installazione

Scarica l'app solo dalla pagina ufficiale del progetto: <https://github.com/inalto/alloggiati/releases/latest>

I file sono nella sezione **Assets**, in fondo alla versione. Il numero nel nome cambia a ogni versione.

| Il tuo dispositivo | File da scaricare |
|---|---|
| Windows | quello che finisce con `-setup.exe` (in alternativa `.msi`) |
| Mac con processore Apple (M1 e successivi) | `.dmg` con `aarch64` nel nome |
| Mac con processore Intel | `.dmg` con `x64` nel nome |
| Linux, la maggior parte delle distribuzioni recenti | `.AppImage` |
| Debian, Ubuntu e derivate | `.deb` |
| Fedora, openSUSE e derivate | `.rpm` |
| Android | `.apk` |
| iPhone | vedi la sezione iPhone più sotto |

I file per Linux sono solo per computer a 64 bit Intel o AMD (x86_64), non per ARM (per esempio Raspberry Pi). Sulle distribuzioni più vecchie di Ubuntu 22.04 potrebbero non funzionare.

Ignora i file che finiscono con `.sig` o `.app.tar.gz` e il file `latest.json`: servono agli aggiornamenti automatici. Se manca il file per il tuo sistema, la versione potrebbe essere appena uscita: i file vengono aggiunti uno alla volta.

## Windows

1. Scarica il file `-setup.exe` e aprilo.
2. Può comparire la finestra blu **"PC protetto da Windows"** (SmartScreen). Succede perché l'installatore non è firmato con un certificato riconosciuto da Windows.
3. Se il file viene dalla pagina indicata sopra, premi **Ulteriori informazioni** e poi **Esegui comunque**.
4. Segui l'installazione e apri **Alloggiati** dal menu Start.

Usa un solo tipo di installatore: `.exe` oppure `.msi`, non entrambi.

## macOS

Per sapere che processore hai, apri il menu Apple e scegli **Informazioni su questo Mac**.

1. Scarica il `.dmg` adatto e aprilo.
2. Trascina **Alloggiati** nella cartella **Applicazioni**.
3. Apri l'app. macOS la blocca, perché non è notarizzata da Apple. Chiudi l'avviso senza spostare l'app nel Cestino.
4. Apri **Impostazioni di Sistema**, poi **Privacy e sicurezza**.
5. Scorri fino al messaggio su Alloggiati e premi **Apri comunque**. Conferma con la password del Mac.

## Linux

**AppImage** (si aggiorna dall'app):

1. Scarica il file `.AppImage`.
2. Rendilo eseguibile: tasto destro, **Proprietà**, permesso di esecuzione. Oppure, dal terminale: `chmod +x Alloggiati*.AppImage`.
3. Aprilo con un doppio clic. Se non parte, su alcune distribuzioni va installato il supporto FUSE.

**Pacchetti `.deb` e `.rpm`** (si aggiornano a mano). Dalla cartella in cui hai scaricato il file:

```sh
sudo apt install ./Alloggiati*.deb     # Debian, Ubuntu
sudo dnf install ./Alloggiati*.rpm     # Fedora
```

L'app salva password e WSKEY nel portachiavi del sistema (Secret Service, per esempio GNOME Keyring). Se il portachiavi manca o è bloccato, le credenziali non si possono salvare.

## Android

L'app non è sul Play Store: si installa dal file APK.

1. Apri la pagina dei download dal telefono e scarica il file `.apk`.
2. Apri il file scaricato.
3. Android avvisa che l'app viene da un'origine sconosciuta. Premi **Impostazioni** e consenti l'installazione per il browser che stai usando. I nomi delle voci cambiano da un telefono all'altro.
4. Torna indietro e premi **Installa**.
5. A installazione finita puoi togliere il permesso al browser.

Serve Android 7 o successivo. L'app non si aggiorna da sola: vedi [[Aggiornamenti|Aggiornamenti]].

## iPhone

Al momento **non c'è un modo semplice** per installare l'app su iPhone:

- **TestFlight**, la via prevista, non è ancora attivo.
- Il file `.ipa` della pagina dei download **non è firmato**: l'iPhone lo rifiuta così com'è. È per chi sa firmarlo con un proprio certificato Apple.

Se non sai cosa significa, usa l'app su un computer o su un telefono Android. Serve iOS 15 o successivo.

## Dopo l'installazione

Continua con [[Primo avvio|Primo-avvio]].
