#!/usr/bin/env python3
"""Installs TohdohBoard on an Ubuntu server and keeps it up to date.

    sudo python3 deploy/tohdoh_deploy.py install

copies this script to /opt/tohdohboard, installs the latest GitHub release and
starts a systemd timer that runs `update` every few minutes. See README.md.
Uses only the Python standard library.
"""

import argparse
import fcntl
import hashlib
import json
import os
import platform
import pwd
import re
import shutil
import socket
import subprocess
import sys
import tarfile
import time
import tomllib
import urllib.error
import urllib.request
from pathlib import Path

API = "https://api.github.com/repos/TRLarsen/tohdohboard"
WORKFLOW = ".github/workflows/ci.yml"
ASSET = "tohdohboard-linux-x86_64.tar.gz"
ROOT = Path("/opt/tohdohboard")
UNIT_DIR = Path("/etc/systemd/system")
# Only needed while the repository is private.
TOKEN_FILE = Path("/etc/tohdohboard/github-token")
SERVICE = "tohdohboard-server.service"
UPDATE_SERVICE = "tohdohboard-update.service"
UPDATE_TIMER = "tohdohboard-update.timer"
KEEP_RELEASES = 3
KEEP_BACKUPS = 20
HEALTH_TIMEOUT = 30  # seconds
STABLE_SECONDS = 3

SERVICE_UNIT = """\
[Unit]
Description=TohdohBoard server
After=network-online.target
Wants=network-online.target

[Service]
User={user}
ExecStart={root}/current/tohdohboard-server
Restart=always
RestartSec=2
# If a bad version ever gets in, it should reach the board and little else: no
# other files in /home, nothing writable, and no local sockets such as Docker's.
ProtectHome=tmpfs
BindReadOnlyPaths={config_dir}
BindPaths={data_dir}
ProtectSystem=strict
ReadWritePaths={data_dir}
RestrictAddressFamilies=AF_INET AF_INET6
PrivateTmp=true
PrivateDevices=true
ProtectProc=invisible
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectKernelLogs=true
ProtectControlGroups=true
RestrictNamespaces=true
RestrictSUIDSGID=true
LockPersonality=true
CapabilityBoundingSet=
SystemCallFilter=@system-service
NoNewPrivileges=true

[Install]
WantedBy=multi-user.target
"""

UPDATE_UNIT = """\
[Unit]
Description=Update TohdohBoard to the latest release
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 -I {root}/tohdoh_deploy.py update --user {user}
"""

TIMER_UNIT = """\
[Unit]
Description=Check for a new TohdohBoard release every 5 minutes

[Timer]
OnBootSec=2min
OnUnitInactiveSec=5min

[Install]
WantedBy=timers.target
"""


class DeployError(Exception):
    """A problem to show without a traceback."""


class Settings:
    """What the server's own config.toml says, for the user it runs as."""

    def __init__(self, user):
        account = pwd.getpwnam(user)
        self.user, self.uid, self.gid = user, account.pw_uid, account.pw_gid
        self.home = Path(account.pw_dir)
        self.config = self.home / ".config/tohdohboard/config.toml"
        try:
            values = tomllib.loads(self.config.read_text())
        except FileNotFoundError:
            values = {}
        self.web_dir = values.get("web_dir")
        self.data_dir = self._expand(values.get("data_dir", "~/.tohdohboard"))
        host, _, port = values.get("bind", "0.0.0.0:3001").rpartition(":")
        # The "any address" hosts can't be connected to, so use loopback.
        self.host = {"0.0.0.0": "127.0.0.1", "[::]": "[::1]"}.get(host, host)
        self.port = int(port)

    def _expand(self, path):
        return self.home / path[2:] if path.startswith("~/") else Path(path)


def log(message):
    print(message, flush=True)


def systemctl(*args, check=True):
    return subprocess.run(
        ["systemctl", *args], check=check, capture_output=True, text=True
    ).stdout.strip()


def fetch(url, accept):
    request = urllib.request.Request(
        url, headers={"Accept": accept, "User-Agent": "tohdohboard-deploy"}
    )
    if TOKEN_FILE.exists():
        # "Unredirected" keeps the token from being sent on to the file host.
        token = TOKEN_FILE.read_text().strip()
        request.add_unredirected_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def github(path):
    return json.loads(fetch(API + path, "application/vnd.github+json"))


def latest_release():
    try:
        release = github("/releases/latest")
    except urllib.error.HTTPError as e:
        if e.code == 404:
            raise DeployError(
                "no release found. If the repository is private, "
                f"put a read-only token in {TOKEN_FILE}"
            ) from e
        raise DeployError(f"GitHub answered {e.code} for the latest release") from e
    except urllib.error.URLError as e:
        raise DeployError(f"cannot reach GitHub: {e.reason}") from e
    tag = release["tag_name"]
    if not re.fullmatch(r"build-[0-9]+", tag):
        raise DeployError(f"unexpected release name {tag!r}")
    return release


def build_number(tag):
    return int(tag.removeprefix("build-"))


def built_from_main(tag, digest):
    """Whether this repository's workflow built the file from a commit on main.

    Anyone who can push a branch can also publish a release, by hand or from a
    workflow on that branch. They can't add an artifact to a run on main.
    """
    artifacts = github(f"/actions/artifacts?name={ASSET}&per_page=100")["artifacts"]
    main = None
    for artifact in artifacts:
        if artifact.get("digest") != digest:
            continue
        run = github(f"/actions/runs/{int(artifact['workflow_run']['id'])}")
        if (
            run["path"] != WORKFLOW
            or run["event"] != "push"
            or run["head_branch"] != "main"
            or run["run_number"] != build_number(tag)
        ):
            continue
        # A tag called "main" would pass the checks above, so also make sure
        # that the commit is part of the branch.
        main = main or github("/branches/main")["commit"]["sha"]
        compared = github(f"/compare/{main}...{run['head_sha']}")
        if compared["status"] in ("identical", "behind"):
            return True
    return False


def download(release):
    """Unpacks a release into releases/<tag>, unless it is already there."""
    target = ROOT / "releases" / release["tag_name"]
    if target.exists():
        return target
    asset = next((a for a in release["assets"] if a["name"] == ASSET), None)
    if asset is None:
        raise DeployError(f"release {release['tag_name']} has no {ASSET}")
    data = fetch(asset["url"], "application/octet-stream")
    digest = "sha256:" + hashlib.sha256(data).hexdigest()
    if asset.get("digest") != digest:
        raise DeployError("the download does not match its checksum")
    if not built_from_main(release["tag_name"], digest):
        raise DeployError(
            f"{release['tag_name']} was not built from main, so it was not installed"
        )

    unpacked = ROOT / "releases" / ".unpacking"
    shutil.rmtree(unpacked, ignore_errors=True)
    unpacked.mkdir(parents=True)
    archive = ROOT / "releases" / ".download.tar.gz"
    archive.write_bytes(data)
    with tarfile.open(archive) as tar:
        tar.extractall(unpacked, filter="data")
    archive.unlink()
    for needed in ("tohdohboard-server", "web/index.html"):
        if not (unpacked / needed).is_file():
            raise DeployError(f"the release has no {needed}")
    unpacked.rename(target)
    return target


def current_release():
    link = ROOT / "current"
    return link.resolve() if link.is_symlink() else None


def switch_to(release_dir):
    new_link = ROOT / ".current-new"
    new_link.unlink(missing_ok=True)
    new_link.symlink_to(release_dir)
    new_link.replace(ROOT / "current")


def back_up(settings, label):
    """Copies the board's files; call it while the server is stopped."""
    files = sorted(settings.data_dir.glob("*.json"))
    if not files:
        return
    backups = ROOT / "backups"
    backups.mkdir(mode=0o700, exist_ok=True)
    target = backups / f"{time.strftime('%Y%m%dT%H%M%S')}-before-{label}"
    target.mkdir()
    for file in files:
        shutil.copy2(file, target)
    log(f"board backed up to {target}")
    for old in sorted(backups.iterdir())[:-KEEP_BACKUPS]:
        shutil.rmtree(old)


def responds(settings):
    # Not /api/data: loading the board can archive old tasks.
    for path in ("/api/archive", "/"):
        try:
            url = f"http://{settings.host}:{settings.port}{path}"
            with urllib.request.urlopen(url, timeout=5) as response:
                if response.status != 200:
                    return False
        except OSError:
            return False
    return True


def healthy(settings):
    """Waits until the same server process answers twice, a moment apart."""
    deadline = time.monotonic() + HEALTH_TIMEOUT
    while time.monotonic() < deadline:
        pid = systemctl("show", "--property=MainPID", "--value", SERVICE)
        if pid != "0" and responds(settings):
            time.sleep(STABLE_SECONDS)
            again = systemctl("show", "--property=MainPID", "--value", SERVICE)
            if again == pid and responds(settings):
                return True
        time.sleep(1)
    return False


def remove_old_releases(keep):
    releases = [p for p in (ROOT / "releases").iterdir() if not p.name.startswith(".")]
    releases.sort(key=lambda p: p.stat().st_ctime, reverse=True)
    for old in releases[KEEP_RELEASES:]:
        if old not in keep:
            shutil.rmtree(old)


def update(settings):
    """Installs the latest release. Returns whether the server runs it."""
    release = latest_release()
    tag = release["tag_name"]
    previous = current_release()
    if previous and previous.name == tag:
        return True
    if previous and build_number(tag) < build_number(previous.name):
        raise DeployError(f"{tag} is older than {previous.name}; not going back")
    failed = ROOT / "failed"
    if failed.exists() and failed.read_text().strip() == tag:
        log(f"skipping {tag}, which failed before; delete {failed} to retry it")
        return False

    new = download(release)
    log(f"updating from {previous.name if previous else 'nothing'} to {tag}")
    systemctl("stop", SERVICE)
    try:
        back_up(settings, tag)
        switch_to(new)
        systemctl("start", SERVICE)
        ok = healthy(settings)
    except (OSError, subprocess.CalledProcessError) as e:
        log(f"update error: {e}")
        ok = False
    if ok:
        failed.unlink(missing_ok=True)
        remove_old_releases(keep=(new, previous))
        log(f"now running {tag}")
        return True

    failed.write_text(tag + "\n")
    systemctl("stop", SERVICE, check=False)
    if previous:
        switch_to(previous)
        systemctl("start", SERVICE)
        state = "it responds" if healthy(settings) else "IT DOES NOT RESPOND EITHER"
        log(f"{tag} did not respond; went back to {previous.name}, and {state}")
    else:
        (ROOT / "current").unlink(missing_ok=True)
        log(f"{tag} did not respond")
    return False


def set_web_dir(settings):
    """Points the server's config at the web app of the current release."""
    wanted = str(ROOT / "current/web")
    if settings.web_dir == wanted:
        return
    line = f"web_dir = {json.dumps(wanted)}\n"
    text = settings.config.read_text() if settings.config.exists() else ""
    if settings.web_dir is None:
        text = line + text  # top-level keys must come before any [table]
    else:
        text = re.sub(r"(?m)^\s*web_dir\s*=.*\n?", lambda _: line, text, count=1)
    if tomllib.loads(text).get("web_dir") != wanted:
        raise DeployError(f"set web_dir = {wanted!r} in {settings.config} yourself")
    for folder in (settings.config.parent.parent, settings.config.parent):
        if not folder.exists():
            folder.mkdir()
            os.chown(folder, settings.uid, settings.gid)
    settings.config.write_text(text)
    os.chown(settings.config, settings.uid, settings.gid)


def port_in_use(settings):
    try:
        host = settings.host.strip("[]")
        socket.create_connection((host, settings.port), timeout=2).close()
        return True
    except OSError:
        return False


def install(settings):
    if platform.machine() != "x86_64":
        raise DeployError("releases are built for x86_64 only")
    service_active = systemctl("is-active", SERVICE, check=False) == "active"
    if port_in_use(settings) and not service_active:
        raise DeployError(
            f"another program uses port {settings.port}. If it is the old server, "
            "stop it first (for pm2: `pm2 delete <name>`, then `pm2 save`)"
        )
    latest_release()  # fails here, before anything changes, if there is none

    # Put these back if the first release doesn't start.
    unit = UNIT_DIR / SERVICE
    originals = {
        path: path.read_text() if path.exists() else None
        for path in (unit, settings.config)
    }
    first_install = current_release() is None

    (ROOT / "releases").mkdir(parents=True, exist_ok=True)
    script = ROOT / "tohdoh_deploy.py"
    if Path(__file__).resolve() != script:
        shutil.copyfile(__file__, script)
    if not settings.data_dir.exists():
        settings.data_dir.mkdir(parents=True)
        os.chown(settings.data_dir, settings.uid, settings.gid)
    values = {
        "user": settings.user,
        "root": ROOT,
        "data_dir": settings.data_dir,
        "config_dir": settings.config.parent,
    }
    set_web_dir(settings)
    unit.write_text(SERVICE_UNIT.format(**values))
    (UNIT_DIR / UPDATE_SERVICE).write_text(UPDATE_UNIT.format(**values))
    (UNIT_DIR / UPDATE_TIMER).write_text(TIMER_UNIT)
    systemctl("daemon-reload")

    try:
        ok = update(settings)
    except Exception as e:
        log(f"update error: {e}")
        ok = False
    if not ok and first_install:
        for path, text in originals.items():
            if text is None:
                path.unlink(missing_ok=True)
            else:
                path.write_text(text)
        (ROOT / "failed").unlink(missing_ok=True)
        systemctl("daemon-reload")
        if service_active:
            systemctl("restart", SERVICE)
        raise DeployError("not installed; the previous setup was put back")

    # An update already restarted the server; this applies unit file changes
    # when the script is installed again and there was no new release.
    systemctl("enable", SERVICE)
    if not first_install:
        systemctl("restart", SERVICE)
    systemctl("enable", "--now", UPDATE_TIMER)
    log(f"installed. The board is at http://<this server>:{settings.port}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("command", choices=("install", "update"))
    parser.add_argument(
        "--user",
        default=os.environ.get("SUDO_USER"),
        help="the user the server runs as (default: the one who called sudo)",
    )
    args = parser.parse_args()
    if os.geteuid() != 0:
        parser.error("run this with sudo")
    if not args.user or args.user == "root":
        parser.error("pass --user with a normal user, not root")
    os.umask(0o022)
    try:
        settings = Settings(args.user)
        ROOT.mkdir(exist_ok=True)
        with open(ROOT / ".lock", "w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            if args.command == "install":
                install(settings)
            elif not update(settings):
                sys.exit(1)
    except DeployError as e:
        sys.exit(f"error: {e}")


if __name__ == "__main__":
    main()
