#!/usr/bin/env python3
"""Take the screenshots for the user manual by driving the app through WebDriver.

    scripts/manual/screenshots.py APP_BINARY FILES_FOLDER OUT_DIR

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
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    binary, files, out = (os.path.abspath(a) for a in sys.argv[1:])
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
            run(app, out)
        finally:
            app.quit()
    finally:
        driver.terminate()


def run(app, out):
    app.s("POST", "/window/rect", {"width": 860, "height": 1000})

    # first start: the telemetry question; the manual's run answers No
    app.find(button("No, thanks"), wait=60)
    app.shot(out, "01-consent.png")
    app.click(button("No, thanks"))

    # Login tab
    app.find(button("Log in"))
    app.type("//input[@id='repo']", SANDBOX["base"])
    app.type(label_input("Email"), SANDBOX["user"])
    app.type(label_input("Password"), SANDBOX["password"])
    app.shot(out, "02-login.png")

    # the same tab in Arabic, to show the right-to-left layout
    app.js("const s = document.querySelector('select.lang'); s.value = 'ar'; s.dispatchEvent(new Event('change', {bubbles: true}));")
    app.shot(out, "03-login-arabic.png")
    app.js("const s = document.querySelector('select.lang'); s.value = 'en'; s.dispatchEvent(new Event('change', {bubbles: true}));")
    time.sleep(0.5)

    app.click(button("Log in"))
    # after login the app goes to the Upload tab
    app.find("//*[contains(normalize-space(), 'to upload')]", wait=120)
    app.shot(out, "04-upload-ready.png")

    app.click(button("Start upload"))
    app.find("//p[contains(@class,'message')][contains(normalize-space(), 'Finished')]", wait=600)
    app.shot(out, "05-upload-finished.png")

    app.click(button("Login"))
    app.find(button("Log out"))
    app.shot(out, "06-logged-in.png")

    # Crossref DOI tab: example settings (fictitious), then a Check, which changes nothing
    app.click(button("Crossref DOI"))
    app.find(button("Check"))
    if not app.js("return document.querySelector('details').open"):
        app.click("//summary")
    app.type(label_input("DOI prefix"), "10.12345")
    app.type(label_input("Start of the DOI suffix"), "ubgsm")
    app.type(label_input("Crossref username"), "library@example.org/exrole")
    app.type(label_input("Crossref password"), "example")
    app.type(label_input("Depositor name"), "University Library")
    app.type(label_input("Depositor email"), "library@example.org")
    app.type(label_input("Institution"), "Université du Burundi")
    app.click(button("Save"))
    app.shot(out, "07-crossref-settings.png")
    app.click("//summary")  # fold the settings away

    # the collection uploaded to (the first one), all items
    app.js("const s = [...document.querySelectorAll('select')].find(x => [...x.options].some(o => o.value === '' && o.text.includes('whole')));"
           "s.selectedIndex = 1; s.dispatchEvent(new Event('change', {bubbles: true}));")
    app.click(button("Check"))
    # wait for the Check to finish, or stop it once enough lines are listed
    end = time.time() + 300
    while time.time() < end:
        if app.js("return !![...document.querySelectorAll('button')].find(b => b.textContent.trim() === 'Check')"):
            break
        if app.js("return document.querySelectorAll('ul.log li').length") >= 12:
            app.click(button("Stop"))
            app.find(button("Check"), wait=120)
            break
        time.sleep(2)
    app.shot(out, "08-crossref-check.png")


if __name__ == "__main__":
    main()
