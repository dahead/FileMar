"""Signs update files with ssh-keygen (used by publish.py).

filemar only takes an update whose manifest has a detached signature `<name>.sig`
made with the release key: an Ed25519 SSH key that exists for this purpose alone. Its public half is
assets/update-key.pub (compiled into filemar); the private half stays outside the repository, by default in
~/.ssh/filemar-release, or where FILEMAR_SIGN_KEY points (a private key file, or a .pub file whose private key
is in the ssh-agent). Make the key once, with a passphrase:
    ssh-keygen -t ed25519 -C "filemar releases" -f ~/.ssh/filemar-release
and put the one line of its .pub file into assets/update-key.pub.
"""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PUBLIC_KEYS = ROOT / "assets" / "update-key.pub"
NAMESPACE = "filemar-update"
SUFFIX = ".sig"


def public_keys() -> list:
    """The key lines of assets/update-key.pub (type and key, without comments)."""
    keys = []
    for line in PUBLIC_KEYS.read_text(encoding="utf-8").splitlines():
        words = line.split()
        if len(words) >= 2 and words[0] == "ssh-ed25519":
            keys.append(" ".join(words[:2]))
    return keys


def private_key() -> Path:
    path = Path(os.environ.get("FILEMAR_SIGN_KEY") or Path.home() / ".ssh" / "filemar-release")
    if not path.is_file():
        sys.exit(f"the release key {path} does not exist: copy it here or set FILEMAR_SIGN_KEY "
                 "(new key: ssh-keygen -t ed25519 -C \"filemar releases\" -f ~/.ssh/filemar-release)")
    return path


def ssh_keygen() -> str:
    tool = shutil.which("ssh-keygen")
    if not tool:
        sys.exit("ssh-keygen is not installed (OpenSSH; on Windows: Settings > Optional features > OpenSSH Client)")
    return tool


def verify(path: Path, signature: Path) -> bool:
    """Whether `signature` is a signature over `path` made with a key in assets/update-key.pub."""
    keys = public_keys()
    if not keys or not signature.is_file():
        return False
    with tempfile.TemporaryDirectory() as tmp:
        allowed = Path(tmp) / "allowed_signers"
        allowed.write_text("".join(f'filemar namespaces="{NAMESPACE}" {key}\n' for key in keys), encoding="utf-8")
        command = [ssh_keygen(), "-Y", "verify", "-f", str(allowed), "-I", "filemar", "-n", NAMESPACE,
                   "-s", str(signature)]
        with path.open("rb") as data:
            return subprocess.run(command, stdin=data, capture_output=True).returncode == 0


def sign(path: Path, dry: bool = False) -> Path:
    """Writes `<path>.sig` and returns it. Stops when the result does not verify with assets/update-key.pub."""
    signature = path.with_name(path.name + SUFFIX)
    print(f"sign {path.name}")
    if dry:
        return signature
    if not public_keys():
        sys.exit(f"{PUBLIC_KEYS.relative_to(ROOT)} holds no key: filemar would refuse this update - "
                 "put the one line of the release key's .pub file there")
    signature.unlink(missing_ok=True)
    subprocess.run([ssh_keygen(), "-Y", "sign", "-q", "-f", str(private_key()), "-n", NAMESPACE, str(path)],
                   check=True)
    if not verify(path, signature):
        signature.unlink(missing_ok=True)
        sys.exit(f"{path.name} was signed with a key that is not in {PUBLIC_KEYS.relative_to(ROOT)}")
    return signature
