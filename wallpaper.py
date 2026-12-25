"""Read only a local wallpaper file; return a representative accent as R G B."""
import argparse, colorsys, os, re, subprocess
from pathlib import Path
from urllib.parse import unquote, urlsplit
from PIL import Image, ImageOps

CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")/"pixs-desktop"
SOURCE = CONFIG/"wallpaper-source"

def local_path(value):
    value = value.strip().strip('"')
    if value.startswith("file:"):
        url = urlsplit(value)
        if url.netloc not in ("", "localhost"): return None
        value = unquote(url.path)
    if "://" in value: return None
    p = Path(value).expanduser()
    if not p.is_absolute(): return None
    if p.is_dir():
        candidates = [i for i in (p/"contents/images").glob("*") if i.is_file()]
        p = max(candidates,key=lambda i:i.stat().st_size,default=p)
    return p if p.is_file() else None

def output(args):
    try:
        r=subprocess.run(args,capture_output=True,text=True,timeout=1,check=True)
        return r.stdout[:16000]
    except (OSError,subprocess.SubprocessError):return ""

def wallpaper_path():
    if SOURCE.is_file():
        try:
            p=local_path(SOURCE.read_text()[:4096])
            if p:return p
        except (OSError,ValueError):pass
    if os.environ.get("HYPRLAND_INSTANCE_SIGNATURE"):
        active=output(["hyprctl","hyprpaper","listactive"])
        for line in active.splitlines():
            item=line.split("=",1)[-1].strip()
            p=local_path(item)
            if p:return p
        for program in ("awww","swww"):
            for line in output([program,"query"]).splitlines():
                if "image:" in line:
                    p=local_path(line.split("image:",1)[1])
                    if p:return p
    desktop=os.environ.get("XDG_CURRENT_DESKTOP","").lower()
    if "kde" in desktop or "plasma" in desktop:
        rc=Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config")/"plasma-org.kde.plasma.desktop-appletsrc"
        try:
            group=""
            for line in rc.read_text().splitlines():
                if line.startswith("["):group=line
                elif "[Wallpaper]" in group and "[General]" in group and line.startswith("Image="):
                    p=local_path(line.partition("=")[2])
                    if p:return p
        except (OSError,ValueError):pass
    return None

def accent(path):
    with Image.open(path) as im:
        im=ImageOps.exif_transpose(im).convert("RGB")
        im.thumbnail((64,64))
        pixels=list(im.getdata())
    bins={}
    for r,g,b in pixels:
        h,s,v=colorsys.rgb_to_hsv(r/255,g/255,b/255)
        if s<.20 or v<.18:continue
        k=int(h*18)%18
        bins[k]=bins.get(k,0)+s*(.45+.55*v)
    if not bins:
        # Neutral wallpaper: use a soft graphite accent, not an arbitrary hue.
        return (115,118,130)
    h=(max(bins,key=bins.get)+.5)/18
    return tuple(round(c*255) for c in colorsys.hsv_to_rgb(h,.64,.90))

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--source",help="absolute local wallpaper path or auto")
    args=parser.parse_args()
    if args.source is not None:
        CONFIG.mkdir(mode=0o700,parents=True,exist_ok=True)
        if args.source=="auto":SOURCE.unlink(missing_ok=True)
        else:
            p=local_path(args.source)
            if p is None:parser.error("Файл обоев не найден.")
            accent(p)
            SOURCE.write_text(str(p))
    p=wallpaper_path()
    if p is None:print("none");return
    try:print(*accent(p))
    except (OSError,ValueError,Image.DecompressionBombError):print("none")

if __name__=="__main__":main()
