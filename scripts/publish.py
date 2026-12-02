#!/usr/bin/env python3
"""Publishes the current version's packages from dist/ (made by scripts/deploy.sh / deploy.ps1).

Every target found in dist/ for the current version is published: its packages first, then the signature of its
update manifest and the manifest (filemar-update-<target>.json) last, so a client never sees a manifest whose
packages are not complete yet. The manifest is signed with the release key (scripts/signing.py, FILEMAR_SIGN_KEY):
filemar refuses an update without that signature. A Codeberg release is made only on a tag v<version> that is
already pushed there (the built commit).

  python scripts/publish.py --codeberg          release v<version> on Codeberg (token in CODEBERG_TOKEN)
  python scripts/publish.py --share <folder>    a folder (share, web server directory) used as update source
  --repo owner/name   other Codeberg repository (default dahead/FileMar)
  --dry-run           only print what would happen
  --dist DIR          other folder with the packages (default dist/)

Windows and Linux are built on different machines: both publish into the same release, and assets of other
targets are never touched. The format is described in docs/releases.md.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import sys
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

sys.dont_write_bytecode = True  # no __pycache__ in scripts/
sys.path.insert(0, str(Path(__file__).resolve().parent))
import signing  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
API = "https://codeberg.org/api/v1"
MANIFEST = re.compile(r"^filemar-update-(?P<target>[a-z0-9_]+-[a-z0-9_]+)\.json$")


def workspace_version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^\[workspace\.package\][ \t]*$(?:(?!^\[).)*?^version\s*=\s*"([0-9.]+)"', text, re.M | re.S)
    if not match:
        sys.exit("no version found in [workspace.package] of Cargo.toml")
    return match.group(1)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


class Target:
    """One target's manifest and the packages it announces, all checked against the files in dist/."""

    def __init__(self, manifest: Path, key: str):
        self.manifest = manifest
        self.key = key
        data = json.loads(manifest.read_text(encoding="utf-8"))
        self.version = data.get("version", "")
        self.notes = data.get("notes", "")
        if data.get("target") != key:
            sys.exit(f"{manifest.name}: target {data.get('target')!r} does not match its name ({key})")
        self.packages = []
        for kind, package in data.get("packages", {}).items():
            path = DIST / package["url"]
            if not path.is_file():
                sys.exit(f"{manifest.name}: {kind} package {path.name} is missing in dist/")
            if path.stat().st_size != package["size"] or sha256(path) != package["sha256"].lower():
                sys.exit(f"{manifest.name}: {path.name} does not match the manifest (size or SHA-256)")
            self.packages.append((path, package["sha256"].lower()))
        if not self.packages:
            sys.exit(f"{manifest.name} announces no package")

    def signature(self) -> Path:
        return self.manifest.with_name(self.manifest.name + signing.SUFFIX)


def find_targets(version: str):
    targets = []
    for path in sorted(DIST.glob("filemar-update-*.json")):
        match = MANIFEST.match(path.name)
        if not match:
            continue
        target = Target(path, match.group("target"))
        if target.version != version:
            print(f"skipping {path.name}: version {target.version}, not {version}")
            continue
        targets.append(target)
    if not targets:
        sys.exit(f"no update manifest for version {version} in {DIST} - run scripts/deploy.sh or deploy.ps1 first")
    return targets


def is_old_file(name: str, target: Target, version: str) -> bool:
    """A filemar package of the same target but another version."""
    if not name.startswith("filemar-") or name.startswith("filemar-update-") or f"-{version}-" in name:
        return False
    os_name, arch = target.key.split("-", 1)
    return (f"-{target.key}." in name) or (os_name == "linux" and name.endswith(f"-{arch}.AppImage"))


# ---- Share ---------------------------------------------------------------------------------------------------


def publish_share(folder: Path, targets, version: str, dry: bool):
    if not dry:
        folder.mkdir(parents=True, exist_ok=True)
    for target in targets:
        # Signed before anything is copied: without the release key nothing is published half.
        signing.sign(target.manifest, dry)
        for path, digest in target.packages:
            print(f"copy {path.name} -> {folder}")
            if dry:
                continue
            dest = folder / path.name
            shutil.copyfile(path, dest)
            if sha256(dest) != digest:
                sys.exit(f"the copy {dest} is corrupt (SHA-256 does not match)")
        print(f"copy {target.signature().name}, {target.manifest.name} -> {folder} (last)")
        if not dry:
            # A manifest that is published again goes first: until the new one is there, clients find no manifest
            # (an unreachable source) instead of the old manifest beside the new signature (an invalid signature).
            (folder / target.manifest.name).unlink(missing_ok=True)
            for path in (target.signature(), target.manifest):
                tmp = folder / (path.name + ".tmp")
                shutil.copyfile(path, tmp)
                os.replace(tmp, folder / path.name)
    # Only now: the manifests point to the new version already.
    if dry and not folder.is_dir():
        return
    for entry in sorted(folder.iterdir()):
        if entry.is_file() and any(is_old_file(entry.name, t, version) for t in targets):
            print(f"remove old {entry.name}")
            if not dry:
                try:
                    entry.unlink()
                except OSError as e:
                    print(f"warning: cannot remove {entry.name}: {e}")


# ---- Codeberg (Forgejo API) ----------------------------------------------------------------------------------


class Forgejo:
    def __init__(self, repo: str, token: str):
        self.base = f"{API}/repos/{repo}"
        self.token = token

    def request(self, method: str, path: str, body=None, content_type=None):
        headers = {"Accept": "application/json"}
        if self.token:  # without one (--dry-run): anonymous reads of a public repository
            headers["Authorization"] = f"token {self.token}"
        if isinstance(body, dict):
            body = json.dumps(body).encode("utf-8")
            content_type = "application/json"
        if content_type:
            headers["Content-Type"] = content_type
        req = urllib.request.Request(self.base + path, data=body, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=600) as resp:
                data = resp.read()
                return json.loads(data) if data else None
        except urllib.error.HTTPError as e:
            if e.code == 404 and method == "GET":
                return None
            detail = e.read().decode("utf-8", "replace")[:500]
            sys.exit(f"{method} {path}: HTTP {e.code} {detail}")

    def upload(self, release_id: int, path: Path):
        boundary = uuid.uuid4().hex
        head = (
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="attachment"; filename="{path.name}"\r\n'
            "Content-Type: application/octet-stream\r\n\r\n"
        ).encode("utf-8")
        body = head + path.read_bytes() + f"\r\n--{boundary}--\r\n".encode("utf-8")
        name = urllib.parse.quote(path.name)
        content_type = f"multipart/form-data; boundary={boundary}"
        return self.request("POST", f"/releases/{release_id}/assets?name={name}", body, content_type)


def publish_codeberg(repo: str, targets, version: str, dry: bool):
    tag = f"v{version}"
    token = os.environ.get("CODEBERG_TOKEN", "")
    if not token and not dry:
        sys.exit("set CODEBERG_TOKEN to a Codeberg access token (scope: write:repository)")
    api = Forgejo(repo, token)
    release = api.request("GET", f"/releases/tags/{tag}")
    if release is None:
        # The release is made on the tag of the built commit: without it, Forgejo would tag the tip of main,
        # which need not be what was built.
        if api.request("GET", f"/tags/{urllib.parse.quote(tag)}") is None:
            sys.exit(f"the tag {tag} is not in {repo}: tag the built commit and push it first "
                     f"(git tag {tag} <commit>; git push origin {tag})")
        notes = next((t.notes for t in targets if t.notes), "")
        print(f"create release {tag} in {repo} (on the tag {tag})")
        if not dry:
            body = {"tag_name": tag, "name": f"filemar {version}", "body": notes}
            release = api.request("POST", "/releases", body)
    else:
        print(f"release {tag} exists (id {release['id']})")
    existing = {a["name"]: a["id"] for a in (release or {}).get("assets", [])}

    def delete(name: str):
        if name in existing:
            print(f"remove asset {name}")
            if not dry:
                api.request("DELETE", f"/releases/{release['id']}/assets/{existing.pop(name)}")

    def upload(path: Path):
        size = f" ({path.stat().st_size:,} bytes)" if path.is_file() else ""
        delete(path.name)
        print(f"upload asset {path.name}{size}")
        if not dry:
            api.upload(release["id"], path)

    # Signed before anything is uploaded: without the release key nothing is published half.
    signatures = [signing.sign(t.manifest, dry) for t in targets]
    for path in (p for t in targets for p, _ in t.packages):
        upload(path)
    for target, signature in zip(targets, signatures):
        # A manifest that is published again goes first: until the new one is there, clients find no manifest (the
        # source counts as unreachable) instead of the old manifest beside the new signature (an invalid signature).
        delete(target.manifest.name)
        upload(signature)
        upload(target.manifest)
    if release:
        print(f"done: {release.get('html_url', '')}")


def main():
    parser = argparse.ArgumentParser(description="Publish filemar packages from dist/.")
    where = parser.add_mutually_exclusive_group(required=True)
    where.add_argument("--codeberg", action="store_true", help="publish as a Codeberg release")
    where.add_argument("--share", metavar="DIR", help="publish into a folder used as update source")
    parser.add_argument("--repo", default="dahead/FileMar", help="Codeberg repository owner/name")
    parser.add_argument("--dry-run", action="store_true", help="only print what would happen")
    parser.add_argument("--dist", metavar="DIR", help="folder with the packages (default: dist/)")
    args = parser.parse_args()
    if args.dist:
        global DIST
        DIST = Path(args.dist).resolve()

    version = workspace_version()
    targets = find_targets(version)
    print(f"filemar {version}: {', '.join(t.key for t in targets)}")
    if args.share:
        publish_share(Path(args.share), targets, version, args.dry_run)
    else:
        publish_codeberg(args.repo, targets, version, args.dry_run)


if __name__ == "__main__":
    main()
