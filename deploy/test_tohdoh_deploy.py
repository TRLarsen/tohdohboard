"""Tests for tohdoh_deploy.py, with small real servers and a stand-in systemctl."""

import hashlib
import http.server
import io
import os
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading
import unittest
import urllib.request
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent))
import tohdoh_deploy as deploy

GOOD_SERVER = """#!{python}
import http.server
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"{tag}")
    def log_message(self, *args): pass
http.server.HTTPServer(("127.0.0.1", {port}), Handler).serve_forever()
"""
BROKEN_SERVER = "#!{python}\nraise SystemExit(1)\n"


class FakeSystemctl:
    """Runs whatever the service unit's ExecStart points at."""

    def __init__(self, units):
        self.units, self.process, self.calls = units, None, []

    def running(self):
        return self.process is not None and self.process.poll() is None

    def __call__(self, command, *args, check=True):
        self.calls.append((command, *args))
        if command in ("stop", "restart") and self.process:
            self.process.kill()
            self.process.wait()
            self.process = None
        if command in ("start", "restart") and not self.running():
            unit = (self.units / deploy.SERVICE).read_text()
            program = unit.split("ExecStart=", 1)[1].split("\n", 1)[0]
            self.process = subprocess.Popen([program], stderr=subprocess.DEVNULL)
        if command == "is-active":
            return "active" if self.running() else "inactive"
        if command == "show":
            return str(self.process.pid) if self.running() else "0"
        return ""


class DeployTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name).resolve()
        self.root, self.units = self.base / "opt", self.base / "units"
        self.root.mkdir()
        self.units.mkdir()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        config = self.base / "home/.config/tohdohboard/config.toml"
        config.parent.mkdir(parents=True)
        config.write_text(f'bind = "0.0.0.0:{self.port}"\n[archive]\nafter_days = 3\n')
        data = self.base / "home/.tohdohboard"
        data.mkdir()
        (data / "data.json").write_text('{"tasks": []}')

        self.systemctl = FakeSystemctl(self.units)
        self.addCleanup(self.systemctl, "stop")
        self.release = None
        self.run = {}
        self.compared = "behind"
        account = mock.Mock(
            pw_uid=os.getuid(), pw_gid=os.getgid(), pw_dir=str(self.base / "home")
        )
        for target, name, value in (
            (deploy, "ROOT", self.root),
            (deploy, "UNIT_DIR", self.units),
            (deploy, "HEALTH_TIMEOUT", 3),
            (deploy, "STABLE_SECONDS", 0.2),
            (deploy, "systemctl", self.systemctl),
            (deploy, "latest_release", lambda: self.release),
            (deploy, "fetch", lambda url, accept: self.archive),
            (deploy, "github", self.github),
            (deploy, "log", lambda message: None),
            (deploy.platform, "machine", lambda: "x86_64"),
            (deploy.pwd, "getpwnam", lambda user: account),
        ):
            patch = mock.patch.object(target, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def publish(self, tag, server=GOOD_SERVER):
        program = server.format(python=sys.executable, tag=tag, port=self.port)
        buffer = io.BytesIO()
        with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
            for name, text in (
                ("./tohdohboard-server", program),
                ("./web/index.html", tag),
            ):
                info = tarfile.TarInfo(name)
                info.size, info.mode = len(text), 0o755
                tar.addfile(info, io.BytesIO(text.encode()))
        self.archive = buffer.getvalue()
        digest = "sha256:" + hashlib.sha256(self.archive).hexdigest()
        asset = {"name": deploy.ASSET, "url": "asset", "digest": digest}
        self.release = {"tag_name": tag, "assets": [asset]}
        self.artifact = {"digest": digest, "workflow_run": {"id": 7}}
        self.run = {
            "path": deploy.WORKFLOW,
            "event": "push",
            "head_branch": "main",
            "run_number": int(tag.removeprefix("build-")),
            "head_sha": "abc",
        }

    def github(self, path):
        if path.startswith("/actions/artifacts?"):
            return {"artifacts": [self.artifact]}
        return {
            "/actions/runs/7": self.run,
            "/branches/main": {"commit": {"sha": "def"}},
            "/compare/def...abc": {"status": self.compared},
        }[path]

    def settings(self):
        return deploy.Settings("someone")

    def served(self):
        url = f"http://127.0.0.1:{self.port}/"
        with urllib.request.urlopen(url, timeout=5) as response:
            return response.read().decode()

    def test_install_then_update(self):
        self.publish("build-1")
        deploy.install(self.settings())
        self.assertEqual(self.served(), "build-1")
        config = self.settings()
        self.assertEqual(config.web_dir, str(self.root / "current/web"))
        self.assertIn("after_days = 3", config.config.read_text())

        self.publish("build-2")
        self.assertTrue(deploy.update(self.settings()))
        self.assertEqual(self.served(), "build-2")
        backups = list((self.root / "backups").glob("*-before-build-2/data.json"))
        self.assertEqual([b.read_text() for b in backups], ['{"tasks": []}'])

    def test_no_restart_without_a_new_release(self):
        self.publish("build-1")
        deploy.install(self.settings())
        self.systemctl.calls.clear()
        self.assertTrue(deploy.update(self.settings()))
        self.assertEqual(self.systemctl.calls, [])

    def test_broken_release_is_rolled_back_and_not_retried(self):
        self.publish("build-1")
        deploy.install(self.settings())
        self.publish("build-2", BROKEN_SERVER)
        self.assertFalse(deploy.update(self.settings()))
        self.assertEqual(self.served(), "build-1")

        self.systemctl.calls.clear()
        self.assertFalse(deploy.update(self.settings()))
        self.assertEqual(self.systemctl.calls, [])

        self.publish("build-3")
        self.assertTrue(deploy.update(self.settings()))
        self.assertEqual(self.served(), "build-3")

    def test_bad_checksum_leaves_the_server_running(self):
        self.publish("build-1")
        deploy.install(self.settings())
        self.publish("build-2")
        self.archive += b"x"
        with self.assertRaises(deploy.DeployError):
            deploy.update(self.settings())
        self.assertEqual(self.served(), "build-1")

    def test_only_builds_from_main_are_installed(self):
        self.publish("build-1")
        deploy.install(self.settings())
        for change in (
            {"event": "pull_request"},
            {"head_branch": "other"},
            {"path": ".github/workflows/other.yml"},
            {"run_number": 9},
            {"compared": "ahead"},  # a tag called main, on another commit
            {"compared": "diverged"},
            {"digest": "sha256:0"},  # published without an artifact
        ):
            with self.subTest(change):
                self.publish("build-2")
                self.compared = change.pop("compared", "behind")
                self.artifact.update(
                    {k: change.pop(k) for k in ("digest",) if k in change}
                )
                self.run.update(change)
                with self.assertRaisesRegex(deploy.DeployError, "not built from main"):
                    deploy.update(self.settings())
                self.assertEqual(self.served(), "build-1")

    def test_an_older_release_is_not_installed(self):
        self.publish("build-10")
        deploy.install(self.settings())
        self.publish("build-9")
        with self.assertRaisesRegex(deploy.DeployError, "older"):
            deploy.update(self.settings())
        self.assertEqual(self.served(), "build-10")

    def test_failed_first_install_restores_the_old_setup(self):
        old_server = self.base / "old-server"
        old_server.write_text(
            GOOD_SERVER.format(python=sys.executable, tag="old", port=self.port)
        )
        old_server.chmod(0o755)
        unit = self.units / deploy.SERVICE
        unit.write_text(f"ExecStart={old_server}\n")
        self.systemctl("start", deploy.SERVICE)
        self.assertTrue(deploy.healthy(self.settings()))
        config = self.settings().config
        before = unit.read_text(), config.read_text()

        self.publish("build-1", BROKEN_SERVER)
        with self.assertRaises(deploy.DeployError):
            deploy.install(self.settings())
        self.assertEqual((unit.read_text(), config.read_text()), before)
        self.assertTrue(deploy.healthy(self.settings()))
        self.assertEqual(self.served(), "old")

    def test_install_refuses_a_port_used_by_another_program(self):
        self.publish("build-1")
        with socket.socket() as other:
            other.bind(("127.0.0.1", self.port))
            other.listen()
            with self.assertRaisesRegex(deploy.DeployError, "pm2"):
                deploy.install(self.settings())
        self.assertEqual(list(self.units.iterdir()), [])


class FetchTest(unittest.TestCase):
    def test_token_is_not_sent_to_the_redirect_target(self):
        seen = {}

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                seen[self.path] = self.headers.get("Authorization")
                self.send_response(302 if self.path == "/asset" else 200)
                self.send_header("Location", "/file")
                self.end_headers()

            def log_message(self, *args):
                pass

        server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with tempfile.NamedTemporaryFile("w") as token:
            token.write("secret\n")
            token.flush()
            with mock.patch.object(deploy, "TOKEN_FILE", Path(token.name)):
                deploy.fetch(f"http://127.0.0.1:{server.server_port}/asset", "*/*")
        self.assertEqual(seen, {"/asset": "Bearer secret", "/file": None})


if __name__ == "__main__":
    unittest.main()
