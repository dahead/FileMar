#!/usr/bin/env python3
"""Builds, packs and publishes filemar's own plugins (the folders below plugins/, each a crate with a plugin.toml).

  python scripts/plugins.py build [--notes TEXT] [--install DIR] [--profile P] [ID ...]
      build with the profile `dist` (fat LTO, the public build; --profile release for a quick one); per plugin dist/plugins/<id>-<version>-<os>-<arch>.zip (the folder <id>/ with plugin.toml,
      the library and i18n/) and its update file dist/plugins/<id>.json. Packages of other targets of the same
      version stay in the update file. --install DIR also unpacks each package into DIR/<id>/ (a test config's
      plugins folder).
  python scripts/plugins.py stage [--profile P] DIR [ID ...]
      build with the profile `release` (--profile dist for a public build); each plugin unpacked into DIR/<id>/ (plugin.toml, library, i18n/), nothing in dist/: the
      plugins that come with filemar (scripts/build.* stage them into publish/plugins/, the packages carry them).
  python scripts/plugins.py publish (--codeberg | --share DIR) [--dry-run] [--repo owner/name]
      uploads dist/plugins/ into the Codeberg release "plugins" (token in CODEBERG_TOKEN), or copies it into a
      folder: packages first, then the update files, merged with the published ones (Windows and Linux are built
      on different machines), then packages of older versions are removed. Every update file is signed with the
      release key (scripts/signing.py, FILEMAR_SIGN_KEY); a published file is only merged when its signature is
      valid.

A package's plugin.toml gets the release's public key (assets/update-key.pub) as `update_key`: an installed plugin
only takes updates signed with it.

The version of a plugin is the one in its plugin.toml (its Cargo.toml must say the same). The update files'
format is in docs/plugins.md; the plugins' update_url points to the Codeberg release "plugins".
"""

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tomllib
import urllib.request
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True  # no __pycache__ in scripts/
sys.path.insert(0, str(Path(__file__).resolve().parent))
import signing  # noqa: E402
from publish import Forgejo, sha256  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "dist" / "plugins"
RELEASE_TAG = "plugins"


def target() -> str:
    os_name = "windows" if sys.platform == "win32" else "linux"
    arch = {"amd64": "x86_64", "x64": "x86_64", "arm64": "aarch64"}.get(platform.machine().lower())
    return f"{os_name}-{arch or platform.machine().lower()}"


class Plugin:
    def __init__(self, folder: Path):
        self.folder = folder
        self.manifest = tomllib.loads((folder / "plugin.toml").read_text(encoding="utf-8"))
        self.id = self.manifest["id"]
        self.version = self.manifest["version"]
        crate = tomllib.loads((folder / "Cargo.toml").read_text(encoding="utf-8"))["package"]
        self.crate = crate["name"]
        if crate["version"] != self.version:
            sys.exit(f"{folder.name}: Cargo.toml says {crate['version']}, plugin.toml {self.version}")

    def library(self, profile: str) -> Path:
        name = self.manifest["library"]
        file = f"{name}.dll" if sys.platform == "win32" else f"lib{name}.so"
        return ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / profile / file

    def package_name(self) -> str:
        return f"{self.id}-{self.version}-{target()}.zip"


def find_plugins(ids) -> list:
    plugins = [Plugin(p.parent) for p in sorted((ROOT / "plugins").glob("*/plugin.toml"))]
    unknown = set(ids) - {p.id for p in plugins}
    if unknown:
        sys.exit(f"no such plugin: {', '.join(sorted(unknown))}")
    return [p for p in plugins if not ids or p.id in ids]


def packaged_manifest(plugin: Plugin) -> str:
    """plugin.toml with the release's public key as `update_key`, unless the plugin names its own."""
    text = (plugin.folder / "plugin.toml").read_text(encoding="utf-8")
    keys = signing.public_keys()
    if "update_key" in plugin.manifest:
        return text
    if not keys:
        print(f"warning: {signing.PUBLIC_KEYS.relative_to(ROOT)} holds no key - {plugin.id} will take no updates")
        return text
    if any(line.lstrip().startswith("[") for line in text.splitlines()):
        sys.exit(f"{plugin.id}: plugin.toml has tables - add update_key by hand above them")
    return text.rstrip("\n") + f"\nupdate_key = {json.dumps(chr(10).join(keys))}\n"


def contents(plugin: Plugin, profile: str) -> list:
    """(path inside the plugin's folder <id>/, the file's bytes) of everything a plugin ships."""
    out = [(f"{plugin.id}/plugin.toml", packaged_manifest(plugin).encode("utf-8"))]
    library = plugin.library(profile)
    out.append((f"{plugin.id}/{library.name}", library.read_bytes()))
    for text in sorted((plugin.folder / "i18n").glob("*.po")):
        out.append((f"{plugin.id}/i18n/{text.name}", text.read_bytes()))
    return out


def pack(plugin: Plugin, profile: str) -> Path:
    OUT.mkdir(parents=True, exist_ok=True)
    zip_path = OUT / plugin.package_name()
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in contents(plugin, profile):
            z.writestr(name, data)
    return zip_path


def write_update_file(plugin: Plugin, zip_path: Path, notes: str):
    path = OUT / f"{plugin.id}.json"
    data = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    packages = data.get("packages", {}) if data.get("version") == plugin.version else {}
    packages[target()] = {"url": zip_path.name, "sha256": sha256(zip_path), "size": zip_path.stat().st_size}
    data = {"version": plugin.version, "notes": notes or data.get("notes", ""), "packages": packages}
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def cargo_build(plugins: list, profile: str):
    crates = [arg for p in plugins for arg in ("-p", p.crate)]
    subprocess.run(["cargo", "build", "--profile", profile, *crates], cwd=ROOT, check=True)


def stage_into(args):
    plugins = find_plugins(args.ids)
    cargo_build(plugins, args.profile)
    folder = Path(args.dir)
    for plugin in plugins:
        shutil.rmtree(folder / plugin.id, ignore_errors=True)
        for name, data in contents(plugin, args.profile):
            path = folder / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        print(f"{plugin.id} {plugin.version}: {folder / plugin.id}")


def build(args):
    plugins = find_plugins(args.ids)
    cargo_build(plugins, args.profile)
    for plugin in plugins:
        zip_path = pack(plugin, args.profile)
        write_update_file(plugin, zip_path, args.notes)
        print(f"{plugin.id} {plugin.version}: dist/plugins/{zip_path.name} ({zip_path.stat().st_size:,} bytes)")
        if args.install:
            dest = Path(args.install) / plugin.id
            shutil.rmtree(dest, ignore_errors=True)
            with zipfile.ZipFile(zip_path) as z:
                z.extractall(Path(args.install))
            print(f"  installed into {dest}")


# ---- Publishing ----------------------------------------------------------------------------------------------


def local_files():
    """(update file, its data, its packages present in dist/plugins) per plugin."""
    out = []
    for path in sorted(OUT.glob("*.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        packages = []
        for key, package in data.get("packages", {}).items():
            zip_path = OUT / package["url"]
            if zip_path.is_file() and sha256(zip_path) == package["sha256"]:
                packages.append(zip_path)
            else:
                print(f"{path.name}: package for {key} not in dist/plugins (kept as published)")
        out.append((path, data, packages))
    if not out:
        sys.exit("nothing in dist/plugins - run `python scripts/plugins.py build` first")
    return out


def merged(data: dict, published: dict | None) -> dict:
    """`data` plus the published packages of other targets of the same version."""
    result = dict(data, packages=dict(data.get("packages", {})))
    if published and published.get("version") == data["version"]:
        for key, package in published.get("packages", {}).items():
            result["packages"].setdefault(key, package)
    return result


def is_old(name: str, data: dict) -> bool:
    """A package of this plugin, of another version."""
    plugin_id = data["_id"]
    return name.startswith(f"{plugin_id}-") and name.endswith(".zip") and f"-{data['version']}-" not in name


STAGE = OUT / ".publish"


def stage(path: Path, data: dict, published: dict | None, dry: bool):
    """The update file as it will be published (merged, signed) in dist/plugins/.publish: (file, signature)."""
    staged = STAGE / path.name
    if not dry:
        STAGE.mkdir(exist_ok=True)
        text = json.dumps({k: v for k, v in merged(data, published).items() if k != "_id"}, indent=2)
        staged.write_text(text + "\n", encoding="utf-8")
    return staged, signing.sign(staged, dry)


def trusted(file: Path, signature: Path) -> dict | None:
    """A published update file, when its signature is valid. Its packages of other targets are signed again with
    ours: an update file somebody changed must not get a fresh signature that way."""
    if not file.is_file():
        return None
    if signing.verify(file, signature):
        return json.loads(file.read_text(encoding="utf-8"))
    print(f"warning: the published {file.name} has no valid signature - its packages of other targets are left "
          "out (publish again from the other machine)")
    return None


def publish_share(folder: Path, dry: bool):
    if not dry:
        folder.mkdir(parents=True, exist_ok=True)
    for path, data, packages in local_files():
        data["_id"] = path.stem
        for zip_path in packages:
            print(f"copy {zip_path.name} -> {folder}")
            if not dry:
                shutil.copyfile(zip_path, folder / zip_path.name)
        old = folder / path.name
        published = trusted(old, old.with_name(old.name + signing.SUFFIX))
        staged, signature = stage(path, data, published, dry)
        print(f"write {signature.name}, {path.name} -> {folder}")
        if not dry:
            for file in (signature, staged):
                tmp = folder / (file.name + ".tmp")
                shutil.copyfile(file, tmp)
                tmp.replace(folder / file.name)
        for entry in sorted(folder.iterdir()) if folder.is_dir() else []:
            if is_old(entry.name, data):
                print(f"remove old {entry.name}")
                if not dry:
                    entry.unlink()
    shutil.rmtree(STAGE, ignore_errors=True)


def fetch_published(assets: dict, name: str) -> dict | None:
    """The published update file `name` of the release, when it is signed."""
    signature = name + signing.SUFFIX
    if name not in assets:
        return None
    STAGE.mkdir(exist_ok=True)
    old = STAGE / "published"
    old.mkdir(exist_ok=True)
    for asset in (name, signature):
        if asset in assets:
            with urllib.request.urlopen(assets[asset]["browser_download_url"], timeout=60) as resp:
                (old / asset).write_bytes(resp.read())
    return trusted(old / name, old / signature)


def publish_codeberg(repo: str, dry: bool):
    import os

    token = os.environ.get("CODEBERG_TOKEN", "")
    if not token and not dry:
        sys.exit("set CODEBERG_TOKEN to a Codeberg access token (scope: write:repository)")
    api = Forgejo(repo, token)
    release = api.request("GET", f"/releases/tags/{RELEASE_TAG}") if token else None
    if release is None:
        print(f"create release {RELEASE_TAG} in {repo}")
        if not dry:
            body = {"tag_name": RELEASE_TAG, "target_commitish": "main", "name": "filemar plugins",
                    "body": "Packages and update files of filemar's own plugins."}
            release = api.request("POST", "/releases", body)
    assets = {a["name"]: a for a in (release or {}).get("assets", [])}

    def replace(path: Path):
        if path.name in assets:
            print(f"replace asset {path.name}")
            if not dry:
                api.request("DELETE", f"/releases/{release['id']}/assets/{assets[path.name]['id']}")
        else:
            print(f"upload asset {path.name}")
        if not dry:
            api.upload(release["id"], path)

    for path, data, packages in local_files():
        data["_id"] = path.stem
        # Signed before anything is uploaded: without the release key nothing is published half.
        staged, signature = stage(path, data, fetch_published(assets, path.name), dry)
        for file in (*packages, signature, staged):
            replace(file)
        for name, asset in assets.items():
            if is_old(name, data):
                print(f"remove old {name}")
                if not dry:
                    api.request("DELETE", f"/releases/{release['id']}/assets/{asset['id']}")
    shutil.rmtree(STAGE, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description="Build and publish filemar's own plugins.")
    sub = parser.add_subparsers(dest="action", required=True)
    b = sub.add_parser("build", help="release build and packages in dist/plugins")
    b.add_argument("ids", nargs="*", help="only these plugins (default: all)")
    b.add_argument("--notes", default="", help="what changed (update file)")
    b.add_argument("--install", metavar="DIR", help="also unpack the packages into DIR/<id>/")
    b.add_argument("--profile", default="dist", help="cargo profile (default: dist, the fat-LTO public build)")
    st = sub.add_parser("stage", help="release build unpacked into DIR/<id>/ (the plugins that come with filemar)")
    st.add_argument("dir", metavar="DIR", help="the folder, e.g. publish/plugins")
    st.add_argument("ids", nargs="*", help="only these plugins (default: all)")
    st.add_argument("--profile", default="release", help="cargo profile (dist for a public build; default: release)")
    p = sub.add_parser("publish", help="publish dist/plugins")
    where = p.add_mutually_exclusive_group(required=True)
    where.add_argument("--codeberg", action="store_true", help="the Codeberg release 'plugins'")
    where.add_argument("--share", metavar="DIR", help="a folder used as update source")
    p.add_argument("--repo", default="dahead/FileMar", help="Codeberg repository owner/name")
    p.add_argument("--dry-run", action="store_true", help="only print what would happen")
    args = parser.parse_args()
    if args.action == "build":
        build(args)
    elif args.action == "stage":
        stage_into(args)
    elif args.share:
        publish_share(Path(args.share), args.dry_run)
    else:
        publish_codeberg(args.repo, args.dry_run)


if __name__ == "__main__":
    main()
