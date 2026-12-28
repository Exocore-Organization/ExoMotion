"""Decode the native MP4 and assemble visual regression evidence from test output."""
import json
import sys
from pathlib import Path
import shutil
import subprocess
from PIL import Image, ImageDraw, ImageChops, ImageStat, ImageFont

root=Path(__file__).resolve().parents[1]
src=Path(sys.argv[1]) if len(sys.argv)>1 else root/"target/effect-audit/demo"
dst=root/"docs/effect-checks"
dst.mkdir(parents=True,exist_ok=True)
clip=src/"effects.mp4"
frames=subprocess.check_output(["ffmpeg","-v","error","-i",str(clip),"-f","rawvideo","-pix_fmt","rgb24","-"])
stride=320*180*3
assert len(frames)==stride*48
font=ImageFont.truetype("DejaVuSans.ttf",14)
sheet=Image.new("RGB",(668,862),"#131822")
draw=ImageDraw.Draw(sheet)
draw.text((12,10),"Native preview",font=font,fill="white")
draw.text((340,10),"Decoded H.264",font=font,fill="white")
rows=[]
for i,f in enumerate([0,16,32,47]):
    layer=Image.open(src/f"preview-{f}.png").convert("RGBA")
    im=Image.new("RGB",layer.size)
    im.paste(layer,mask=layer.getchannel("A"))
    actual=Image.frombytes("RGB",im.size,frames[f*stride:(f+1)*stride])
    err=ImageStat.Stat(ImageChops.difference(im,actual)).mean
    rows.append({"frame":f,"mae_rgb":err})
    print(f,err)
    assert max(err)<9
    for j,img in enumerate((im,actual)):
        sheet.paste(img,(10+j*328,37+i*206))
    draw.text((10,218+i*206),f"Frame {f}    Mean absolute RGB error {sum(err)/3:.2f} / 255",font=font,fill="#87ead8")
sheet.save(dst/"preview-export.png")
shutil.copyfile(clip,dst/"effects.mp4")
(dst/"comparison.json").write_text(json.dumps(rows,indent=2)+"\n")
keys=["source"]+sorted(k for k,v in json.loads((root/"shared/effect-art.json").read_text()).items() if v=="native-render" and "@" not in k)
sheet=Image.new("RGB",(6*176,((len(keys)+5)//6)*167),"#131822")
draw=ImageDraw.Draw(sheet)
for i,key in enumerate(keys):
    x=i%6*176+16
    y=i//6*167+8
    im=Image.open(src/(key+".png")).convert("RGBA")
    sheet.paste(im,(x,y),im)
    draw.text((x+64,y+133),key,anchor="mt",font=font,fill="white" if key!="source" else "#87ead8")
sheet.save(dst/"native-renders.png")

# Rebuild the MCP proof sheet from the current exact-binary report. The MP4
# sweep runs in named chunks on purpose; this assembly step only reads the
# verified measurements and the retained small PNG samples.
report_path=root/"target/effect-audit/mcp-video.json"
binary=root/"target/release/exomotion"
if binary.exists():
    import hashlib
    current=hashlib.sha256(binary.read_bytes()).hexdigest()
    results={}
    if report_path.exists():
        report=json.loads(report_path.read_text())
        if report["binary_sha256"]==current:
            results.update(report["results"])
    for path in (root/"target/effect-audit").glob("mcp-chunk-*.json"):
        report=json.loads(path.read_text())
        if report.get("binary_sha256")==current:
            results.update(report["results"])
    audit=root/"target/effect-audit/remote"
    automatic_path=report_path.with_name("mcp-automatic.json")
    if automatic_path.exists():
        automatic=json.loads(automatic_path.read_text())
        if automatic["binary_sha256"]==current:
            results=automatic["results"]
            audit=audit.with_name("remote-automatic")
    keys=[key for key in ["exposure","boxblur","cartoon","advancedchromakey","motionblur","timequant","autoshake",
          "linearrepeat","radialrepeat","gridrepeat","scatterrepeat","offset","stretchaxis","wavewarp","fractalridges",
          "polar","hexagontiling","hexagontilerotate","hexagontileshift","hexgrid","viewer360","reorient360","vrcombined",
          "pyramid","scatterfield","turbulentdisplace","particles","textpath","texttransform","textblips","facetrack","stabilizer"]
          if key in results]
    if keys:
        proof=Image.new("RGB",(870,36+180*((len(keys)+1)//2)),"#111522")
        draw=ImageDraw.Draw(proof)
        for i in (0,1):
            for j,label in enumerate(("Default","MCP edit","MP4")):
                draw.text((i*435+j*140+12,8),label,font=font,fill="white")
        for i,key in enumerate(keys):
            x,y=435*(i%2)+12,36+180*(i//2)
            row=results[key]
            for j,suffix in enumerate(("default","preview","mp4")):
                with Image.open(audit/f"{key}-{suffix}.png") as im:
                    proof.paste(im,(x+j*140,y))
            draw.text((x,y+136),f"{key} · {row['track']} · MAE {row['mp4_rgb_mae'][-1]:.2f}",
                      font=font,fill="#80e3d3")
        proof.save(dst/"remote-export.png")
        print("assembled exact-binary MCP preview/export comparison",current,len(keys),"effects")

    # Show the two chroma formats side-by-side only for matching edits.
    chroma_path=report_path.with_name("mcp-444.json")
    if chroma_path.exists() and audit.name=="remote":
        chroma=json.loads(chroma_path.read_text())
        if chroma["binary_sha256"]==current and chroma["results"]:
            retry=chroma["results"]
            # Attribute codec error using the exact same preview pixels.
            # Conversion-only and lossy residuals are independent diagnostics.
            # Neither changes the threshold against the raw PNG.
            assert set(retry)=={k for k,r in results.items() if max(r["mp4_rgb_mae"])>=9}
            cases=[]
            for k in sorted(retry):
                for idx,f in enumerate((0,6,12)):
                    preview=f"{k}-preview-{f}.png"
                    assert (audit/preview).read_bytes()==(audit.parent/"remote-444"/preview).read_bytes()
                    with Image.open(audit/preview) as im:
                        assert im.size==(128,128)
                        cases.append((k,idx,f,im.convert("RGB")))
            raw=b"".join(im.tobytes() for _,_,_,im in cases)
            converted=subprocess.run(["ffmpeg","-v","error","-threads","1","-f","rawvideo",
                "-s","128x128","-pix_fmt","rgb24","-i","pipe:0","-filter_threads","1",
                "-vf","format=yuv420p,format=rgb24","-pix_fmt","rgb24","-f","rawvideo","-"],
                input=raw,stdout=subprocess.PIPE,check=True,timeout=30).stdout
            assert len(converted)==len(raw)
            diagnostics=[]
            stride=128*128*3
            for n,(k,idx,f,im) in enumerate(cases):
                recon=Image.frombytes("RGB",im.size,converted[n*stride:(n+1)*stride])
                def error(a,b):
                    return round(sum(ImageStat.Stat(ImageChops.difference(a,b)).mean)/3,4)
                with Image.open(audit/f"{k}-mp4-{f}.png") as frame:
                    assert error(frame,im)==results[k]["mp4_rgb_mae"][idx],k
                    assert error(frame,recon)==results[k]["mp4_after_420_mae"][idx],k
                diagnostics.append(dict(key=k,frame=f,converted=error(im,recon),
                    h264_420=results[k]["mp4_rgb_mae"][idx],h264_444=retry[k]["mp4_rgb_mae"][idx]))
            bad=[r for r in diagnostics if r["h264_420"]>=9]
            print("Frames above raw limit",len(bad),"above after conversion alone",
                  sum(r["converted"]>=9 for r in bad))
            (dst/"chroma-errors.json").write_text(json.dumps(
                dict(binary_sha256=current,threshold=9,frames=diagnostics),indent=2)+"\n")
            sheet=Image.new("RGB",(585,36+176*len(retry)),"#111522")
            draw=ImageDraw.Draw(sheet)
            for i,label in enumerate(("Default · f12","Preview","MP4 4:2:0","MP4 4:4:4")):
                draw.text((14+144*i,8),label,font=font,fill="white")
            for i,(k,row) in enumerate(sorted(retry.items())):
                y=36+176*i
                original=results[k]
                assert row["track"]==original["track"] and row["end_value"]==original["end_value"]
                probe=max(range(3), key=lambda idx:original["mp4_rgb_mae"][idx])
                f=(0,6,12)[probe]
                preview=f"{k}-preview-{f}.png"
                assert (audit/preview).read_bytes()==(audit.parent/"remote-444"/preview).read_bytes()
                for j,suffix in enumerate(("default",f"preview-{f}",f"mp4-{f}",f"mp4-{f}")):
                    folder=audit if j<3 else audit.parent/"remote-444"
                    with Image.open(folder/f"{k}-{suffix}.png") as im:
                        sheet.paste(im,(14+144*j,y))
                draw.text((14,y+134),k,font=font,fill="white")
                draw.text((158,y+134),f"Frame {f}",font=font,fill="white")
                for j,res in enumerate((original,row)):
                    error=res["mp4_rgb_mae"][probe]
                    draw.text((302+144*j,y+134),f"MAE {error:.2f}",font=font,
                              fill="#80e3d3" if error<9 else "#ffaf8b")
            sheet.save(dst/"chroma-checks.png")
