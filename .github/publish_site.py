"""Make Backline's download site (GitHub Pages) for a release: a folder the workflow then puts on Pages.

    publish_site.py <build number> <folder of files> <notes.md or ""> <site url> <out folder> [<tools folder>]

Pages swaps the whole site in on each deploy, so the folder holds everything the site should keep:
  builds/<n>/<file>  the newest build of each file. A file not built this time (the Mac one, when it's built less
               often) is fetched from the live site and checked against its SHA-256 so it stays; a file the same as the
               site's (the phone app, built on the PC only when it changes) keeps its build number and place.
  latest/<file>  the same newest build of each file, always at this one address: a link to share that never goes
               out of date (the app goes by builds/<n>/, which a cache can't mix up with an older build).
  latest.json  the newest build of each file, with its path, SHA-256 and size (and the phone apps' own version, read
               from inside them, and the day they came). The app reads this to update, and checks the download against
               the SHA-256; the phone apps compare the version with their own to offer an update.
  sidestore.json  the iPhone app as a SideStore source (AltStore's format): added in SideStore, it shows new versions.
  notes.json   the latest 30 releases' notes, newest first (the app's WHAT'S NEW).
  index.html   the download page (.github/site: the classic mini player, songs to try, a key per device with its
               install steps, the practice panel, the screens), with its script, pictures and songs beside it.
  robots.txt   asks search engines to leave the site out (it's for people given the link).
  tools/onnxruntime-<version>/<system>/<library>   the stem tool's runtime, which the app downloads from here (see
               runtime() below), with its license.
  tools/retro-<version>/retro.zip   the classic visualizers' library (retro/ in the repo), which the app downloads
               from here the first time one is picked (see retro() below), with its license.
  tools/retro-<version>/thumbs-<set>.zip   the visualizer browser's pictures, made once (retro/thumbs-<set>.zip in
               the repo, see retro/README.md), which the app downloads the first time the browser opens.
"""
import re
import hashlib
import html
import io
import json
import os
import plistlib
import shutil
import sys
import time
import urllib.error
import urllib.request
import zipfile

FILES = ["backline-practice.exe", "backline-setup.msi", "backline-practice-mac.tar.gz", "backline-phone.apk", "backline-iphone.ipa"]
# (the phone apps' bundle id, the same on both)
PHONE_ID = "com.v9studio.backline.practice"

# The stem tool's runtime: ONNX Runtime 1.22 (the version the app's `ort` crate wants), one library per system, by
# the names Microsoft's NuGet package gives them (runtimes/<system>/native/<library>). Microsoft's GitHub releases,
# where the app got it before, are gone (404 since 2026-11-19); a NuGet package can't be deleted.
ORT = "1.22.0"
ORT_NUGET = f"https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/{ORT}/microsoft.ml.onnxruntime.{ORT}.nupkg"
ORT_LIBS = ["win-x64/onnxruntime.dll", "osx-arm64/libonnxruntime.dylib", "osx-x64/libonnxruntime.dylib",
            "linux-x64/libonnxruntime.so"]


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "backline-publish"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def read_json(site, name, default):
    """The live site's file; `default` when the site has none yet (the first time). Any other failure stops the
    job, so a hiccup can't publish a site that has forgotten the Mac file or the old notes."""
    try:
        return json.loads(fetch(f"{site}/{name}"))
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return default
        raise


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def version_of(name, src):
    """A phone app's own version, from inside the file (`src`: its path or its bytes): the Android app's
    assets/version.txt (phone/build_apk.sh writes it), the iPhone app's CFBundleVersion. None for the computer files,
    or a phone file built before they had one."""
    if not name.endswith((".apk", ".ipa")):
        return None
    try:
        with zipfile.ZipFile(src if isinstance(src, str) else io.BytesIO(src)) as z:
            if name.endswith(".apk"):
                return int(z.read("assets/version.txt").decode().strip())
            for n in z.namelist():
                if re.fullmatch(r"Payload/[^/]+\.app/Info\.plist", n):
                    return int(plistlib.loads(z.read(n))["CFBundleVersion"])
    except (KeyError, ValueError, zipfile.BadZipFile, plistlib.InvalidFileException):
        pass
    return None


def now_iso():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def sidestore(latest, site, out):
    """sidestore.json: the iPhone app as a SideStore source (AltStore's format, which SideStore reads), so SideStore
    shows a new version once it's on the site. Its icon beside it (phone/ios/AppIcon.png)."""
    e = latest["files"].get("backline-iphone.ipa")
    if not e or not e.get("version"):
        return
    here = os.path.dirname(os.path.abspath(__file__))
    shutil.copy(os.path.join(here, "..", "phone", "ios", "AppIcon.png"), os.path.join(out, "phone-icon.png"))
    v = e["version"]
    url = f"{site}/{e['path']}"
    what = "Practice with any song: loop the hard part, slow it down, change its pitch, count yourself in, record yourself."
    ver = {"version": f"9.0.{v}", "buildVersion": str(v), "date": e.get("date") or now_iso(),
           "localizedDescription": "A new version of Backline.", "downloadURL": url, "size": e["size"], "minOSVersion": "15.0"}
    src = {
        "name": "Backline",
        "identifier": f"{PHONE_ID}.source",
        "sourceURL": f"{site}/sidestore.json",
        "website": f"{site}/",
        "apps": [{
            "name": "Backline",
            "bundleIdentifier": PHONE_ID,
            "developerName": "Backline",
            "subtitle": "Practice with any song",
            "localizedDescription": what,
            "iconURL": f"{site}/phone-icon.png",
            "tintColor": "C8B88A",
            # (the newest version at the top level too, for older SideStore and AltStore)
            "version": ver["version"],
            "versionDate": ver["date"],
            "versionDescription": ver["localizedDescription"],
            "downloadURL": url,
            "size": e["size"],
            "versions": [ver],
        }],
        "news": [],
    }
    write(out, "sidestore.json", json.dumps(src, indent=1))
    print(f"sidestore.json: version {ver['version']}")


def mb(n):
    return f"{n / 1048576:.0f} MB"


def page(latest, out):
    """index.html from .github/site/index.html (the classic mini player page: songs to try, a key per device with its
    install steps, the practice panel, the screens), with this release's files put in where it says /*SITE*/, and the
    page's script, pictures and songs copied beside it."""
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "site")
    files = {name: {"path": e["path"], "size": e["size"]} for name, e in latest["files"].items()}
    tpl = open(os.path.join(here, "index.html"), encoding="utf-8").read()
    data = json.dumps({"files": files}).replace("<", "\\u003c")
    text = re.sub(r"/\*SITE\*/.*?/\*END\*/", lambda _: data, tpl, count=1, flags=re.S)
    for name in os.listdir(here):
        src = os.path.join(here, name)
        if name == "index.html":
            continue
        if os.path.isdir(src):
            shutil.copytree(src, os.path.join(out, name), dirs_exist_ok=True)
        else:
            shutil.copy(src, os.path.join(out, name))
    return text


def runtime(site, out):
    """The stem tool's runtime into the site: from Microsoft's NuGet package, or kept from the live site when NuGet
    can't be reached. With neither, the job stops, so a site without it is never put up."""
    base = f"tools/onnxruntime-{ORT}"
    got = {}
    try:
        data = fetch(ORT_NUGET)
        z = zipfile.ZipFile(io.BytesIO(data))
        names = set(z.namelist())
        print(f"runtime package: {mb(len(data))}, libraries:",
              sorted(n for n in names if n.startswith("runtimes/") and "/native/" in n))
        for lib in ORT_LIBS:
            system, file = lib.split("/")
            name = f"runtimes/{system}/native/{file}"
            if name in names:
                got[lib] = z.read(name)
            else:
                print(f"::warning::{name} isn't in the runtime package")
        # MIT: its license and notices go with it
        for name in names:
            if "/" not in name and name.lower().startswith(("license", "thirdpartynotices")):
                got[name] = z.read(name)
    except (urllib.error.URLError, OSError, zipfile.BadZipFile) as e:
        print(f"::warning::the runtime package couldn't be had ({e}), so the live site's runtime is kept")
        for lib in ORT_LIBS + ["LICENSE", "LICENSE.txt", "ThirdPartyNotices.txt"]:
            try:
                got[lib] = fetch(f"{site}/{base}/{lib}")
            except urllib.error.HTTPError:
                pass
    if "win-x64/onnxruntime.dll" not in got:
        sys.exit("the stem tool's runtime: neither NuGet nor the live site has it")
    for name, data in got.items():
        dest = os.path.join(out, base, name)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        with open(dest, "wb") as f:
            f.write(data)
        print(f"{base}/{name}: {mb(len(data))}")


def retro(site, out, tools):
    """The classic visualizers' library into the site, zipped with its license: this build's (from the tools folder),
    or kept from the live site when this build has none. Its version is the one retro/src/lib.rs states (the app asks
    for that one: backline/src/ui/retro.rs)."""
    here = os.path.dirname(os.path.abspath(__file__))
    lib_rs = open(os.path.join(here, "..", "retro", "src", "lib.rs"), encoding="utf-8").read()
    version = re.search(r"const VERSION: u32 = (\d+);", lib_rs).group(1)
    base = f"tools/retro-{version}"
    dll = os.path.join(tools, "retro.dll") if tools else ""
    if dll and os.path.exists(dll):
        lic = open(os.path.join(tools, "retro-LICENSE.txt"), "rb").read()
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            z.write(dll, "retro.dll")
            z.writestr("LICENSE-wmp-legacy-visualizers.txt", lic)
        got = {"retro.zip": buf.getvalue(), "LICENSE-wmp-legacy-visualizers.txt": lic}
    else:
        got = {}
        for name in ["retro.zip", "LICENSE-wmp-legacy-visualizers.txt"]:
            try:
                got[name] = fetch(f"{site}/{base}/{name}")
            except urllib.error.HTTPError:
                pass
        if "retro.zip" not in got:
            print("::warning::no visualizers' library this time, and none on the live site")
    # the browser's pictures, made once (retro/README.md): every set in the repo, next to the library (the app asks
    # for tools/retro-<version>/thumbs-<set>.zip)
    for name in sorted(os.listdir(os.path.join(here, "..", "retro"))):
        if re.fullmatch(r"thumbs-\d+\.zip", name):
            got[name] = open(os.path.join(here, "..", "retro", name), "rb").read()
    for name, data in got.items():
        dest = os.path.join(out, base, name)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        with open(dest, "wb") as f:
            f.write(data)
        print(f"{base}/{name}: {mb(len(data))}")


def write(out, key, text):
    with open(os.path.join(out, key), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def main():
    n, folder, notes_md, site, out = sys.argv[1:6]
    tools = sys.argv[6] if len(sys.argv) > 6 else ""
    n = int(n)
    site = site.rstrip("/")
    os.makedirs(out, exist_ok=True)
    old = read_json(site, "latest.json", {"files": {}})
    latest = {"files": {}}

    for name in FILES:
        path = os.path.join(folder, name)
        if not os.path.exists(path):
            continue
        sha = sha256(path)
        prev = old.get("files", {}).get(name)
        if prev and prev.get("sha256") == sha:
            # (the same file as the site's: it keeps its build, place and day)
            key, build, day = prev["path"], prev["build"], prev.get("date")
        else:
            key, build, day = f"builds/{n}/{name}", n, None
        os.makedirs(os.path.join(out, os.path.dirname(key)), exist_ok=True)
        shutil.copyfile(path, os.path.join(out, key))
        latest["files"][name] = {"build": build, "path": key, "sha256": sha, "size": os.path.getsize(path), "date": day or now_iso()}
        v = version_of(name, path)
        if v:
            latest["files"][name]["version"] = v
        print(f"{name}: {key}")

    # the files not built this time stay, fetched from the live site and checked
    for name, e in old.get("files", {}).items():
        if name in latest["files"] or name not in FILES:
            continue
        dest = os.path.join(out, e["path"])
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        try:
            data = fetch(f"{site}/{e['path']}")
        except urllib.error.HTTPError as err:
            print(f"::warning::{name} (build {e['build']}) is gone from the site ({err.code}), so it's left out")
            continue
        if hashlib.sha256(data).hexdigest() != e["sha256"]:
            sys.exit(f"{name} on the site doesn't match its SHA-256")
        with open(dest, "wb") as f:
            f.write(data)
        e = dict(e)
        e.setdefault("date", now_iso())
        if "version" not in e and version_of(name, data):
            e["version"] = version_of(name, data)
        latest["files"][name] = e
        print(f"{name}: kept build {e['build']}")

    if not latest["files"]:
        sys.exit("nothing to publish")
    latest["build"] = max(e["build"] for e in latest["files"].values())

    # each file again at an address that never changes, to share (latest/backline-phone.apk: the newest phone app)
    os.makedirs(os.path.join(out, "latest"), exist_ok=True)
    for name, e in latest["files"].items():
        shutil.copyfile(os.path.join(out, e["path"]), os.path.join(out, "latest", name))

    notes = read_json(site, "notes.json", [])
    if notes_md and os.path.exists(notes_md):
        body = open(notes_md, encoding="utf-8").read().strip()
        notes = [x for x in notes if x.get("build") != n]
        notes.insert(0, {"build": n, "tag": f"v9.{n}", "body": body})
        notes = sorted(notes, key=lambda x: -x.get("build", 0))[:30]

    runtime(site, out)
    retro(site, out, tools)
    write(out, "notes.json", json.dumps(notes, indent=1))
    write(out, "latest.json", json.dumps(latest, indent=1))
    sidestore(latest, site, out)
    write(out, "index.html", page(latest, out))
    write(out, "robots.txt", "User-agent: *\nDisallow: /\n")
    print(f"site for build {n} made in {out}, for {site}/")


if __name__ == "__main__":
    main()
