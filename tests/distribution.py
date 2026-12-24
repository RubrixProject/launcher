"""Run with Python 3 on Windows. The programs under test inherit no developer PATH.
Arguments are a trusted bundle, a signed game, its matching web folder, an update,
a conflicting release and a new folder below build/. No interactive windows.
"""
import contextlib
import functools
import http.server
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import threading

bundle, package, site, update, conflict, work = map(lambda value: Path(value).resolve(), sys.argv[1:])
work.mkdir(parents=True, exist_ok=False)
flags = subprocess.CREATE_NO_WINDOW
env = {k: os.environ[k] for k in ("TEMP", "TMP", "SystemRoot", "USERPROFILE", "LOCALAPPDATA")}
env["PATH"] = str(Path(env["SystemRoot"]) / "System32")
first, other = (work / "host", work / "guest")
for home in (first, other):
    shutil.copytree(bundle, home / "Rubrix")
    (home / "data").mkdir()


def command(home, *args):
    return [home / "Rubrix/rubrix.exe", *args, "--data", home / "data"]


def run(home, *args, ok=True):
    done = subprocess.run(command(home, *args), cwd=home, env=env, capture_output=True, timeout=100, creationflags=flags)
    assert (done.returncode == 0) == ok, (args, done.stdout[-500:], done.stderr[-500:])
    if not ok:
        assert json.loads(done.stderr)["error"]
    return [json.loads(line) for line in done.stdout.splitlines()]


@contextlib.contextmanager
def host(home, *args):
    cmd = command(home, "host", *args, "--seconds", "90", "--discovery", "0")
    with subprocess.Popen(cmd, cwd=home, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=flags) as p:
        try:
            line = p.stdout.readline()
            assert line, p.stderr.read()
            yield json.loads(line)
        finally:
            p.terminate()
            p.wait(timeout=5)


def checked_game(home, slot):
    outcome = run(home, "play", slot, "--ticks", "45", "--away")[-1]["events"]
    summary = next(v for v in outcome if v.get("event") == "summary")
    assert summary["ticks"] == 45 and summary["tables"]["Visitor"] == 1
    assert summary["pictures"]["frames"] > 0 and not summary["failures"]
    return summary


raw = package.read_bytes()
assert b"project.json" not in raw and os.environ["USERPROFILE"].lower().encode() not in raw.lower()
manifest = (site / "manifest.rbix").read_bytes()
files = json.loads(manifest[108:])["11"]
assert raw == manifest + b"".join((site / name).read_bytes() for name, _ in files)
bad = work / "bad.rbix"
for damaged in (raw[:11], raw[:108], raw[:-1], raw+b"x", raw[:8]+b"\xff"*4, raw[:47]+bytes([raw[47]^1])+raw[48:]):
    bad.write_bytes(damaged)
    run(first, "inspect", bad, ok=False)
bad.write_bytes(raw[:-1]+bytes([raw[-1]^1]))
run(first, "install", bad, "--yes", ok=False)
assert not run(first, "list")
run(first, "clear")
assert run(first, "storage")[0]["cache"] == 0
shutil.copytree(site, work / "incomplete")
(work / "incomplete" / files[0][0]).rename(work / "incomplete" / "wrong")
run(first, "inspect", work / "incomplete", ok=False)
run(first, "install", package, ok=False)
runtime = first / "Rubrix/runtimes/1-0.4-0"
runtime.rename(runtime.with_name("unavailable"))
run(first, "install", package, "--yes", ok=False)
runtime.with_name("unavailable").rename(runtime)
assert not run(first, "list")
print("Rejected damage, oversized length, invalid signature, missing object, missing runtime and missing consent")
local = first / "copy.rbix"
shutil.copyfile(package, local)
slot = run(first, "install", local, "--yes")[-1]["installed"]
assert run(first, "install", site, "--yes")[-1]["fetched"] == 0
local.unlink()
checked_game(first, slot)
checked_game(first, slot)
run(first, "install", conflict, "--yes", ok=False)
new = run(first, "install", update, "--yes")[-1]
assert new["installed"] != slot and 0 < new["fetched"] < len(raw)-len(manifest)
assert len(run(first, "list")) == 2
run(first, "remove", new["installed"], "--yes")
assert len(run(first, "list")) == 1
body = first / "data/objects" / files[1][0]
body.write_bytes(b"damaged")
run(first, "play", slot, "--ticks", "1", ok=False)
assert run(first, "install", package, "--yes")[-1]["fetched"] == files[1][1]
print("Offline restart, side-by-side update, conflict, removal and selective repair passed")
with host(first, slot, "--rooms", "2", "--seats", "6") as info:
    link = info["link"]
    assert run(other, "discover", "--local", "--discovery", str(info["discovery"]))[0][0][0] == link
    run(other, "inspect", link[:-1]+("1" if link[-1]=="0" else "0"), ok=False)
    address = link.split("/")[3].split(":")
    with socket.create_connection((address[0],int(address[1])),timeout=4) as sock:
        sock.sendall(b"RBIX0 GET "+b"0"*64+b" 0\n")
        assert not sock.recv(4)
    run(first, "remove", slot, "--yes", ok=False)
    run(other, "join", link, "--yes", "--pause-after", "330000", "--ticks", "5", ok=False)
    assert not run(other, "list")
    assert run(other, "storage")[0]["cache"] >= 330000
    player = subprocess.Popen(command(first, "join", link, "--yes", "--room", "2", "--ticks", "300", "--away"),
                              cwd=first, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, creationflags=flags)
    with player:
        for i in range(2):
            events = run(other, "join", link, "--yes", "--room", "2", "--ticks", "75", "--away")
            assert (events[1]["resumed"] > 0 if i == 0 else events[1]["fetched"] == 0)
            status = events[-1]["events"]
            assert any("control" in v for v in status)
            assert any(v.get("last_state", 0) and v.get("remote_frames", 0) for v in status), status
        lines, errors = player.communicate(timeout=30)
        assert not player.returncode, errors
        assert any(v.get("remote_frames",0) for v in json.loads(lines.splitlines()[-1])["events"])
print("Discovered and pinned a room, rejected an unknown digest, resumed, saw each other and rejoined with zero body bytes")
run(other, "remove", slot, "--yes")
assert run(other,"storage")[0]["installed"] == 0


class Static(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/moved.rbix":
            self.send_response(302)
            self.send_header("Location", "/game.rbix")
            self.end_headers()
        else:
            super().do_GET()

    def copyfile(self, source, outputfile):
        with contextlib.suppress(ConnectionError):
            super().copyfile(source, outputfile)


public = work / "web"
shutil.copytree(site, public / "folder")
shutil.copyfile(package, public / "game.rbix")
with http.server.ThreadingHTTPServer(("127.0.0.1",0), functools.partial(Static,directory=public)) as httpd:
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    base = f"rubrix://install/http://127.0.0.1:{httpd.server_port}/"
    try:
        run(other, "inspect", base+"moved.rbix", ok=False)
        for url in ("folder/", "game.rbix"):
            result = run(other, "install", base+url, "--yes")[-1]
            assert result["fetched"] == len(raw)-len(manifest)
            assert run(other, "install", base+url, "--yes")[-1]["fetched"] == 0
            run(other, "remove", slot, "--yes")
    finally:
        httpd.shutdown()
        thread.join(timeout=3)
print("Static folder and single-file links installed. Redirect refused.")
