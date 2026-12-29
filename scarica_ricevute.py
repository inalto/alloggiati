#!/usr/bin/env python3
"""Scarica le ricevute PDF da Alloggiati Web (Polizia di Stato).

Usa il web service ufficiale. Non richiede librerie esterne (Python 3.9+).

    python3 scarica_ricevute.py
    python3 scarica_ricevute.py --cartella ~/Documents/Ricevute
    python3 scarica_ricevute.py --giorni 7

Utente, password e WSKEY vengono chiesti all'avvio. In alternativa si possono
impostare le variabili ALLOGGIATI_UTENTE, ALLOGGIATI_PASSWORD, ALLOGGIATI_WSKEY.

Il servizio fornisce solo gli ultimi 30 giorni, escluso oggi. I file già
scaricati vengono saltati, quindi lo script si può rilanciare quando si vuole.
"""

import argparse
import base64
import binascii
import getpass
import os
import re
import ssl
import sys
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
from datetime import date, timedelta
from pathlib import Path
from xml.sax.saxutils import escape

URL = "https://alloggiatiweb.poliziadistato.it/service/service.asmx"
NAMESPACE = "AlloggiatiService"
MAX_GIORNI = 30
TENTATIVI = 3
PAUSA = 0.5  # secondi tra una richiesta e l'altra


class ErroreServizio(Exception):
    """Il servizio ha risposto, ma con un errore."""


class ErroreRete(Exception):
    """Il servizio non è raggiungibile o la risposta non è leggibile."""


def contesto_ssl():
    ctx = ssl.create_default_context()
    # Il Python di python.org su Mac può non avere i certificati installati:
    # in quel caso si usano quelli di macOS.
    if not ctx.cert_store_stats()["x509_ca"] and os.path.exists("/etc/ssl/cert.pem"):
        ctx.load_verify_locations("/etc/ssl/cert.pem")
    return ctx


def testo(radice, nome):
    """Testo del primo elemento con quel nome, ignorando il namespace."""
    for el in radice.iter():
        if el.tag.rsplit("}", 1)[-1].lower() == nome.lower():
            return (el.text or "").strip()
    return ""


def messaggio_errore(radice):
    parti = [testo(radice, n) for n in ("ErroreCod", "ErroreDes", "ErroreDettaglio")]
    return " - ".join(p for p in parti if p)


def chiama(metodo, parametri, ctx):
    campi = "".join(f"<{k}>{escape(v)}</{k}>" for k, v in parametri.items())
    busta = (
        '<?xml version="1.0" encoding="utf-8"?>'
        '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">'
        f'<soap:Body><{metodo} xmlns="{NAMESPACE}">{campi}</{metodo}></soap:Body>'
        "</soap:Envelope>"
    ).encode("utf-8")
    richiesta = urllib.request.Request(
        URL,
        data=busta,
        headers={
            "Content-Type": "text/xml; charset=utf-8",
            "SOAPAction": f'"{NAMESPACE}/{metodo}"',
        },
    )

    for tentativo in range(1, TENTATIVI + 1):
        try:
            with urllib.request.urlopen(richiesta, timeout=60, context=ctx) as r:
                corpo = r.read()
            break
        except urllib.error.HTTPError as e:
            # Gli errori SOAP arrivano come HTTP 500 con il dettaglio nel corpo.
            try:
                fault = testo(ET.fromstring(e.read()), "faultstring")
            except ET.ParseError:
                fault = ""
            if fault:
                raise ErroreServizio(fault) from e
            errore = f"HTTP {e.code}"
            if e.code < 500:
                raise ErroreRete(errore) from e
        except OSError as e:  # comprende URLError e timeout
            errore = str(getattr(e, "reason", e))
        if tentativo == TENTATIVI:
            raise ErroreRete(errore)
        time.sleep(2 * tentativo)

    try:
        return ET.fromstring(corpo)
    except ET.ParseError as e:
        raise ErroreRete("risposta non valida dal servizio") from e


def genera_token(utente, password, wskey, ctx):
    risposta = chiama(
        "GenerateToken",
        {"Utente": utente, "Password": password, "WsKey": wskey},
        ctx,
    )
    token = testo(risposta, "token")
    if not token:
        raise ErroreServizio(messaggio_errore(risposta) or "nessun token ricevuto")
    return token


def scarica_ricevuta(utente, token, giorno, ctx):
    risposta = chiama(
        "Ricevuta",
        {"Utente": utente, "token": token, "Data": f"{giorno.isoformat()}T00:00:00"},
        ctx,
    )
    contenuto = testo(risposta, "PDF")
    if not contenuto:
        raise ErroreServizio(messaggio_errore(risposta) or "nessuna ricevuta")
    try:
        pdf = base64.b64decode(contenuto)
    except binascii.Error as e:
        raise ErroreRete("PDF danneggiato") from e
    if b"%PDF" not in pdf[:1024]:
        raise ErroreRete("il file ricevuto non è un PDF")
    return pdf


def salva(percorso, dati):
    # File temporaneo + rinomina: un'interruzione non lascia PDF a metà.
    temporaneo = percorso.with_suffix(".parziale")
    temporaneo.write_bytes(dati)
    temporaneo.replace(percorso)


def numero_giorni(valore):
    n = int(valore)
    if not 1 <= n <= MAX_GIORNI:
        raise argparse.ArgumentTypeError(f"deve essere tra 1 e {MAX_GIORNI}")
    return n


def main():
    p = argparse.ArgumentParser(description="Scarica le ricevute da Alloggiati Web.")
    p.add_argument("--cartella", type=Path, default=Path("~/Downloads/Ricevute Alloggiati"),
                   help="dove salvare i PDF (predefinita: %(default)s)")
    p.add_argument("--giorni", type=numero_giorni, default=MAX_GIORNI,
                   help="quanti giorni indietro (1-30, predefinito: 30)")
    args = p.parse_args()

    utente = os.environ.get("ALLOGGIATI_UTENTE") or input("Utente: ").strip()
    password = os.environ.get("ALLOGGIATI_PASSWORD") or getpass.getpass("Password (non appare): ")
    wskey = os.environ.get("ALLOGGIATI_WSKEY") or getpass.getpass("WSKEY (non appare): ").strip()
    if not (utente and password and wskey):
        print("Servono utente, password e WSKEY.", file=sys.stderr)
        return 1

    ctx = contesto_ssl()
    try:
        token = genera_token(utente, password, wskey, ctx)
    except (ErroreServizio, ErroreRete) as e:
        print(f"Accesso non riuscito: {e}", file=sys.stderr)
        return 1

    cartella = args.cartella.expanduser()
    cartella.mkdir(parents=True, exist_ok=True)
    prefisso = re.sub(r"[^A-Za-z0-9_-]", "_", utente)

    nuove = presenti = senza = errori = 0
    oggi = date.today()
    for indietro in range(args.giorni, 0, -1):
        giorno = oggi - timedelta(days=indietro)
        file = cartella / f"{prefisso}_{giorno.isoformat()}.pdf"
        if file.exists():
            presenti += 1
            print(f"{giorno:%d/%m/%Y}  già presente")
            continue
        try:
            salva(file, scarica_ricevuta(utente, token, giorno, ctx))
            nuove += 1
            print(f"{giorno:%d/%m/%Y}  scaricata")
        except ErroreServizio as e:
            # Succede nei giorni senza invii: si mostra il messaggio del servizio.
            senza += 1
            print(f"{giorno:%d/%m/%Y}  non disponibile ({e})")
        except ErroreRete as e:
            errori += 1
            print(f"{giorno:%d/%m/%Y}  ERRORE: {e}")
        time.sleep(PAUSA)

    print(f"\nScaricate: {nuove}  Già presenti: {presenti}  "
          f"Non disponibili: {senza}  Errori: {errori}")
    print(f"Cartella: {cartella}")
    return 1 if errori else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit("\nInterrotto.")
