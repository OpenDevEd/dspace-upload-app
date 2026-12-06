#!/usr/bin/env python3
"""Take the screenshots for the user manual by driving the app through WebDriver.

    scripts/manual/screenshots.py APP_BINARY FILES_FOLDER OUT_DIR [LANG]

LANG is en (default) or fr: the app is switched to that language first, and each
screenshot's name ends in -en or -fr (01-consent-en.png). Each run needs a fresh profile
and files that are not yet in the sandbox collection (make-manual.sh does both).

Needs tauri-driver on PATH (or $TAURI_DRIVER) and WebKitWebDriver, and runs the app on
the display in $DISPLAY (use xvfb-run for an invisible one; see make-manual.sh). The app
must run with a throwaway profile (XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME set by
the caller), so that no real login or setting can appear in a screenshot.

It logs in to the public DSpace sandbox (sandbox.dspace.org) with its published demo
account, uploads the files in FILES_FOLDER to the first collection, and runs a Crossref
Check (which changes nothing). It answers No to telemetry and never registers a DOI.
"""
import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

DRIVER = "http://127.0.0.1:4444"
# the texts the script looks for, as the app shows them in each language
T = {
    "en": dict(no="No, thanks", login="Log in", email="Email", password="Password", to_upload="to upload",
               start="Start upload", finished="Finished", tab_login="Login", logout="Log out", tab_doi="Crossref DOI",
               check="Check", stop="Stop", save="Save", whole="whole", prefix="DOI prefix", stem="Start of the DOI suffix",
               cr_user="Crossref username", cr_password="Crossref password", depositor="Depositor name",
               dep_email="Depositor email", institution="Institution", depositor_value="University Library"),
    "fr": dict(no="Non, merci", login="Se connecter", email="Adresse e-mail", password="Mot de passe", to_upload="à téléverser",
               start="Démarrer le téléversement", finished="Terminé", tab_login="Connexion", logout="Se déconnecter",
               tab_doi="DOI Crossref", check="Vérifier", stop="Arrêter", save="Enregistrer les réglages", whole="tout le dépôt",
               prefix="Préfixe DOI", stem="Début du suffixe DOI", cr_user="Nom d’utilisateur Crossref",
               cr_password="Mot de passe Crossref", depositor="Nom du déposant", dep_email="E-mail du déposant",
               institution="Établissement", depositor_value="Bibliothèque universitaire"),
}

SANDBOX = {"base": "https://sandbox.dspace.org", "user": "dspacedemo+admin@gmail.com", "password": "dspace"}


def call(method, path, body=None, timeout=120):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(DRIVER + path, data=data, method=method, headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.loads(r.read() or b"{}").get("value")
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path}: HTTP {e.code} {e.read()[:400]!r}") from None


class App:
    def __init__(self, binary, args):
        caps = {"capabilities": {"alwaysMatch": {"tauri:options": {"application": binary, "args": args}}}}
        self.sid = call("POST", "/session", caps, timeout=180)["sessionId"]

    def s(self, method, path, body=None, timeout=120):
        return call(method, f"/session/{self.sid}{path}", body, timeout)

    def find(self, xpath, wait=30):
        end = time.time() + wait
        while True:
            try:
                els = self.s("POST", "/elements", {"using": "xpath", "value": xpath})
                for e in els or []:
                    eid = list(e.values())[0]
                    if self.s("GET", f"/element/{eid}/displayed"):
                        return eid
            except RuntimeError:
                pass
            if time.time() > end:
                raise RuntimeError(f"not found: {xpath}")
            time.sleep(0.5)

    def click(self, xpath, wait=30):
        self.s("POST", f"/element/{self.find(xpath, wait)}/click", {})
        time.sleep(0.6)

    def type(self, xpath, text):
        eid = self.find(xpath)
        self.s("POST", f"/element/{eid}/clear", {})
        self.s("POST", f"/element/{eid}/value", {"text": text})

    def js(self, script, *args):
        return self.s("POST", "/execute/sync", {"script": script, "args": list(args)})

    def shot(self, out, name):
        # no typing focus in the picture: a focused field has a red outline that looks like an error
        self.js("if (document.activeElement) document.activeElement.blur();")
        time.sleep(0.8)
        png = base64.b64decode(self.s("GET", "/screenshot"))
        path = os.path.join(out, name)
        with open(path, "wb") as f:
            f.write(png)
        print("saved", path)

    def shot_element(self, out, name, selector_js):
        """Only one element (say, a results box): a screenshot of the window, cut to the element.
        selector_js is JavaScript that returns the element. (WebKitWebDriver's own element
        screenshot comes back black.)"""
        self.js("if (document.activeElement) document.activeElement.blur();")
        time.sleep(0.8)
        r = self.js(f"const e = {selector_js}; e.scrollIntoView({{block: 'start'}}); const b = e.getBoundingClientRect();"
                    "return [b.x, b.y, b.width, b.height, window.devicePixelRatio || 1];")
        time.sleep(0.5)
        x, y, w, h, k = r
        path = os.path.join(out, name)
        with open(path, "wb") as f:
            f.write(base64.b64decode(self.s("GET", "/screenshot")))
        m = 12  # a margin of the window's background around the box
        crop = f"{int((w + 2*m) * k)}x{int((h + 2*m) * k)}+{max(0, int((x - m) * k))}+{max(0, int((y - m) * k))}"
        subprocess.run(["convert", path, "-crop", crop, "+repage", path], check=True)
        print("saved", path)

    def quit(self):
        try:
            self.s("DELETE", "")
        except Exception:
            pass


def button(text):
    return f"//button[normalize-space()='{text}']"


def label_input(label_start, tag="input"):
    return f"//label[starts-with(normalize-space(), '{label_start}')]//{tag}"


def main():
    if len(sys.argv) not in (4, 5):
        sys.exit(__doc__)
    binary, files, out = (os.path.abspath(a) for a in sys.argv[1:4])
    lang = sys.argv[4] if len(sys.argv) == 5 else "en"
    if lang not in T:
        sys.exit(f"LANG must be one of {', '.join(T)}")
    os.makedirs(out, exist_ok=True)
    driver = subprocess.Popen([os.environ.get("TAURI_DRIVER", "tauri-driver"), "--native-driver", "/usr/bin/WebKitWebDriver"])
    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(DRIVER + "/status", timeout=2)
                break
            except Exception:
                time.sleep(0.5)
        app = App(binary, ["--folder", files])
        try:
            run(app, out, lang)
        finally:
            app.quit()
    finally:
        driver.terminate()


def set_lang(app, code):
    app.js(f"const s = document.querySelector('select.lang'); s.value = '{code}'; s.dispatchEvent(new Event('change', {{bubbles: true}}));")
    time.sleep(0.6)


def run(app, out, lang):
    t = T[lang]
    shot = lambda name: app.shot(out, f"{name}-{lang}.png")
    # tall enough that no tab scrolls: a scroll bar would cover the right edge of the content
    app.s("POST", "/window/rect", {"width": 860, "height": 2000})

    # first start: the telemetry question (the language menu is already there); the manual's run answers No
    app.find("//select[contains(@class,'lang')]", wait=60)
    set_lang(app, lang)
    app.find(button(t["no"]), wait=30)
    shot("01-consent")
    app.click(button(t["no"]))

    # Login tab
    app.find(button(t["login"]))
    app.type("//input[@id='repo']", SANDBOX["base"])
    app.type(label_input(t["email"]), SANDBOX["user"])
    app.type(label_input(t["password"]), SANDBOX["password"])
    shot("02-login")

    if lang == "en":
        # the same tab in Arabic, to show the right-to-left layout
        set_lang(app, "ar")
        app.shot(out, "03-login-arabic.png")
        set_lang(app, "en")

    app.click(button(t["login"]))
    # after login the app goes to the Upload tab
    app.find(f"//*[contains(normalize-space(), '{t['to_upload']}')]", wait=120)
    shot("04-upload-ready")

    app.click(button(t["start"]))
    app.find(f"//p[contains(@class,'message')][contains(normalize-space(), '{t['finished']}')]", wait=600)
    shot("05-upload-finished")

    app.click(button(t["tab_login"]))
    app.find(button(t["logout"]))
    shot("06-logged-in")

    # Crossref DOI tab: example settings (fictitious), then a Check, which changes nothing
    app.click(button(t["tab_doi"]))
    app.find(button(t["check"]))
    app.type(label_input(t["prefix"]), "10.12345")
    app.type(label_input(t["stem"]), "ubgsm")
    app.type(label_input(t["cr_user"]), "library@example.org/exrole")
    app.type(label_input(t["cr_password"]), "example")
    app.type(label_input(t["depositor"]), t["depositor_value"])
    app.type(label_input(t["dep_email"]), "library@example.org")
    app.type(label_input(t["institution"]), "Université du Burundi")
    app.click(button(t["save"]))
    shot("07-crossref-settings")

    # the collection uploaded to (the first one), all items
    app.js("const s = [...document.querySelectorAll('select')].find(x => [...x.options].some(o => o.value === '' && o.text.includes(arguments[0])));"
           "s.selectedIndex = 1; s.dispatchEvent(new Event('change', {bubbles: true}));", t["whole"])
    app.click(button(t["check"]))
    # wait for the Check to finish, or stop it once enough lines are listed
    end = time.time() + 300
    while time.time() < end:
        if app.js("return !![...document.querySelectorAll('button')].find(b => b.textContent.trim() === arguments[0])", t["check"]):
            break
        if app.js("return document.querySelectorAll('ul.log li').length") >= 12:
            app.click(button(t["stop"]))
            app.find(button(t["check"]), wait=120)
            break
        time.sleep(2)
    # the results box only: the settings above it are in the previous screenshot
    app.shot_element(out, f"08-crossref-check-{lang}.png", "[...document.querySelectorAll('section')].find(s => s.querySelector('ul.log'))")


if __name__ == "__main__":
    main()
