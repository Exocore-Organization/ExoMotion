"""Sample editor startup and DRM client memory on Linux. Run in a desktop session."""
from collections import defaultdict
from pathlib import Path
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time


def sample(pid):
    process = Path("/proc") / str(pid)
    status = (process / "status").read_text()
    rss = int(status.split("VmRSS:")[1].split()[0])
    peak = int(status.split("VmHWM:")[1].split()[0])
    memory = defaultdict(int)
    seen = set()
    render = False
    for fd in (process / "fd").iterdir():
        try:
            if "renderD" not in str(fd.readlink()):
                continue
            render = True
            data = (process / "fdinfo" / fd.name).read_text()
        except (FileNotFoundError, PermissionError):
            continue
        client = re.search(r"drm-client-id:\s+(\d+)", data)
        if not client or client[1] in seen:
            continue
        seen.add(client[1])
        for name, size in re.findall(r"drm-(total-\S+|resident-\S+):\s+(\d+)\s+KiB", data):
            memory[name] += int(size)
    return rss, peak, render, memory


def measure(binary):
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = str(s.getsockname()[1])
    with tempfile.TemporaryDirectory(prefix="exo-window-") as folder:
        env = dict(os.environ, EXOMOTION_PROJECT_PATH=folder+"/active.json",
                   EXOMOTION_PROJECTS_DIR=folder+"/library", EXOMOTION_MCP_PORT=port)
        start = time.monotonic()
        peak_drm = defaultdict(int)
        first = None
        with subprocess.Popen([str(binary)], env=env, stdout=subprocess.DEVNULL) as p:
            try:
                for _ in range(80):
                    if p.poll() is not None:
                        raise RuntimeError(f"Editor exited early with code {p.returncode}")
                    rss, peak, render, memory = sample(p.pid)
                    if first is None and render:
                        first = round(time.monotonic() - start, 3)
                    for name, size in memory.items():
                        peak_drm[name] = max(peak_drm[name], size)
                    time.sleep(0.05)
                return dict(binary=str(binary), bytes=binary.stat().st_size, first_render_fd_s=first,
                            last_rss_KiB=rss, peak_rss_KiB=peak, drm_peak_KiB=dict(peak_drm))
            finally:
                p.terminate()
                p.wait(timeout=10)


for executable in sys.argv[1:]:
    print(json.dumps(measure(Path(executable).resolve())), flush=True)
