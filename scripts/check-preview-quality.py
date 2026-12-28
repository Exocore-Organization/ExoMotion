"""Check live quality changes and persistence in an isolated desktop editor."""

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.request


def check(binary, folder, restart):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = str(sock.getsockname()[1])
    env = dict(os.environ, HOME=folder, XDG_CONFIG_HOME=folder, XDG_DATA_HOME=folder,
               EXOMOTION_MCP_PORT=port, EXOMOTION_PROJECT_PATH=folder + "/active.json",
               EXOMOTION_PROJECTS_DIR=folder + "/projects")
    http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def call(tool, **args):
        data = dict(jsonrpc="2.0", id=1, method="tools/call",
                    params=dict(name=tool, arguments=args))
        request = urllib.request.Request(
            "http://127.0.0.1:" + port + "/mcp", json.dumps(data).encode(),
            {"Content-Type": "application/json"})
        with http.open(request, timeout=10) as response:
            result = json.load(response)["result"]
        if result.get("isError"):
            raise RuntimeError(result["content"][0]["text"])
        return result["structuredContent"]

    def expect(page, mode, revision=None):
        sizes = {"Full": [1920, 1080], "Half": [960, 540], "Quarter": [480, 270]}
        deadline = time.monotonic() + 20
        view = {}
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError("Editor stopped")
            time.sleep(0.2)
            try:
                view = call("home_get")["ui"]["observed"] or {}
            except urllib.error.URLError:
                continue
            if revision is not None and view.get("revision") != revision:
                continue
            if view.get("page", "").lower() != page or view.get("preview_mode") != mode:
                continue
            if view.get("low_quality_preview") != (mode == "Quarter"):
                continue
            dims = view.get("preview_resolution")
            if page == "editor":
                if not view.get("editor", {}).get("playing"):
                    continue
                if dims not in sizes.values() or dims != sizes.get(mode, dims):
                    continue
            print(page, mode, dims if page == "editor" else "", flush=True)
            return
        raise RuntimeError(f"Expected {page} {mode}, observed {str(view)[:500]}")

    def play(mode=None):
        settings = {"playing": True, "looping": True}
        if mode:
            settings["preview_mode"] = mode
        change = call("editor_view", **settings)
        expect("editor", mode or "Quarter", change["revision"])

    with subprocess.Popen([binary], env=env) as proc:
        try:
            if restart:
                expect("home", "Quarter")
                return
            expect("home", "Auto")
            call("project_create", title="Quality test", width=1920, height=1080, fps=30)
            layer = call("layer_add", kind="text", name="Title", text="Test",
                         start_frame=0, end_frame=180)["layer"]
            call("layer_effect_add", layer_id=layer["id"], effect_type="boxblur",
                 parameters={"strength": 0.09})
            for mode in ("Full", "Half", "Quarter", "Auto", "Full"):
                play(mode)
            change = call("home_navigate", page="home", low_quality_preview=True)
            expect("home", "Quarter", change["revision"])
            play()
            change = call("home_navigate", page="home")
            expect("home", "Quarter", change["revision"])
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="exo-quality-") as tmp:
        for restart in (False, True):
            check(args.binary.resolve(), tmp, restart)
