"""Benchmark the complete preview RPC on two local binaries using a private library."""
from pathlib import Path
from PIL import Image
import base64, io, json, os, statistics, subprocess, sys, tempfile, time

spatial = {
    "viewer360": {"rotate":[12,-70,8]},
    "reorient360": {"rotate":[18,45,22]},
    "vrcombined": {"flatten":True,"rotate":[-25,-70,22]},
    "polar": {"angle":90},
    "hexagontilerotate": {"rotate":145},
    "hexagontileshift": {"strength":0.21},
    "hexagontiling": {"texTwirl":90},
    "hexgrid": {"angle":25},
    "cube": {"rotate":[18,28,5]},
    "glow": {},
    "bend":{"amount":70},
    "fractalwarp":{"strength":0.55},
    "volumetricclouds":{"camera":[23,60,-140]},
    "halftone":{"angle":23},
}


def measure(binary, key):
    with tempfile.TemporaryDirectory(prefix="exo-preview-") as d:
        env=dict(os.environ,EXOMOTION_PROJECT_PATH=d+"/active.json",EXOMOTION_PROJECTS_DIR=d+"/library")
        p=subprocess.Popen([str(binary),"mcp-stdio"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,env=env)
        def call(method,**args):
            payload=dict(jsonrpc="2.0",id=1,method="tools/call",params=dict(name=method,arguments=args))
            p.stdin.write((json.dumps(payload)+"\n").encode())
            p.stdin.flush()
            r=json.loads(p.stdout.readline())["result"]
            assert not r.get("isError"),r["content"][0]["text"][:130]
            return r
        try:
            call("project_create",title="Chart",width=320,height=180,fps=24)
            raw=Path("app/assets/effect-chart.png").read_bytes()
            layer=call("image_add",name="chart.png",data_url="data:image/png;base64,"+base64.b64encode(raw).decode())["structuredContent"]["layer_id"]
            before=call("project_preview",frame=0,max_size=320)["content"][1]["data"]
            values={"strength":0.2} if key=="boxblur" else {"stops" if "baseline" in str(binary) else "exposure":1}
            call("layer_effect_add",layer_id=layer,effect_type=key,parameters=spatial.get(key, values))
            timings=[]
            for f in range(21):
                start=time.monotonic_ns()
                preview=call("project_preview",frame=f,max_size=320)["content"][1]["data"]
                if f:timings.append((time.monotonic_ns()-start)/1e6)
            stats=Path(f"/proc/{p.pid}/status").read_text()
            def center(data):
                img=Image.open(io.BytesIO(base64.b64decode(data)))
                return img.getpixel((img.width//2,img.height//2))
            t=statistics.median(timings)
            return dict(effect=key,median_ms=round(t,2),rpc_per_sec=round(1000/t,2),peak_RSS_KiB=int(stats.split("VmHWM:")[1].split()[0]),center_in=center(before),center_out=center(preview),different=before!=preview)
        finally:
            p.stdin.close()
            p.wait(timeout=10)

for exe in sys.argv[1:]:
    if exe == "--spatial":
        continue
    for effect in (spatial if "--spatial" in sys.argv else ("boxblur","exposure")):
        print(exe,json.dumps(measure(exe,effect)),flush=True)
