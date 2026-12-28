"""Exercise effect edits through a native stdio server in an isolated project.

This checks round-trips, layer compatibility and animation values. It does not
decide whether a renderer is visually correct. See export/effect_checks.rs.
"""
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageChops, ImageStat, ImageDraw, ImageFont

root = Path(__file__).resolve().parents[1]
binary = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "target/release/exomotion"
output = root / "target/effect-audit/mcp-roundtrip.json"
output.parent.mkdir(exist_ok=True, parents=True)


detail = "--detail" in sys.argv
full_color = "--full-color" in sys.argv
automatic = "--automatic" in sys.argv
if automatic and ("--video" not in sys.argv or detail or full_color):
    raise SystemExit("Use --automatic with --video and no override")
if full_color and detail:
    raise SystemExit("Choose either --detail or --full-color")
if (full_color or detail) and ("--video" not in sys.argv or {"--controls","--pixels"}.intersection(sys.argv)):
    raise SystemExit("--detail requires --video and a matching base video report")
SIDE = 384 if detail else 128
frames_dir = output.parent / ("remote-automatic" if automatic else "remote-detail" if detail else "remote-444" if full_color else "remote")


spatial_keys = ("polar","hexagontilerotate","hexagontileshift","hexagontiling","hexgrid")


sphere_keys = ("reorient360","viewer360","vrcombined")
showcase=("cube","torus","bend","fractalwarp","datamosh","glass","halftone","glow","textpath","texttransform","repeatalongpath","echo")


def spatial_demo(keys=spatial_keys, name="spatial"):
    # Remux the native samples without altering the pixels or cadence.
    clips = [frames_dir / (key + ".mp4") for key in keys]
    index = frames_dir / (name+".ffconcat")
    index.write_text("ffconcat version 1.0\n"+"".join(f"file {clip.name}\n" for clip in clips))
    dest = root/"docs/effect-checks"/(name+".mp4")
    subprocess.run(["ffmpeg","-v","error","-y","-f","concat","-i",str(index),
                    "-c","copy","-movflags","+faststart",str(dest)], check=True,timeout=30)
    def decode(path):
        return subprocess.check_output(["ffmpeg","-v","error","-threads","1","-i",str(path),
                                        "-fps_mode","passthrough","-pix_fmt","rgb24","-f","rawvideo","-"],
                                       timeout=30)
    combined = decode(dest)
    assert len(combined)==len(clips)*13*SIDE*SIDE*3
    assert combined==b"".join(decode(path) for path in clips)


def track_value(p):
    v = p["default"]
    match p["type"]:
        case "float" | "angle":
            high = min(v + 1, p.get("max", v + 1))
            return high if high != v else max(v - 1, p.get("min", v - 1))
        case "color":
            return "#ff17b1e3"
        case "point":
            return [min(v[0] + 0.125, p.get("max", v[0]+1)), v[1]]
        case "wheel":
            return [45, 0.8, 0.1]
        case "xyz":
            return [15,-65,20]
        case "quaternion":
            return [0,-0.5,0,0.8660254]
        case "choice":
            return (int(v) + 1) % len(p["options"])
        case "switch":
            return not v
        case _:
            return v


def temporary_movie(request):
    # Exercise the same temporary native MP4 download available to remote users.
    # Only the small measurements survive the isolated test project.
    options = {} if automatic else {"chroma":"444" if full_color else "420"}
    ticket = request("project_export", format="mp4", **options)["id"]
    try:
        deadline = time.monotonic() + 120
        while True:
            status = request("export_status", id=ticket)
            if status["progress"] == 100:
                break
            assert time.monotonic() < deadline, status
            time.sleep(0.06)
        assert status["temporary"] and 0 < status["bytes"] < 4*1024*1024
        movie = bytearray()
        while len(movie) < status["bytes"]:
            chunk = request("export_download", id=ticket, offset=len(movie))
            movie.extend(base64.b64decode(chunk["data_base64"], validate=True))
            assert len(movie) == chunk["next_offset"]
        assert chunk["eof"] and len(movie) == status["bytes"]
    finally:
        assert request("export_discard", id=ticket)["discarded"]
    return movie


def decoded_errors(request, key, frames):
    movie = temporary_movie(request)
    if key == "textblips":
        import array
        pcm = subprocess.run(["ffmpeg","-v","error","-i","pipe:0","-map","0:a:0",
                              "-ac","1","-ar","24000","-f","s16le","-"],
                             input=movie,stdout=subprocess.PIPE,check=True,timeout=30).stdout
        samples = array.array("h",pcm)
        if sys.byteorder != "little":
            samples.byteswap()
        assert len(samples) >= 12000 and max(map(abs,samples)) > 100, "Missing text blips in MP4"
        print("textblips decoded audio samples", len(samples), "peak", max(map(abs,samples)), flush=True)
    info = subprocess.run(["ffprobe","-v","error","-select_streams","v:0",
                           "-show_entries","stream=pix_fmt,codec_name","-of","json","pipe:0"],
                          input=movie,stdout=subprocess.PIPE,check=True,timeout=30)
    fmt = "yuv444p" if full_color or (automatic and key != "textblips") else "yuv420p"
    assert json.loads(info.stdout)["streams"] == [dict(codec_name="h264",pix_fmt=fmt)], key
    decoded = subprocess.run(["ffmpeg", "-v", "error", "-threads", "1", "-i", "pipe:0",
                              "-filter_threads", "1", "-frames:v", "14", "-pix_fmt", "rgb24",
                              "-f", "rawvideo", "-"], input=movie, stdout=subprocess.PIPE,
                             timeout=30, check=True).stdout
    stride = SIDE*SIDE*3
    assert len(decoded) == 13*stride, (key, len(decoded)//stride)
    scores = []
    audit = frames_dir
    audit.mkdir(exist_ok=True)
    if key in spatial_keys+sphere_keys+showcase and not (detail or full_color):
        (audit/(key+".mp4")).write_bytes(movie)
    for n, preview in zip((0,6,12), frames):
        png = Image.frombytes("RGBA", (SIDE,SIDE),preview)
        expected = Image.new("RGB", png.size)
        expected.paste(png, mask=png.getchannel("A"))
        actual = Image.frombytes("RGB", png.size, decoded[n*stride:(n+1)*stride])
        if n==12:
            expected.save(audit/(key+"-preview.png"))
            actual.save(audit/(key+"-mp4.png"))
        mae = ImageStat.Stat(ImageChops.difference(expected,actual)).mean
        scores.append(round(sum(mae)/3,4))
    if max(scores) >= 9 or full_color:
        # Keep diagnostic frames for the comparison sheet. The endpoint can
        # be fully transparent, especially after a completed dissolve.
        for i,n in enumerate((0,6,12)):
            png=Image.frombytes("RGBA",(SIDE,SIDE),frames[i])
            expected=Image.new("RGB",png.size)
            expected.paste(png,mask=png.getchannel("A"))
            expected.save(audit/f"{key}-preview-{n}.png")
            actual=Image.frombytes("RGB",png.size,decoded[n*stride:(n+1)*stride])
            actual.save(audit/f"{key}-mp4-{n}.png")
    # Match the actual encoder profile. Independently account for the loss due solely
    # to subsampling. Keep the raw error as a separate required check.
    rgb = bytearray()
    for preview in frames[:3]:
        png = Image.frombytes("RGBA", (SIDE,SIDE), preview)
        expected = Image.new("RGB", png.size)
        expected.paste(png, mask=png.getchannel("A"))
        rgb.extend(expected.tobytes())
    limited = subprocess.run(["ffmpeg","-v","error","-threads","1","-f","rawvideo",
                              "-s",f"{SIDE}x{SIDE}","-pix_fmt","rgb24","-i","pipe:0",
                              "-filter_threads","1","-vf",f"format={fmt},format=rgb24",
                              "-pix_fmt","rgb24","-f","rawvideo","-"],input=rgb,
                             stdout=subprocess.PIPE,check=True,timeout=30).stdout
    assert len(limited)==3*stride
    residual = []
    for i, n in enumerate((0,6,12)):
        ref = Image.frombytes("RGB",(SIDE,SIDE),limited[i*stride:(i+1)*stride])
        actual = Image.frombytes("RGB",(SIDE,SIDE),decoded[n*stride:(n+1)*stride])
        residual.append(round(sum(ImageStat.Stat(ImageChops.difference(ref,actual)).mean)/3,4))
    return scores, residual


def comparison_sheet(results):
    audit = frames_dir
    keys = ["exposure","boxblur","cartoon","advancedchromakey","motionblur","timequant","autoshake",
            "linearrepeat","radialrepeat","gridrepeat","scatterrepeat","offset","stretchaxis","wavewarp"]
    keys = [k for k in keys + ["fractalridges", *spatial_keys, *sphere_keys] if k in results]
    font = ImageFont.truetype("DejaVuSans.ttf",14)
    canvas = Image.new("RGB",(870,36+180*((len(keys)+1)//2)), "#111522")
    draw = ImageDraw.Draw(canvas)
    for i in (0,1):
        for j, label in enumerate(("Default","MCP edit","MP4")):
            draw.text((i*435+j*140+12,8), label,font=font,fill="white")
    for i, key in enumerate(keys):
        x,y = 435*(i%2)+12,36+180*(i//2)
        row = results[key]
        for j, suffix in enumerate(("default","preview","mp4")):
            with Image.open(audit/f"{key}-{suffix}.png") as im:
                canvas.paste(im,(x+j*140,y))
        draw.text((x,y+136),f"{key}   ·   {row['track']}   ·   MAE {row['mp4_rgb_mae'][-1]:.2f}",
                  font=font,fill="#80e3d3")
    canvas.save(root/"docs/effect-checks/remote-export.png")


def check_pixels(request, key, args, props):
    # An independent single-control probe with all other parameters at default.
    # A conditional control can be inactive here. Never infer correctness from
    # one changed pixel or mark a control broken solely because of this test.
    output = {}
    baseline = request("project_preview",frame=6,max_size=SIDE)
    for prop in props:
        k, val = prop["id"], prop["default"]
        match prop["type"]:
            case "angle" | "float":
                lo,hi = prop["min"],prop["max"]
                delta = min(hi-lo, 37 if prop["type"]=="angle" else max(
                    min((hi-lo)*0.31, 1+abs(val)*0.6), prop.get("step", 0.05)))
                sample = min(hi,val+delta) if hi-val >= delta*0.5 else max(lo,val-delta)
                if val==round(val) and prop.get("step")==1:
                    sample=round(sample)
            case "point":
                lo,hi=prop.get("min",-100),prop.get("max",100)
                sample = [max(lo,min(hi,v+d)) for v,d in zip(val,[min(17,(hi-lo)*0.2),-min(11,(hi-lo)*0.2)])]
            case "text":
                sample = {"palette":"ff0088 0044ff","characters":"@!l ","customSound":"test-pulse.wav"}[k]
            case _:
                sample = track_value(prop)
        request("layer_effect_update", **args, parameters={k:sample})
        probe = request("project_preview",frame=6,max_size=SIDE)
        output[k] = dict(sample=sample,changed=probe!=baseline)
        request("layer_effect_update", **args, parameters={k:val})
    # Revisit controls that are conditional, out of frame, or neutral on
    # their own. Preserve the first result and the complete second setup.
    conditions = {
        "halftone":dict(style=0,colored=False),"hexgrid":dict(colorMode=3,size=23), "hexagontilerotate":dict(twirl=115,size=24),
        "hexagontiling":dict(texCrop=2), "hexagontileshift":dict(strength=0.25),
        "polar":dict(position=[40,-17]),
        "vrcombined":dict(flatten=True),
        "rastertransform":dict(offset=[17.5,0.25],scale=1.2,angle=31),
        "tiles":dict(zoom=0.5,offset=0.33,sizing=2,angle=28),
        "tileshift":dict(amount=12,strength=1.0,position=[38,-24]),
        "smoothedges":dict(strength=0.35),
        "voronoicells":dict(lineWidth=0.12),
        "palettemap":dict(palette=9),
        "temperature":dict(temperature=3),
        "textrandomizer":dict(amount=1),
        "vignette":dict(overlaycolor="#FF22CCFF",scale=0.45),
        "fillbehind":dict(edgeStrength=1,fgScale=0.6,tintStrength=0.65,scanLines=1),
        "flip":dict(back=2,angle=31,texMode=1,texRepeatX=2,enableLight=True,
                    lightDir=[25,0],solid=True,thickness=2),
        "fracture3d":dict(progress=0.18,force=95),
        "echo":dict(seconds=0.08,count=3,alpha=0.5),
        "textpath":dict(shape=1,radius=37),
        "texttransform":dict(position=[13,-8],rotation=16,alpha=0.65,
                             end=0.68, randomOrder=True,overlap=0.25,useFillColor=True),
        "textshake":dict(style=0,amount=20,rotation=21),
        "contourlines":dict(fill=0.1,count=4,spread=1,blur=3),
        "glow":dict(radius=6,alpha=0.75),
        "innerglow":dict(color="#ff2850cd",blend=1),
        "glowscan":dict(style=0,blur=4,show=True,fill=0.1),
        "edgeglow":dict(style=0,tint=0.6,blend=1),
        "ascii":dict(colorMode=1),
        "ribbon":dict(tintAmount=0.75),
        "dots":dict(density=6),
        "electricedges":dict(contours=True,count=6,maskStrength=0.7),
        "smoothbevel":dict(style=0,blur=7),
        "pixeltiles":dict(chaos=True,chaosSpeed=1,chaosAmount=0.7),
        "deepglow":dict(style=0,tintAmount=0.65,limit=True),
        "bend":dict(amount=90,start=0.37,before=2),
        "ominodiffusion":dict(palette=14),
        "ominoglass":dict(amount=0.6,blend=1),
        "puppet":dict(sway=True,swayPins=1),
        "warmglow":dict(mask=3),
        "scatterfield":dict(coloring=1,size=0.8),
        "repeatalongpath":dict(count=8,randomOrder=True,rangeRotation=80,rangeScale=0.55,
                                rangeOpacity=0.4,fillAmount=0.8,rangePosition=[17,0]),
        "displacementmap":dict(offset=[130,94]),
        "polardisplacement":dict(angle=100,reach=87),
        "growparts":dict(progress=0.6),
        "crop":dict(left=0.27),
        "blur":dict(strength=5,shape=2),
        "radialrays":dict(bendStrength=0.6,outerRadius=0.45),
        "turbulentdisplace":dict(direction=1),
        "pagecurl":dict(frontShadowColor="#ff22af5d",shineColor="#ff9f12f3",shineSpec=4),
        "brokenglass":dict(style=0),
        "stroketaper":dict(start=0.48,end=0.52),
        "liquidglass":dict(blur=4,refraction=16),
        "glass":dict(refract=0.62,blur=1),
        "oscillate":dict(freq=1.5,phase=0.06),
        "pulsesize":dict(freq=1.5,phase=0.0,minsize=0.15,maxsize=1.85),
        "bumpmap2":dict(texNo=2,texScale=0.14,imgNo=3,height=0.6),
        "chromakey":dict(keyColor="#ff406090",threshold=0.28,feather=0.48),
        "lumakey":dict(lowThreshold=0.4,highThreshold=0.8),
        "drawingprogress":dict(end=0.5),
        "parenthelper":dict(rotateMode=2,scaleMode=2,autoRotate=1),
        "magnifybackground":dict(scale=0.67),
        "particles":dict(size=1.3,kind=2,depth=True,emission=1,fadeIn=0.,colorMode=2,layer=2),
        "pyramid":dict(rotate=[22,30,6],position=[0,0],scale=2.1,texRepeatX=2),
        "spherize":dict(projection=0),
        "triprism":dict(texScale=0.45),
        "rasterextrude":dict(position=[0,0],rotate=[0,-35,0],widthRatio=0.55,depth=0.9,shadingType=0),
        "videofeedback":dict(trails=True,copies=4,zoom=0.8),
        "textprogress":dict(cursor=1),
        "tilerotate":dict(strength=1.4),
        "warpblur":dict(direction=0,intensity=2.5,scale=0.3,evolution=3,seed=1),
        "chromaticvortexblur":dict(strength=0.5,radius=0.8,colorAberration=1,centerPoint=[0.13,-0.19]),
        "wipe":dict(start=0.32,end=0.87),
        "pulseopacity":dict(phase=0.18),
        "scaleassist":dict(scale=1.5),
        "stretchaxis":dict(scale=2),
        "offset":dict(offset=[26,35]),
        "wavewarp":dict(damping=0.8),
        "longshadow":dict(fade=0.7,alpha=0.85,fill=0.35),
        "radialshadow":dict(fade=0.65,alpha=1,fill=0.25),
        "rays":dict(blend=1,intensity=3),
        "colorbalance":dict(crMid=70),
        "unsharpmask":dict(strength=0.25,threshold=0.05),
    }
    if key in ("linearrepeat","gridrepeat","radialrepeat","scatterrepeat"):
        conditions[key]=dict(count=6,rangeRotation=40,rangeOpacity=0.35,rangeScale=0.4,
                             fillAmount=0.65,randomOrder=True,randomPosition=[3,6])
        if key in ("linearrepeat","gridrepeat"):
            conditions[key]["position"]=[53,-47]
        else:
            conditions[key]["radius"]=43
    by_id = {p["id"]:p for p in props}
    for k,row in output.items():
        if row["changed"]:
            continue
        setup = {name:v for name,v in conditions.get(key,{}).items() if name in by_id and name!=k}
        sample = row["sample"]
        frame = 12 if key=="textprogress" and k=="blink" else 6
        if key=="grunge":
            # Each optional overlay can obscure earlier textures. Isolate one
            # at a time and give the displacement map a nonzero travel.
            setup=dict(t1active=False,t2active=False)
            group=k[:2]
            if k[0]=="t" and k[1].isdigit():
                setup.update({group+"active":True,group+"light":True,
                              group+"alpha":0.7, group+"color":"#ff2ddd93"})
            elif k[0]=="d" and k[1].isdigit():
                setup.update({group+"active":True,group+"offset":[21,-7]})
            else:
                setup.update(c1active=True,fillColorBlend=0.7)
        if key=="hollowbox":
            side=next((s for s in ["front","back","left","right","top","bottom"] if k.startswith(s)),None)
            if side:
                setup={side+"Mode":2, "rotate":dict(front=[14,20,0],back=[18,155,0],
                    left=[0,-65,0],right=[0,65,0],top=[68,0,0],bottom=[-68,0,0])[side]}
                if k.endswith("Outset"):
                    # Each face's displacement is a fraction of the global outset.
                    setup["outset"]=0.65
            if k=="texStretch":
                setup["width"]=1.6
        if key=="pyramid" and k=="texMode":
            sample=2  # Stretch across the taper.
        if key=="scatter3d":
            setup={"seed":dict(scatter=9),"depthSpacing":dict(depth=3),
                   "axis":dict(twist=65)}.get(k,{})
        if key=="rasterextrude":
            # Aim the left wall at the camera. The chart's lower left corner
            # has half alpha, and the silhouette grid is capped at source size.
            if k=="strength":
                sample=0.75
            elif k=="MAX_ITER":
                sample=24
            elif k=="interiorColor":
                setup["interiorBlend"]=0.9
            elif k=="fadeColor":
                setup["fadeBlend"]=0.9
        if key.startswith("beat") and k in ("beats","bpm","alternate"):
            # At 120 bpm frame 12 is the first odd beat. The pulse resets
            # for every beat but continues to decay for every second beat.
            frame=12
            if k=="bpm":
                sample=80
        if key=="datamosh" and k=="end":
            # Frame 6 falls after the edited cutoff but before the default.
            sample=0.125
        if key=="textshake":
            if k in ("cycles","spread"):
                setup=dict(style=2,amount=18)
            elif k=="tilt":
                setup=dict(style=4)
            elif k=="every":
                # Re-select a subset of letters before the preview frame.
                setup=dict(letters=0.5,amount=18)
                sample=0.1
        if key=="texttransform":
            if k=="alpha":
                # Positive opacity changes saturate on opaque glyphs.
                setup={}
                sample=-0.75
            elif k in ("easeIn","easeOut"):
                # Ramp Up gives the glyphs fractional weights to ease.
                setup=dict(curve=3,position=[0,32])
        if key=="textpath" and k=="radius":
            # Keep the top of both circles inside the 128px composition.
            setup=dict(shape=1,center=[0,200])
            sample=180
        if key=="movealongpath" and k in ("rotate","legacyCoordinates"):
            # The guide's second edge has a vertical tangent.
            setup=dict(progress=0.375)
        if k in ("mirror","texMirror") and "texRepeatX" in by_id:
            setup.update(texRepeatX=2.5,texRepeatY=1.6)
        if key=="polardisplacement" and k=="edges":
            setup.update(reach=-260)
        if key=="ascii" and k=="characters":
            setup["charset"]=4
        if key=="facetrack" and k=="smoothing":
            # Track the high-contrast yellow rim. The center is a solid disc.
            setup.update(target=[0.615,0.24])
            sample=0
        if key=="pixeltiles" and k=="chaosSpeed":
            sample=12
        if key=="particles" and k=="fadeOut":
            setup.update(lifetime=0.4,count=20,lifeVariation=0.)
            sample=1.
        if key=="stroketaper" and k=="squeeze":
            sample=10.
        if key=="liquidglass" and k=="frost":
            sample=16
        if key=="glass" and k=="refraction":
            sample=-60
        if key=="echo" and k=="seconds":
            sample=0.08
        if key=="hsl":
            if k.endswith("Saturation"):
                # A one-point increase can clip on the saturated color chart.
                sample=-65
            elif k in ("opacity","range"):
                setup.update(redHue=65,orangeHue=-45)
        if key=="innerglow" and k=="blend":
            # Classic uses blend. Standard uses blendMode. White ink makes
            # Screen and Normal identical, so compare them with colored ink.
            setup["style"]=0
        if key=="glow" and k=="radius":
            sample=6
        if key=="contourlines" and k=="blur":
            sample=3
        if key=="contourlines" and k=="spread":
            # Place the first contour in the blurred silhouette's falloff.
            setup.update(blur=18,phase=0.9)
        if key=="iridescence" and k=="shift":
            sample=0.25
        if key=="crop" and k=="feather":
            sample=18
        if key=="flip" and k in ("back","backColor"):
            # Turn the sheet over. A solid card uses solidColor on both sides.
            setup=dict(angle=160,solid=False,back=2)
        if key=="flip" and k in ("solidColor","thickness"):
            setup["angle"]=79
        if key=="particles":
            if k in ("beats","bpm"):
                setup.update(emission=2,lifetime=0.38,count=13)
                frame=12
                if k=="bpm":
                    sample=80
            elif k=="every":
                sample=0.12
            elif k in ("depth","perspective"):
                setup.update(zSpeed=25,depth=True)
            elif k=="spinVariation":
                setup.update(spin=120)
            elif k=="tint":
                setup.update(kind=8,size=0.45,count=6)
        # Keep an unchanged control at its own default for the reference.
        setup={n:v for n,v in setup.items() if n!=k and n in by_id}
        for name,v in list(setup.items()):
            prop=by_id[name]
            if prop["type"]=="choice":
                setup[name]=min(len(prop["options"])-1,max(0,int(v)))
            if prop["type"] in ("float","angle"):
                setup[name]=max(prop["min"],min(prop["max"],v))
        if key=="fringeclean":
            i=k[-1]
            if k.startswith("threshold"):
                setup={"excludeColor"+i:"#ff17bc9a"}
                sample=0.34
            else:
                setup={"threshold"+i:0.34}
                sample="#ff17bc9a"
        if key in ("linearrepeat","gridrepeat") and k=="position":
            sample=[40,22]
        if key=="voronoicells" and k=="phase":
            sample=0.25
        if key=="tiles" and k!="sampleInset":
            setup.pop("sizing",None)
        if key=="tiles" and k=="sampleInset":
            sample=2.0
        if key=="tiles" and k=="offset":
            setup={"zoom":2.5,"angle":31,"mirror":True}
            sample=0.75
        if key=="tiles" and k=="vertical":
            setup={"zoom":2.5,"angle":31,"mirror":True,"offset":0.5}
        if k=="copyDelay":
            # Frame 6 and six static copies. Four frames per copy leaves only
            # one active instance, so the in-point can be tested directly.
            sample=4
        if key=="radialrepeat" and k=="radius":
            sample=36
        if k=="quality" and key in ("rays","radialshadow"):
            sample=10
        if key=="vignette" and k=="roundness":
            sample=0.15
        if key=="particles" and k=="rate":
            sample=180
        if key=="pixelate" and k=="threshold":
            sample=1.0
        if key=="wipe" and k in ("end","feather"):
            sample=0.65 if k=="end" else 30
        if k=="phase":
            sample = 0.25
        if k=="freq":
            sample = 1.25
        if key=="advancedchromakey" and k.startswith("c") and k[1].isdigit():
            setup = {"c"+str(i)+"active": k[1]==str(i) for i in range(1,5)}
            setup["c"+k[1]+"threshold"]=0.52
            setup.pop(k,None)
        if key=="flip" and k.startswith("tex"):
            setup["rotY"]=40
        original = None
        if (k in ("screenSpace","screenSize") or (key=="polar" and k=="stretch")
                or (key=="movealongpath" and k=="legacyCoordinates")
                or (key=="videofeedback" and k=="useLayerTransform")):
            saved = request("layer_get",layer_id=args["layer_id"])
            original = {field:saved[field] for field in ("position","scale")}
            # At the centered default, local and composition anchors coincide.
            # Move and resize the target so the coordinate-space toggle has a
            # measurable visual effect.
            pose = {"position":[0.31,0.63],"scale":[0.43,0.27]}
            if key=="polar":
                # Contain keeps the square chart square even in a wide layer.
                request("media_action",layer_id=args["layer_id"],action="stretch")
            request("layer_update",layer_id=args["layer_id"],properties=pose)
        if original is None and not setup and frame==6 and sample==row["sample"]:
            continue
        def patch(values):
            request("layer_effect_update", **args, parameters=values)
        if setup:
            patch(setup)
        pair_a=request("project_preview",frame=frame,max_size=SIDE)
        patch({k:sample})
        pair_b=request("project_preview",frame=frame,max_size=SIDE)
        # Reversing only this edit must recover the same pixels. This also
        # catches time drift, nondeterministic sampling and stale backgrounds.
        assert k not in setup, (key,k,setup)
        patch({k:by_id[k]["default"]})
        assert request("project_preview",frame=frame,max_size=SIDE)==pair_a,(key,k,"restore")
        row["conditional"] = dict(parameters=setup, frame=frame, sample=sample,
                                  changed=pair_a!=pair_b, restored=True)
        patch({name:by_id[name]["default"] for name in [*setup,k]})
        if original:
            row["conditional"]["layer"]=pose
            if key=="polar":
                row["conditional"]["fit"]="stretch"
                request("media_action",layer_id=args["layer_id"],action="fit")
            request("layer_update",layer_id=args["layer_id"],properties=original)
    return output


def check_controls(request, key, args, props):
    """Probe bounds in isolation. Never render all extreme values together."""
    rows = {}
    for p in props:
        k = p["id"]
        match p["type"]:
            case "angle" | "float":
                lo,hi = p["min"],p["max"]
                values = [lo,hi]
                invalid = hi + max(abs(hi)*0.1,1)
            case "point":
                # Undeclared limits are represented by finite sample points.
                lo,hi = p.get("min",-100),p.get("max",100)
                values = [[lo,hi],[hi,lo]]
                invalid = [0]
            case "xyz":
                values=[[-3600,180,0],[3600,-180,90]]
                invalid=[0,3601,0]
            case "quaternion":
                values=[[-1,0,0,0],[0,1,0,0]]
                invalid=[0,0,0,0]
            case "wheel":
                values = [[-3600,0,-1],[3600,1,1]]
                invalid = [0,1.1,0]
            case "choice":
                values = [0,len(p["options"])-1]
                invalid = len(p["options"])
            case "color":
                values = ["#00000000","#ffffffff"]
                invalid = "#xy"
            case "switch":
                values = [False,True]
                invalid = 3
            case _:
                raise ValueError((key,k))
        points = [dict(frame=f,value=v) for f,v in zip([0,6,12],[values[0],p["default"],values[1]])]
        try:
            data = request("layer_effect_update", **args, keyframes={k:points})
            got = data["keyframes"][k]
            assert [(r["frame"],r["value"]) for r in got] == [(r["frame"],r["value"]) for r in points]
        except AssertionError as error:
            rows[k] = "valid key rejected: "+str(error)[:120]
            continue
        try:
            request("layer_effect_update", **args, parameters={k:invalid})
        except AssertionError as error:
            assert error.args and isinstance(error.args[0],tuple), error
            rows[k] = "accepted keys and rejected invalid input"
        else:
            rows[k] = "invalid edit accepted"
        request("layer_effect_update", **args, keyframes={k:[]}, parameters={k:p["default"]})
    return rows


def editable_stack(request, key, args, original):
    """Check order, duplicate independence and pixel restoration across all stages."""
    layer = args["layer_id"]
    def ids():
        return [effect["id"] for effect in request("layer_get",layer_id=layer)["effects"]]
    def preview():
        return request("project_preview",frame=6,max_size=SIDE)
    initial = args["effect_id"]
    assert ids()==[initial],key
    clone=request("layer_effect_update",**args,duplicate=True,enabled=False)
    other=clone["id"]
    assert initial!=other and preview()==original,key
    request("layer_effect_update",layer_id=layer,effect_id=other,index=0)
    assert ids()==[other,initial] and preview()==original,key
    request("layer_effect_remove",layer_id=layer,effect_id=other)
    # A geometric stage and a raster filter can commute. Record a difference
    # separately from the invariant that restoring order recovers exact pixels.
    partner="wipe" if key!="wipe" else "invert"
    info=request("effect_get",layer_id=layer,effect_type=partner)["runtime"]
    if not info["compatible"]:
        assert ids()==[initial] and preview()==original,key
        return dict(duplicate_restored=True,partner=None,reason=info["reason"])
    instance=request("layer_effect_add",layer_id=layer,effect_type=partner,
                     parameters={"end":0.5} if partner=="wipe" else {})
    extra=dict(layer_id=layer,effect_id=instance["id"])
    request("layer_effect_update",**extra,index=1)
    assert ids()==[initial,instance["id"]],key
    last=preview()
    request("layer_effect_update",**extra,index=0)
    assert ids()==[instance["id"],initial],key
    first=preview()
    request("layer_effect_update",**extra,index=1)
    assert preview()==last,key
    request("layer_effect_remove",**extra)
    assert ids()==[initial] and preview()==original,key
    return dict(duplicate_restored=True,partner=partner,order_changed_pixels=first!=last,order_restored=True)


def spatial_stack(request, key, args, original):
    """Exercise two noncommuting passes on the real edited layer."""
    layer = args["layer_id"]
    def preview():
        return request("project_preview",frame=6,max_size=SIDE)
    def half(frame, x):
        return b"".join(frame[4*(y*SIDE+x):4*(y*SIDE+x+SIDE//2)] for y in range(SIDE))

    # Disable a duplicate to prove independent IDs and leave one active pass.
    clone = request("layer_effect_update", **args, duplicate=True, enabled=False)
    assert clone["id"] != args["effect_id"] and preview()==original, key
    request("layer_effect_remove", layer_id=layer, effect_id=clone["id"])
    ink = key=="hexgrid"
    after = request("layer_effect_add",layer_id=layer,
                    effect_type="invert" if ink else "wipe",
                    parameters={} if ink else {"end":0.5})
    aux = dict(layer_id=layer,effect_id=after["id"])
    request("layer_effect_update",**aux,index=1)
    last = preview()
    request("layer_effect_update",**aux,index=0)
    first = preview()
    if ink:
        # Normal solid blue covers the center independently of input color.
        i = 4*((SIDE//2)*SIDE+SIDE//2)
        assert first[i:i+3]==bytes([0,0,255]), (key,first[i:i+4])
        assert last[i:i+3]==bytes([255,255,0]), (key,last[i:i+4])
    else:
        # A final wipe keeps the left half byte-exact. Moving it before
        # the warp lets displaced samples cross its vertical boundary.
        assert half(last,0)==half(original,0), key
        request("layer_effect_update", **args, enabled=False)
        mask = preview()
        request("layer_effect_update", **args, enabled=True)
        assert half(last,SIDE//2)==half(mask,SIDE//2), key
        assert half(first,SIDE//2)!=half(mask,SIDE//2), key
    request("layer_effect_update",**aux,index=1)
    assert preview()==last, key
    request("layer_effect_remove",**aux)
    assert preview()==original, key
    return "independent duplicate, reorder and restore with "+("invert" if ink else "wipe")


def panorama_video(request):
    """Use an imported moving 2:1 chart, independently encoded by FFmpeg."""
    size=(256,128)
    frames=13
    colors=[(190,44,50),(38,162,98),(57,92,210),(218,174,37),
            (135,62,182),(32,175,186),(198,76,115),(90,170,50)]
    raw=bytearray()
    for f in range(frames):
        im=Image.new("RGB",size)
        draw=ImageDraw.Draw(im)
        # Each 45-degree meridian has a unique color. Vary brightness
        # independently of angle so repeated source frames cannot pass.
        for i,x in enumerate(range(0,257,32)):
            r,g,b=colors[i%8]
            draw.rectangle((x-16,0,x+15,127),(r,g, min(b+f*3,255)))
            draw.line((x-16,0,x-16,127),fill=(24,24,36))
        draw.rectangle((0,0,255,19),(225,226,233))
        draw.rectangle((0,108,255,127),(19,23,36))
        draw.rectangle((f*17+5,25,f*17+29,39),(251,250,239))
        raw.extend(im.tobytes())
    with tempfile.TemporaryDirectory() as folder:
        clip=Path(folder)/"panorama.mp4"
        subprocess.run(["ffmpeg","-v","error","-f","rawvideo","-s","256x128","-pix_fmt","rgb24",
                        "-framerate","24","-i","pipe:0","-c:v","libx264","-threads","1","-crf","9",
                        "-pix_fmt","yuv420p","-g","6",str(clip)],input=raw,check=True,timeout=30)
        data=base64.b64encode(clip.read_bytes()).decode()
    request("project_create", title="Equirectangular video", width=size[0], height=size[1], fps=24)
    layer=request("video_add",name="panorama.mp4",data_url="data:video/mp4;base64,"+data)["layer_id"]
    request("project_settings",duration_frames=frames)
    def preview(n):
        im=request("project_preview",frame=n,max_size=256)
        assert im.size==size, im.size
        out=Image.new("RGB",size)
        out.paste(im,mask=im.getchannel("A"))
        return out
    baseline=[preview(n) for n in range(frames)]
    assert baseline[0].getpixel((128,64))[2]+25 < baseline[-1].getpixel((128,64))[2], "frozen input"
    results={}
    output_dir=root/"docs/effect-checks"
    sheet=Image.new("RGB",(3*266+10,4*162+10),"#131822")
    draw=ImageDraw.Draw(sheet)
    font=ImageFont.truetype("DejaVuSans.ttf",14)
    def row(i,key,images):
        for j,n in enumerate([0,6,12]):
            x,y=10+266*j,10+162*i
            draw.text((x,y),f"{key}    /    frame {n}",font=font,fill="#8aebda")
            sheet.paste(images[n],(x,y+23))
    row(0,"Input",baseline)
    for i,key in enumerate(sphere_keys,1):
        params={"flatten":True,"w":1,"h":1} if key=="vrcombined" else {}
        fx=request("layer_effect_add",layer_id=layer,effect_type=key,parameters=params)
        args=dict(layer_id=layer,effect_id=fx["id"])
        request("layer_effect_update",**args,keyframes={"rotate":[
            {"frame":0,"value":[0,0,0]},{"frame":12,"value":[0,90,0]}]})
        images=[preview(n) for n in range(frames)]
        assert preview(6).tobytes()==images[6].tobytes(),key
        for n,x in [(0,128),(6,160),(12,192)]:
            expected=baseline[n].getpixel((x,64))
            actual=images[n].getpixel((128,64))
            assert max(abs(a-b) for a,b in zip(actual,expected))<5,(key,n,actual,expected)
        if key=="reorient360":
            assert images[12].getpixel((223,64))==baseline[12].getpixel((31,64))
        else:
            assert max(images[6].getpixel((5,64)))<5,key
        row(i,key,images)
        movie=temporary_movie(request)
        stream=subprocess.check_output(["ffmpeg","-v","error","-threads","1","-i","pipe:0",
            "-filter_threads","1","-pix_fmt","rgb24","-f","rawvideo","-"],input=movie,timeout=30)
        stride=size[0]*size[1]*3
        assert len(stream)==frames*stride,(key,len(stream)//stride)
        mae=[]
        for n,image in enumerate(images):
            decoded=Image.frombytes("RGB",size,stream[n*stride:(n+1)*stride])
            mae.append(round(sum(ImageStat.Stat(ImageChops.difference(image,decoded)).mean)/3,4))
        assert max(mae)<9,(key,mae)
        # A quarter-turn of the *layer* must rotate the already projected
        # view. Crop the central square to avoid any stage clipping ambiguity.
        request("layer_update",layer_id=layer,properties={"rotation":90})
        square=(64,0,192,128)
        target=images[6].crop(square).transpose(Image.Transpose.ROTATE_270)
        actual=preview(6).crop(square)
        rotation_mae=sum(ImageStat.Stat(ImageChops.difference(target,actual)).mean)/3
        assert rotation_mae<1,(key,"layer rotation changed panorama sampling",rotation_mae)
        request("layer_update",layer_id=layer,properties={"rotation":0})
        assert preview(6).tobytes()==images[6].tobytes(), key
        results[key]=dict(mp4_rgb_mae=mae,frames=frames,reverse_seek=True,
                          center_yaw_degrees=[0,45,90],layer_rotation_mae=round(rotation_mae,4))
        print(key, max(mae),"rotation",rotation_mae,flush=True)
        request("layer_effect_remove",**args)
        assert preview(6).tobytes()==baseline[6].tobytes(),key
    sheet.save(output_dir/"panorama-input.png")
    output.with_name("mcp-panorama.json").write_text(json.dumps(dict(
        binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),results=results),indent=2)+"\n")


def run(proc):
    def request(method, **args):
        msg = dict(jsonrpc="2.0", id=1, method="tools/call",
                   params=dict(name=method, arguments=args))
        proc.stdin.write((json.dumps(msg)+"\n").encode())
        proc.stdin.flush()
        response = json.loads(proc.stdout.readline())["result"]
        if response.get("isError"):
            raise AssertionError((method, response["content"][0]["text"][:170]))
        if method == "project_preview":
            data = base64.b64decode(response["content"][1]["data"])
            im = Image.open(io.BytesIO(data)).convert("RGBA")
            if "--panorama-video" in sys.argv:
                return im
            assert im.size == (SIDE, SIDE)
            return im.tobytes()
        return response["structuredContent"]

    if "--panorama-video" in sys.argv:
        return panorama_video(request)
    request("project_create", title="MCP FX checks", width=SIDE, height=SIDE, fps=24)
    data = base64.b64encode((root / "app/assets/effect-chart.png").read_bytes()).decode()
    layer = request("image_add", name="chart.png",
                    data_url="data:image/png;base64,"+data)["layer_id"]
    request("layer_update",layer_id=layer,properties=dict(end_sec=13/24))
    request("project_settings", duration_frames=13)
    catalog = request("effect_list", layer_id=layer, limit=500)["effects"]
    assert len(catalog) == 251
    media = layer
    fixtures = {
        "shape": dict(shape="Rectangle", color=[23,188,154,255]),
        "text": dict(text="Test 42"),
        "drawing": dict(strokes=[dict(points=[[0.1,0.3],[0.5,0.1],[0.9,0.7]],
                                      size=0.015,color=[12,65,200,255])]),
    }
    if "--pixels" in sys.argv:
        fixtures["drawing"]["strokes"].append(dict(points=[[0.1,0.8],[0.8,0.95]],
                                                   size=0.025,color=[255,180,5,255]))
    results = {}
    current = "media"

    def moving_video():
        # Alternate real motion and stationary frames for the analysis pass.
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/"shake.mp4"
            art=Image.open(root/"app/assets/effect-chart.png").convert("RGB").resize((SIDE,SIDE))
            raw=b"".join(ImageChops.offset(art,dx,dy).tobytes() for dx,dy in
                         [(0,0),(4,-2),(-3,4),(4,2),(-4,1),(0,4),(2,0),(-4,1),
                          (3,-3),(-2,1),(4,4),(-3,-2),(5,1)])
            subprocess.run(["ffmpeg","-v","error","-f","rawvideo","-s",f"{SIDE}x{SIDE}",
                            "-pix_fmt","rgb24","-framerate","24","-i","pipe:0","-c:v","libx264",
                            "-threads","1","-crf","9","-pix_fmt","yuv420p",str(path)],
                           input=raw,check=True,timeout=30)
            return request("video_add",name="shake.mp4",data_url="data:video/mp4;base64,"+
                           base64.b64encode(path.read_bytes()).decode())["layer_id"]

    def kind(entry):
        if entry['key'] in ('facetrack','stabilizer'):
            return "video"
        if "--pixels" in sys.argv and entry["key"] == "tiles":
            # Sampling inset affects the tile's raster edge, so use the
            # asymmetric RGBA chart instead of the solid procedural fixture.
            return "media"
        stage = entry["runtime"]["stage"]
        if stage == "Stroke":
            return "drawing"
        if stage == "Text":
            return "text"
        if stage == "Raster":
            return "media"
        return "shape"

    available = [e for e in catalog if e["preview_supported"]]
    selected = next((arg.split("=",1)[1].split(",") for arg in sys.argv
                     if arg.startswith("--keys=")), None)
    chunk = next((arg.split("=",1)[1] for arg in sys.argv
                  if arg.startswith("--chunk=")), None)
    if selected is not None:
        assert len(selected) == len(set(selected)) and set(selected) <= {e["key"] for e in available}
        available = [e for e in available if e["key"] in set(selected)]
        assert available
    else:
        assert len(available) >= 128
    if detail or full_color:
        previous = json.loads(output.with_name("mcp-video.json").read_text())
        assert previous["binary_sha256"] == hashlib.sha256(binary.read_bytes()).hexdigest()
        retry = {k for k,row in previous["results"].items()
                 if (not full_color and not row["changed_at_same_frame"]) or max(row["mp4_rgb_mae"]) >= 9}
        available = [e for e in available if e["key"] in retry]
    # Save completed rows as we go. A retry can reuse only the same binary,
    # mode, fixture dimensions and group of requested effects.
    digest=hashlib.sha256(binary.read_bytes()).hexdigest()
    mode="automatic" if automatic else "pixels" if "--pixels" in sys.argv else "controls" if "--controls" in sys.argv else "detail" if detail else "444" if full_color else "video" if "--video" in sys.argv else "roundtrip"
    checkpoint=output.parent / ("progress-"+mode+("-"+chunk if chunk else "")+".jsonl")
    stamp=dict(binary_sha256=digest,mode=mode,keys=[row["key"] for row in available])
    if "--resume" in sys.argv and checkpoint.is_file():
        with checkpoint.open() as stream:
            assert json.loads(next(stream))==stamp, "Run without --resume after a build or fixture change"
            for line in stream:
                k,row=json.loads(line)
                results[k]=row
    else:
        checkpoint.write_text(json.dumps(stamp)+"\n")
    def completed(k):
        with checkpoint.open("a") as stream:
            stream.write(json.dumps([k,results[k]])+"\n")
    for entry in sorted(available, key=kind):
        if entry["key"] in results:
            continue
        print("probing", entry["key"],flush=True)
        needed = kind(entry)
        if current != needed or current == "shape":
            if current != "media":
                request("layer_delete", layer_id=layer)
            current = needed
            layer = media if current == "media" else moving_video() if current=="video" else request(
                "layer_add", kind=current, name="Target", **fixtures[current])["layer"]["id"]
        rt = entry["runtime"]
        key = entry["key"]
        if key=="morphpath":
            request("layer_delete",layer_id=layer)
            guide=request("layer_add",kind="shape",name="Contour",shape="Triangle")["layer"]["id"]
            request("layer_update", layer_id=guide,properties=dict(position=[0.64,0.55],scale=[0.48,0.4]))
            layer=request("layer_add",kind="shape",name="Follower",**fixtures["shape"])["layer"]["id"]
        # Some controls need a moving input, a parent, or a nonperiodic probe.
        if key in ("motionblur","shutterblur","timequant","echo"):
            shape = request("layer_get", layer_id=layer).get("shape", "Rectangle")
            poses = [dict(time_sec=t, shape=shape, position=[x,0.5], z=0,
                          scale=([0.65,0.65] if key in ("motionblur","shutterblur") else [0.18,0.18]), rotation=0, skew_x=0, skew_y=0, aspect_lock=True)
                     for t,x in [(0.0,0.25),(0.6,0.75)]]
            if "--pixels" in sys.argv and key=="motionblur":
                poses[1].update(rotation=50,scale=[1.25,0.8])
            request("layer_update", layer_id=layer, properties=dict(transform_keyframes=poses))
        if "--pixels" in sys.argv and key=="growparts":
            # Depth staggers separate contours. A rectangle has only one.
            request("layer_delete",layer_id=layer)
            diamonds=[dict(smooth=False,points=[[x,0.1],[x+0.2,0.5],[x,0.9],[x-0.2,0.5]])
                      for x in (0.25,0.75)]
            layer=request("layer_add",kind="shape",name="Two contours",shape="Vector",
                          vector=dict(contours=diamonds,keys=[]),color=[23,188,154,255])["layer"]["id"]
        if current=="shape" and key not in ("timequant","echo"):
            request("layer_update",layer_id=layer,properties=dict(position=[0.5,0.5],scale=[0.28,0.25]))
        if key == "parenthelper":
            parent = request("layer_add", kind="null", name="Controller")["layer"]["id"]
            request("layer_parent", layer_id=layer, parent_id=parent)
            request("layer_update", layer_id=parent, properties=dict(
                position=[0.6,0.55], scale=[1.6,1.6],rotation=35 if "--pixels" in sys.argv else 0))
        if current=="text":
            request("layer_update",layer_id=layer,properties=dict(text="Travel slowly!" if key=="textblips" else "Test 42",start_sec=0,text_style=dict(face="regular",alignment="center",italic=False)))
            if key=="textspacing" and "--pixels" in sys.argv:
                # Leave space for a wider word gap without wrapping the second word.
                # Exercise line spacing independently with an explicit second line.
                request("layer_update",layer_id=layer,properties=dict(text="A B\nC D",scale=[0.9,0.42]))

        if key=="fontweight":
            request("layer_update",layer_id=layer,properties=dict(custom_font=None,text_style=dict(face="lora",alignment="center",italic=False)))
        if key=="timecode" and "--pixels" in sys.argv:
            request("layer_update",layer_id=layer,properties=dict(start_sec=2/24))
        raw = request("project_preview", frame=6, max_size=SIDE)
        d = request("effect_get", layer_id=layer, effect_type=rt["id"])
        assert d["key"] == key and d["runtime"]["compatible"], key
        controls = [p for p in d["params"]
                    if rt["animation"].get(p["id"]) in ("linear, bezier, hold", "hold")]
        assert controls, key
        p = next((p for p in controls if track_value(p) != p["default"]), None)
        assert p, key
        targets = {
            "facetrack":("zoom",1.5),"stabilizer":("stabilization",3),
            "fontweight":("weight",700),"textblips":("speed",6),
            "texttransform":("position",[18,-15]),"textshake":("amount",24),
            "textpath":("baseline",15),"bend":("amount",70),
            "fractalwarp":("strength",0.55),"curl":("offset",0.15),
            "glass":("fill",1),"ominoglass":("blend",1),"displacementmap":("offset",[25,-15]),
            "polardisplacement":("angle",100),"stroketaper":("start",0.8),
            "echo":("seconds",0.15),"repeatalongpath":("count",3),
            "scatterfield":("density",0.08),"movealongpath":("progress",0.38),
            "morphpath":("progress",1),"growparts":("progress",1),"shakeparts":("magnitude",45),
            "fracture3d":("progress",0.25),"pagecurl":("progress",0.43),
            "tunnel":("depth",0.75),"shutterblur":("shutter",20),
            "hsl":("redHue",80),"coloradjust":("brightness",0.25),"contourlines":("fill",0.3),
            "flip":("angle",61),"glow":("radius",3),"halftone":("amount",13),
            "brokenglass":("progress",0.63),"particles":("rate",180),
            "fade":("fadeOut",0.0),"timecode":("frames",False),"randomjitter":("angle",140),
            "turbulentdisplace":("strength",1.2),
            "puppet":("move4",[4,-21]),"datamosh":("intensity",0.15),
            "lightsweep":("position",0.25),"volumetricclouds":("camera",[23,60,-140]),
            "viewer360":("rotate",[12,-70,8]),"vrcombined":("rotate",[-25,-70,22]),
            "reorient360":("orient",[0,-0.5,0,0.8660254]),
            "polar":("angle",90), "hexagontiling":("texTwirl",90),
            "hexagontilerotate":("rotate",145), "hexagontileshift":("strength",0.21),
            "hexgrid":("angle",25),
            "voronoicells": ("phase", 0.25), "rastertransform": ("angle", 45),
            "smoothedges": ("strength", 0.45), "tiles": ("zoom", 2.5),
            "wavewarp": ("phase", 0.25), "cartoon": ("strength", 90),
            "scaleassist": ("scale", 1.5), "advancedchromakey": ("c1threshold", 0.95),
            "oscillate": ("phase", 0.25), "pulseopacity": ("phase", 0.25),
            "pulsesize": ("phase", 0.25), "swing": ("phase", 0.25),
            "repeat": ("offset", [7, -4]), "linearrepeat": ("position", [36, 36]),
            "gridrepeat": ("position", [40, -45]), "scatterrepeat": ("radius", 46),
            "radialrepeat": ("radius", 44),
            "offset": ("offset", [12, -24]), "timequant": ("stepsPerSecond", 3)
        }
        if detail:
            targets.update(particles=("kind",5), glow=("alpha",0.05), halftone=("angle",17),
                           brokenglass=("pieces", 5), textblips=("speed",1))
        if any(x["id"]=="rotate" and x["type"]=="xyz" for x in controls):
            targets.setdefault(key,("rotate",[18,28,5]))
        k, end = targets.get(key, (p["id"],track_value(p)))
        p = next(x for x in controls if x["id"] == k)
        effect = request("layer_effect_add", layer_id=layer, effect_type=rt["id"])
        args = dict(layer_id=layer, effect_id=effect["id"])
        if "--controls" in sys.argv or "--pixels" in sys.argv:
            fn = check_controls if "--controls" in sys.argv else check_pixels
            static = [p for p in d["params"] if rt["animation"].get(p["id"])=="static"]
            if "--pixels" in sys.argv:
                controls.extend(static)
            results[key] = fn(request,key,args,controls)
            if "--controls" in sys.argv:
                for prop in static:
                    name,default=prop["id"],prop["default"]
                    sample = [0.2,0.7] if name=="target" else "000000 ffffff"
                    data=request("layer_effect_update",**args,parameters={name:sample})
                    assert data["parameters"][name]==sample,(key,name)
                    try:
                        request("layer_effect_update",**args,parameters={name:False})
                    except AssertionError as exc:
                        assert isinstance(exc.args[0],tuple),exc
                    else:
                        raise AssertionError((key,name,"invalid static edit accepted"))
                    request("layer_effect_update",**args,parameters={name:default})
                    results[key][name]="accepted static value and rejected invalid input"
            request("layer_effect_remove",**args)
            if key in ("motionblur","shutterblur","timequant","echo"):
                request("layer_update", layer_id=layer, properties=dict(transform_keyframes=[],
                         position=[0.5,0.5],scale=[1.,1.]))
            if key=="parenthelper":
                request("layer_parent",layer_id=layer,parent_id=None)
                request("layer_delete",layer_id=parent)
            if key=="morphpath": request("layer_delete",layer_id=guide)
            completed(key)
            print(key, len(results[key]), "control tests", flush=True)
            continue
        keys = [{"frame": 0, "value": p["default"]}, {"frame": 12, "value": end}]
        updated = request("layer_effect_update", **args, keyframes={k: keys})
        assert updated["keyframes"][k][1]["value"] == keys[1]["value"], (key, k)
        held = rt["animation"][k] == "hold"
        if held:
            assert updated["keyframes"][k][0]["interpolation"] == "hold"
        frames = [request("project_preview", frame=n, max_size=SIDE) for n in (0, 6, 12, 6)]
        assert frames[1] == frames[3], key
        if held:
            # Compare at one instant. The source and procedural clock may move.
            request("layer_effect_update", **args, keyframes={k:keys[:1]})
            assert frames[1] == request("project_preview",frame=6,max_size=SIDE), key
            request("layer_effect_update", **args, keyframes={k:keys})
        order = spatial_stack(request,key,args,frames[1]) if key in spatial_keys+sphere_keys else None
        if order is None and not (detail or full_color):
            order=editable_stack(request,key,args,frames[1])
        errors = decoded_errors(request, key, frames) if "--video" in sys.argv else None
        # Compare at the SAME timestamp as well. Motion in the input or
        # elapsed project time alone cannot establish parameter sensitivity.
        fixed = [dict(frame=0,value=p["default"])]
        request("layer_effect_update", **args, keyframes={k: fixed})
        fixed_end = request("project_preview", frame=12, max_size=SIDE)
        if errors is not None:
            png = Image.frombytes("RGBA",(SIDE,SIDE),fixed_end)
            ref = Image.new("RGB",png.size)
            ref.paste(png,mask=png.getchannel("A"))
            ref.save(frames_dir / (key+"-default.png"))
        request("layer_effect_update", **args, enabled=False)
        assert request("project_preview", frame=6, max_size=SIDE) == raw, key
        request("layer_effect_remove", **args)
        if key in ("motionblur","shutterblur","timequant","echo"):
            request("layer_update", layer_id=layer, properties=dict(transform_keyframes=[],
                     position=[0.5,0.5],scale=[1.0,1.0]))
        if key == "parenthelper":
            request("layer_parent", layer_id=layer, parent_id=None)
            request("layer_delete", layer_id=parent)
        if key=="morphpath": request("layer_delete",layer_id=guide)
        results[key] = {"track": k, "reverse_seek_repeatable": True, "disabled_matches": True,
                        "different_at_endpoints": frames[0] != frames[2]}
        if order:
            results[key]["stack_check"] = order
        results[key]["end_value"] = end
        results[key]["changed_at_same_frame"] = fixed_end != frames[2]
        if errors is not None:
            uses_444 = full_color or (automatic and key != "textblips")
            results[key]["mp4_rgb_mae"], results[key]["mp4_after_444_mae" if uses_444 else "mp4_after_420_mae"] = errors
            results[key]["chroma"] = "444" if uses_444 else "420"
        completed(key)
        print(key, k, "round-trip OK", errors, "control", fixed_end!=frames[2], flush=True)
    assert len(results) == len(available)
    if detail or full_color:
        assert set(results) == retry
    assert digest==hashlib.sha256(binary.read_bytes()).hexdigest(), "Native executable changed during validation"
    report = {"binary_sha256":digest, "results": results}
    if "--pixels" in sys.argv:
        out = output.with_name("mcp-pixels-"+chunk+".json" if chunk else "mcp-pixels.json")
        out.write_text(json.dumps(report,indent=2,sort_keys=True)+"\n")
        print(sum(v["changed"] for row in results.values() for v in row.values()),
              "controls changed the single-frame fixture, out of",sum(map(len,results.values())))
        return
    if "--controls" in sys.argv:
        out = output.with_name("mcp-controls-"+chunk+".json" if chunk else "mcp-controls.json")
        out.write_text(json.dumps(report,indent=2,sort_keys=True)+"\n")
        bad = [(k,param,msg) for k,row in results.items() for param,msg in row.items()
               if not msg.startswith(("accepted keys","accepted static value"))]
        print(sum(map(len,results.values())), "parameter probes,", len(bad), "failures")
        assert not bad, bad[:10]
        return
    out = output if "--video" not in sys.argv else output.with_name("mcp-video.json")
    if automatic:
        out = output.with_name("mcp-automatic.json")
    if full_color:
        out = output.with_name("mcp-444.json")
    if detail:
        out = output.with_name("mcp-detail.json")
    if chunk:
        out = output.with_name("mcp-chunk-"+chunk+".json")
    out.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    if "--video" in sys.argv:
        if not detail and not full_color and not chunk:
            if set(spatial_keys) <= results.keys():
                spatial_demo()
            if set(sphere_keys) <= results.keys():
                spatial_demo(sphere_keys, "panorama")
            if set(showcase) <= results.keys():
                spatial_demo(showcase,"compositor")
            comparison_sheet(results)
        failures = {k:r["mp4_rgb_mae"] for k,r in results.items() if max(r["mp4_rgb_mae"])>=9}
        if not chunk:
            assert not failures, failures
            assert all(r["changed_at_same_frame"] for r in results.values()), [
                key for key,r in results.items() if not r["changed_at_same_frame"]]
    print(len(results), "native round-trips,", sum(v["different_at_endpoints"] for v in results.values()),
          "with different endpoint samples")


with tempfile.TemporaryDirectory(prefix="exo-roundtrip-") as folder:
    env = dict(os.environ, EXOMOTION_PROJECT_PATH=folder+"/active.json",
               EXOMOTION_PROJECTS_DIR=folder+"/library")
    with subprocess.Popen([str(binary), "mcp-stdio"], env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as proc:
        try:
            run(proc)
        finally:
            proc.stdin.close()
            proc.wait(timeout=15)
