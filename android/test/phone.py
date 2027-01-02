"""Uses the app on a simulated or real phone over adb, with a test site served from this computer.
    python android/test/phone.py [name ...]     (adb in the PATH, the app installed, one phone connected)
The phone reaches this computer at 127.0.0.1:<port> through `adb reverse`. Pages report by asking for /said?...
"""
import base64, hashlib, itertools, json, os, re, shutil, struct, subprocess, sys, tempfile, threading, time, urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

APP = os.environ.get("APP", "browser.constellations.android")
PORT = int(os.environ.get("PORT", 8765))
BASE = "http://127.0.0.1:%d" % PORT
said, hits, results = [], [], []

PAGES = {
    "/": "<h1>Start</h1><a id=a href=/two>two</a>",
    "/two": "<h1>Two</h1>",
    "/ground": "<body style='height:5000px;margin:0'><script>document.body.style.background='#'+location.search.slice(1)</script>",
    "/bright": "<body style='margin:0;font-size:22px'>" + "".join("<div style='height:110px;background:%s'>A bright page with words on it, line %d</div>" % (c, i) for i, c in enumerate(("#fff", "#ffd34d", "#fff", "#ff5a5a", "#fff", "#48c6ff", "#fff", "#7be07b") * 8)),
    "/copy": "<button style='width:100%;height:60vh;font-size:40px' onclick=\"navigator.clipboard.writeText(location.search?'some plain words':'https://example.com/two').then(()=>say('copied'),e=>say('no '+e))\">copy</button>",
    "/tall": "<body style='height:9000px;margin:0'><script>say('tall')</script><p style='padding-top:300px'>tall page</p>"
             "<button id=foot style='position:fixed;left:0;right:0;bottom:0;height:60px;width:100%' onclick=\"say('foot')\">foot</button>",
    "/ask": "<script>onclick=()=>{const c=confirm('Go on?');say('confirm='+c);const p=prompt('Name?','abc');say('prompt='+p);alert('Hello there');say('alert')}</script><h1>tap me</h1>",
    "/pick": "<select id=s style='font-size:40px;margin:40px' onchange=\"say('select='+s.value)\"><option>one<option>two<option>three</select>",
    "/ads": "<div class='ad-container-middle' id=box style='height:50px'>ad</div><img src='/x.png?' onerror=\"say('own')\">"
            "<script>const t=(n,u)=>{const s=document.createElement('script');s.src=u;s.onload=()=>say(n+'=loaded');s.onerror=()=>say(n+'=stopped');document.head.append(s)};"
            "t('ga','https://www.google-analytics.com/analytics.js');t('dc','https://securepubads.g.doubleclick.net/tag/js/gpt.js');"
            "setTimeout(()=>say('box='+getComputedStyle(box).display),2500)</script>",
    "/window": "<script>onclick=()=>{const w=open('/child');say('open='+!!w)};setTimeout(()=>{const w=open('/uninvited');say('uninvited='+!!w)},300)</script><h1>window</h1>",
    "/child": "<script>say('child opener='+!!opener);setTimeout(()=>close(),2500)</script><h1>child</h1>",
    "/uninvited": "<script>say('uninvited shown')</script>",
    "/file": "<a href=/get style='font-size:40px;display:block;padding:80px 20px'>get the file</a><a href=/get target=_blank style='font-size:40px;display:block;padding:80px 20px'>get it beside</a>",
    "/apps": "<a href='tel:123456' style='font-size:40px;display:block;padding:60px 20px'>call</a><script>setTimeout(()=>{location='intent://x#Intent;scheme=mailto;end'},400);"
             "setTimeout(()=>{location='file:///sdcard/x'},900);setTimeout(()=>say('still here'),1800)</script>",
    "/powers": "<script>navigator.geolocation.getCurrentPosition(()=>say('place=given'),()=>say('place=refused'));Notification.requestPermission().then(r=>say('notes='+r));"
               "say('gpc='+navigator.globalPrivacyControl);say('port='+(typeof browser)+typeof chrome);"
               "(navigator.mediaDevices?navigator.mediaDevices.getUserMedia({audio:true}):Promise.reject()).then(()=>say('mic=given'),()=>say('mic=refused'))</script>",
    "/full": "<video id=v style='width:100%' ></video><h1>full</h1><script>onclick=()=>document.documentElement.requestFullscreen().then(()=>say('full '+innerWidth+'x'+innerHeight))</script>",
    "/type": "<input id=i style='position:absolute;top:70vh;font-size:30px;width:90%'><script>i.onfocus=()=>{const t=Date.now(),h=innerHeight,k=setInterval(()=>{const r=i.getBoundingClientRect(),v=visualViewport,s=v.height<h-100&&r.bottom<=v.height+v.offsetTop;if(s||Date.now()-t>4000){clearInterval(k);say('field '+(s?'seen':'covered')+' after '+(Date.now()-t))}},50)};i.oninput=()=>say('typed='+i.value)</script>",
    "/hold": "<body style='margin:0'><a href=/two style='display:block;font-size:40px;padding:120px 20px'>held link</a>",
}
TEXT = "Die Sterne standen klar über dem Meer, und die Seeleute lasen ihren Weg am Himmel ab. Jeder kannte die Sterne seiner Heimat. "
PAGES["/article"] = "<main><article><h1>Der Himmel als Karte</h1>" + ("<p>%s</p>" % (TEXT * 3)) * 6 + "</article></main>"
PAGES["/login"] = "<form method=post action=/in style='font-size:40px'><input id=n name=name autocomplete=username style='font-size:30px;display:block;margin:40px 20px;width:80%'><input id=p type=password name=word autocomplete=current-password style='font-size:30px;display:block;margin:40px 20px;width:80%'><button style='font-size:40px;margin:20px'>Enter</button></form><script>p.oninput=()=>say('word='+p.value+' name='+n.value)</script>"
FIELD = "<input id=%s %s style='position:absolute;left:5%%;width:90%%;height:9vh;font-size:26px;top:%dvh'>"
PAGES["/form-app"] = "<div id=b>" + FIELD % ("u", "name=user", 4) + FIELD % ("p", "type=password", 16) + "</div><script>onkeydown=e=>{if(e.key==='Enter')fetch('/two').then(()=>{say('tried '+p.value);if(p.value==='wrong')p.value='';else b.innerHTML='<h1>Welcome</h1>'})}</script>"
PAGES["/form-name"] = "<form action=/form-word>" + FIELD % ("u", "name=user autocomplete=username", 4) + "</form>"
PAGES["/form-word"] = "<form method=post action=/in>" + FIELD % ("p", "type=password name=p autocomplete=current-password", 4) + "</form>"
PAGES["/form-change"] = "<form method=post action=/in>" + FIELD % ("u", "name=username autocomplete=username", 4) + "".join(FIELD % (n, "type=password name=" + n, y) for n, y in (("o", 16), ("n", 28), ("c", 40))) + "<button style='position:absolute;top:52vh'>Change</button></form>"
for _n in ("app", "name", "word", "change"):
    PAGES["/form-" + _n] += "<script>oninput=e=>say('typed '+e.target.id+'='+e.target.value)</script>"
PAGES["/files"] = "".join("<a href=%s style='font-size:36px;display:block;padding:26px 20px'>%s</a>" % (u, n) for u, n in (("/big.bin", "large file"), ("/slow.bin", "slow file"), ("/bad.docx", "bad file"), ("/p.webp", "a picture"), ("/chart.pdf", "a chart"), ("/film.mp4", "a film"), ("/tone.mp3", "a sound"))) 
PAGES["/video"] = "<video id=v loop playsinline src=/video.webm style='width:100%'></video><h1>video</h1><script>onclick=()=>{v.play();v.requestFullscreen().then(()=>say('playing'))};setInterval(()=>say('at='+v.currentTime.toFixed(1)+' '+innerWidth),500)</script>"
PLAYS = "setInterval(()=>say('at='+v.currentTime.toFixed(1)+(v.paused?' paused':' going')+' style='+v.getAttribute('style')+' '+v.popover),400)"
PAGES["/film"] = "<div id=b><video id=v playsinline src=/film.mp4 style='width:60%'><track kind=subtitles srclang=en label=English src=/film.vtt default><track kind=subtitles srclang=de label=Deutsch src=/film-de.vtt></video></div><h1>film</h1><script>onclick=()=>{v.play();b.requestFullscreen().then(()=>say('playing'))};" + PLAYS + "</script>"
# A player that writes its subtitles into the page by itself, as many do.
PAGES["/written"] = "<div id=b><video id=v playsinline src=/film.mp4 style='width:60%'></video><div class=jw-captions style='position:absolute;bottom:20px'><span id=c></span></div></div><h1>written</h1><script>onclick=()=>{v.play();b.requestFullscreen()};setInterval(()=>{const t='Line of the site '+(v.currentTime>1?'two':'one');if(c.textContent!==t)c.textContent=t},300)</script>"
PAGES["/framed"] = "<iframe src=/inner style='width:300px;height:220px;border:0;transform:scale(1)'></iframe><h1>framed</h1>"
PAGES["/inner"] = "<video id=v src=/film.mp4 style='width:90%'></video><script>onclick=()=>v.play();setInterval(()=>say('in='+v.getBoundingClientRect().width+'x'+innerWidth),400)</script>"
BIG = bytes(range(256)) * 80000  # 20 MB
HELD = {}  # seconds until the rest of a file comes, for who loads it as a file
FILES = {"/big.bin": (BIG, "application/octet-stream"), "/slow.bin": (BIG[:9_000_000], "application/octet-stream"),
         # A Windows program that calls itself a document.
         "/bad.docx": (b"MZ" + bytes(5000), "application/octet-stream"),
         "/p.webp": (base64.b64decode("UklGRjoAAABXRUJQVlA4IC4AAAAQAgCdASoIAAgAAUAmJaACdLoB+AH4AAPIAP7l+j/6yq+So/cl/+t/9QQH5cgA"), "image/webp")}
def one_page():
    """A small, real PDF with one line on it."""
    text = b"BT /F1 40 Tf 60 700 Td (Orion chart) Tj ET"
    parts = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>", b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
             b"<</Length %d>>stream\n%s\nendstream" % (len(text), text), b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]
    out, at = b"%PDF-1.4\n", []
    for i, x in enumerate(parts, 1):
        at.append(len(out)); out += b"%d 0 obj%s endobj\n" % (i, x)
    start = len(out)
    return out + b"xref\n0 6\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % a for a in at) + b"trailer<</Size 6/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF" % start


FILES["/video.webm"] = (open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "video.webm"), "rb").read(), "video/webm")
HERE = os.path.dirname(os.path.abspath(__file__))
FILES["/film.mp4"] = (open(os.path.join(HERE, "film.mp4"), "rb").read(), "video/mp4")
VTT = "WEBVTT\n\n00:00.000 --> 00:59.000\n<i>%s</i> stars\n"
FILES["/film.vtt"] = ((VTT % "Bright").encode(), "text/vtt")
FILES["/film-de.vtt"] = ((VTT % "Helle").encode(), "text/vtt")
FILES["/tone.mp3"] = (open(os.path.join(HERE, "tone.mp3"), "rb").read(), "audio/mpeg")
# A page like a video site's: its film is fed by a script; previews that run by themselves and a banner are ordinary files.
STYLE = "<style>body{margin:0;font:16px sans-serif;background:%s;color:%s}p,h2{margin:14px 16px;line-height:1.5}</style>"
LONG = "".join("<p>%s</p>" % (TEXT * 2) for _ in range(14))
PAGES["/site"] = STYLE % ("#0f0f0f", "#eee") + "<div id=player><video id=v playsinline style='width:100%;aspect-ratio:16/9;background:#000'></video></div><h2>A long film</h2>" \
    "<div class='ad-banner'><video id=ad muted loop playsinline src=/tiny.mp4?banner style='width:300px;height:250px'></video></div>" \
    + "".join("<div><a href=/two><video class=preview muted loop playsinline src=/tiny.mp4?%d style='width:100%%;aspect-ratio:16/9'></video></a><p>Another film %d</p></div>" % (i, i) for i in range(3)) + \
    "<script>const m=new MediaSource();v.src=URL.createObjectURL(m);m.onsourceopen=async()=>{await fetch('/stream/all.m3u8');const b=m.addSourceBuffer('video/mp4; codecs=\"avc1.42E01E,mp4a.40.2\"');" \
    "b.appendBuffer(await(await fetch('/fragments.mp4')).arrayBuffer());b.onupdateend=()=>{m.endOfStream();say('ready')}};" \
    "const go=()=>document.querySelectorAll('video[muted]').forEach(x=>x.play());setTimeout(go,500);player.onclick=()=>v.paused?v.play().then(()=>say('film')):v.pause()</script>"
# The same player on pages where an address is left over that is not the film: none at all, and one that leads to a web page.
for name, left in (("empty", ""), ("left", "/two")):
    PAGES["/site-" + name] = PAGES["/site"].replace("background:#000'></video></div>", "background:#000'><source src='%s' type='video/mp4'></video></div>" % left, 1)
PAGES["/inline"] = STYLE % ("#fff", "#222") + "<video id=v playsinline src=/film.mp4 style='width:100%;aspect-ratio:16/9;background:#000'></video><h2>A film on a white page</h2>" + LONG + "<script>v.onclick=()=>v.paused?v.play().then(()=>say('playing')):v.pause()</script>"
PAGES["/white"] = STYLE % ("#fff", "#222") + "<h2>White</h2>" + LONG + "<p id=end onclick=\"say('end')\" style='text-align:center;margin-bottom:0;background:#0f8'>the very last line</p>"
PAGES["/shop"] = STYLE % ("#fff", "#222") + "<h2>Shop</h2>" + LONG + "<nav style='position:fixed;left:0;right:0;bottom:0;height:56px;background:#eee;display:flex;justify-content:space-around;align-items:center'><b onclick=\"say('one')\">Home</b><b id=mid onclick=\"say('mid')\">Search</b><b>Bag</b></nav>"
PAGES["/chat"] = STYLE % ("#fff", "#222") + "<div style='height:100vh;display:flex;flex-direction:column'><div style='flex:1;overflow:auto'><h2>Chat</h2>" + LONG + "</div><div style='padding:10px;background:#ddd'><input id=i aria-label=Message placeholder=Message style='width:90%;font-size:18px;padding:8px;border:0;background:#8f0'></div></div>"
LOW = "<button style='position:fixed;%s;height:44px;font-size:16px;z-index:9;border:0;color:#000;background:%s' onclick=\"event.stopPropagation();say('%s')\">%s</button>"
# A bar over the whole width, and a box with its own button that stands on it: both have to be free.
PAGES["/stack"] = STYLE % ("#fff", "#222") + "<h2>Stack</h2>" + LONG + "<div style='position:fixed;left:0;right:0;bottom:0;height:56px;background:#123456'></div>" + LOW % ("left:25%;width:50%;bottom:0;height:56px", "#f00", "tabs", "Tabs") \
    + "<div style='position:fixed;right:20%;left:20%;bottom:56px;height:60px;background:#eee;z-index:8'>Manage</div>" + LOW % ("right:42%;width:60px;bottom:62px", "#0f0", "closed", "Close box")
PAGES["/corner"] = STYLE % ("#fff", "#222") + "<h2>Corner</h2>" + LONG + LOW % ("right:12px;width:90px;bottom:12px", "#f0f", "help", "Help chat") + LOW % ("left:38%;width:90px;bottom:0", "#0ff", "middle", "Middle one")
PAGES["/deep"] = STYLE % ("#fff", "#222") + "<h2>Deep</h2>" + LONG + LOW % ("left:30%;width:40%;top:calc(100vh - 44px)", "#ff0", "deep", "Deep one")
PAGES["/app"] = STYLE % ("#fff", "#222") + "<style>html,body{margin:0;overflow:hidden}</style><div style='position:fixed;top:0;left:0;right:0;height:100vh;background:#203040'>" + LOW.replace("fixed", "absolute") % ("left:30%;width:40%;bottom:0", "#f80", "sent", "Send it") + "</div>"
PAGES["/notice"] = STYLE % ("#fff", "#222") + "<h2>News</h2>" + LONG + "<div style='position:fixed;left:0;right:0;bottom:0;background:#333;color:#fff;padding:10px 0'><p>We value your privacy. " + TEXT * 2 + "</p><p><button style='width:100%;font-size:20px;padding:10px;border:0;background:#08f' onclick=\"say('fine')\">Fine</button></p></div>"
FILES["/chart.pdf"] = (one_page(), "application/pdf")
PAGES["/scripts"] = "".join("<a href=%s style='font-size:36px;display:block;padding:40px 20px'>%s</a>" % (u, n) for u, n in (("/get.php?id=7", "told what it is"), ("/down.php?id=7", "told nothing")))
FILES["/get.php"] = FILES["/film.mp4"]
FILES["/down.php"] = (FILES["/film.mp4"][0], "application/octet-stream")
# Films whose address is a script, played on the page: one only for a visitor who came from there, one only for a player.
FILES["/play.php"] = FILES["/once.php"] = FILES["/down.php"]
FILES["/part.php"] = FILES["/down.php"]
for _n in ("play", "part", "once"):
    PAGES["/handed-" + _n] = "<script>document.cookie='seat=1;path=/'</script><video id=v playsinline style='width:60%%'></video><h1>handed</h1><script>v.src='/%s.php?id=7';onclick=()=>{v.play();v.requestFullscreen().then(()=>say('playing'))}</script>" % _n
TEMP = tempfile.mkdtemp(prefix="phone-")


def streams():
    """The film in pieces and two sizes, once as it is and once encrypted."""
    if "/stream" in PAGES:
        return True
    if not shutil.which("ffmpeg"):
        return False
    key = os.path.join(TEMP, "key"); open(key, "wb").write(bytes(range(16))); open(key + "info", "w").write("key.bin\n%s\n%s\n" % (key, "00" * 16))
    for way in ("stream", "locked"):
        for high in (360, 180):
            out = os.path.join(TEMP, way, str(high)); os.makedirs(out)
            subprocess.run(["ffmpeg", "-v", "error", "-t", "20", "-i", os.path.join(HERE, "film.mp4"), "-vf", "scale=-2:%d" % high, "-c:v", "libx264", "-preset", "veryfast", "-bf", "2", "-g", "25", "-c:a", "aac", "-hls_time", "4", "-hls_list_size", "0",
                            *(["-hls_key_info_file", key + "info"] if way == "locked" else []), os.path.join(out, "list.m3u8")], check=True)
            for f in os.listdir(out):
                FILES["/%s/%d/%s" % (way, high, f)] = (open(os.path.join(out, f), "rb").read(), "application/vnd.apple.mpegurl" if f.endswith("m3u8") else "video/mp2t")
            FILES["/%s/%d/key.bin" % (way, high)] = (bytes(range(16)), "application/octet-stream")
        out = os.path.join(TEMP, "fragments.mp4")
        if not os.path.exists(out):
            film = os.path.join(HERE, "film.mp4")
            subprocess.run(["ffmpeg", "-v", "error", "-t", "20", "-i", film, "-vf", "scale=-2:360", "-c:v", "libx264", "-profile:v", "baseline", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "frag_keyframe+empty_moov+default_base_moof", out], check=True)
            FILES["/fragments.mp4"] = (open(out, "rb").read(), "application/octet-stream")
            tiny = os.path.join(TEMP, "tiny.mp4")
            subprocess.run(["ffmpeg", "-v", "error", "-t", "6", "-i", film, "-an", "-vf", "hue=h=120,scale=-2:180", "-c:v", "libx264", "-pix_fmt", "yuv420p", tiny], check=True)
            FILES["/tiny.mp4"] = (open(tiny, "rb").read(), "video/mp4")
        FILES["/%s/all.m3u8" % way] = (("#EXTM3U\n" + "".join("#EXT-X-STREAM-INF:BANDWIDTH=%d,RESOLUTION=%dx%d\n%d/list.m3u8\n" % (h * 2000, h * 16 // 9, h, h) for h in (180, 360))).encode(), "application/vnd.apple.mpegurl")
        PAGES["/" + way] = "<h1>%s</h1><script>fetch('/%s/all.m3u8').then(r=>r.text()).then(()=>say('listed'))</script>" % (way, way)
    # The third is as other sites make them: VP9 in MP4 pieces, with a head of their own, and the sound in a list beside it.
    for name, how in (("360", ["-map", "0:v", "-vf", "scale=-2:360", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "25"]), ("180", ["-map", "0:v", "-vf", "scale=-2:180", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "25"]), ("sound", ["-map", "0:a", "-c:a", "aac"])):
        out = os.path.join(TEMP, "parts", name); os.makedirs(out)
        subprocess.run(["ffmpeg", "-v", "error", "-t", "20", "-i", os.path.join(HERE, "film.mp4"), *how, "-hls_time", "4", "-hls_list_size", "0", "-hls_segment_type", "fmp4", "-hls_fmp4_init_filename", "head.mp4", "-hls_segment_filename", os.path.join(out, "%d.m4s"), os.path.join(out, "list.m3u8")], check=True)
        for f in os.listdir(out): FILES["/parts/%s/%s" % (name, f)] = (open(os.path.join(out, f), "rb").read(), "application/vnd.apple.mpegurl" if f.endswith("m3u8") else "video/mp4")
    FILES["/parts/all.m3u8"] = (('#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="Sound",DEFAULT=YES,AUTOSELECT=YES,URI="sound/list.m3u8"\n' + "".join('#EXT-X-STREAM-INF:BANDWIDTH=%d,RESOLUTION=%dx%d,CODECS="vp09.00.30.08,mp4a.40.2",AUDIO="a"\n%d/list.m3u8\n' % (h * 2000, h * 16 // 9, h, h) for h in (180, 360))).encode(), "application/vnd.apple.mpegurl")
    PAGES["/parts"] = "<h1>parts</h1><script>fetch('/parts/all.m3u8').then(r=>r.text()).then(()=>say('listed'))</script>"
    return True


parts, asked, fetched = [], [], []
HEAD = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>%s</title><script>const say=x=>fetch('/said?'+encodeURIComponent(x),{keepalive:true})</script>"


tokens = []


class Site(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path, _, query = self.path.partition("?")
        hits.append(path)
        if path == "/api/tokens/self": tokens.append(self.headers.get("Authorization"))
        if path == "/said":
            said.append(urllib.parse.unquote(query))
        body, code, more = b"", 200, {}
        if path in PAGES:
            body, more = (HEAD % ("Page " + path.strip("/") or "start") + PAGES[path]).encode(), {"Content-Type": "text/html"}
        elif path == "/get":
            body, more = b"x" * 300000, {"Content-Type": "application/octet-stream", "Content-Disposition": 'attachment; filename="../test-file.bin"'}
        elif path == "/play.php" and not ("seat=1" in (self.headers.get("Cookie") or "") and "/handed" in (self.headers.get("Referer") or "")) \
                or path == "/part.php" and not self.headers.get("Range") or path == "/once.php" and self.headers.get("Sec-Fetch-Dest") != "video":
            body, more = (HEAD % "Sign in" + "<h1>sign in</h1>").encode(), {"Content-Type": "text/html"}
        elif path in FILES:
            data, kind = FILES[path]
            fetched.append(path)
            more = {"Content-Type": kind, "Accept-Ranges": "bytes", "ETag": '"one"', "Content-Disposition": "inline" if kind == "video/webm" else "attachment"}
            r = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "")
            if r:
                a, b = int(r[1]), int(r[2] or len(data) - 1)
                parts.append((a, b))
                body, code = data[a:b + 1], 206
                more["Content-Range"] = "bytes %d-%d/%d" % (a, b, len(data))
            else:
                body = data
            if path + " waits" in FILES:  # half of it, a rest, and the other half
                self.send_response(code); [self.send_header(k, v) for k, v in more.items()]; self.send_header("Content-Length", str(len(body))); self.end_headers()
                half = len(body) // 2; self.wfile.write(body[:half])
                for _ in range(FILES[path + " waits"] // 5):  # a few bytes now and then: a silent server is given up
                    self.wfile.write(body[half:half + 1]); half += 1; time.sleep(5)
                self.wfile.write(body[half:])
                return
            if path.endswith("slow.bin"):
                return self.drip(code, more, body)
        elif path == "/api/tags":
            body = b'{"models":[{"name":"little"},{"name":"other"}]}'
        elif path == "/api/ps":
            body = b'{"models":[{"name":"little","context_length":4096}]}'
        elif path == "/v1/models":
            body = b'{"data":[{"id":"painter","architecture":{"input_modalities":["text"],"output_modalities":["image"]}}]}'
        elif path != "/said":
            code = 404
        self.send_response(code)
        for k, v in more.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if path in HELD and self.headers.get("Sec-Fetch-Dest") != "video": self.wfile.write(body[:1000]); time.sleep(HELD[path]); body = body[1000:]
        self.wfile.write(body)

    def drip(self, code, more, body):
        self.send_response(code)
        for k, v in more.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            for i in range(0, len(body), 60000):
                self.wfile.write(body[i:i + 60000]); time.sleep(1)
        except OSError:
            pass  # stopped by the app

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        hits.append(self.path)
        def out(v, code=200):
            b = json.dumps(v).encode(); self.send_response(code); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
        if self.path == "/api/show":
            return out({"capabilities": ["completion"] + ["vision"] * (json.loads(body)["model"] == "other")})
        if self.path == "/v1/images/generations":
            drawn.append(json.loads(body)); return out({"data": [{"b64_json": base64.b64encode(FILES["/drawn.png"][0] if "/drawn.png" in FILES else png(60, 40)).decode()}]})
        if self.path == "/mcp":
            q = json.loads(body); used.append((q["method"], q["params"].get("name"), q["params"].get("arguments"), self.headers.get("Authorization")))
            if self.headers.get("Authorization") != "Bearer star-key": return out({}, 401)
            return out({"jsonrpc": "2.0", "id": q["id"], "result": {"tools": [{"name": "add_note", "description": "Adds a note", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}}, {"name": "find", "description": "Finds notes", "annotations": {"readOnlyHint": True}}]} if q["method"] == "tools/list" else {"content": [{"type": "text", "text": "Written down"}]}})
        if self.path != "/v1/chat/completions":
            said.append("sent " + body)
            out = (HEAD % "Inside" + "<h1>inside</h1>").encode()
            self.send_response(200); self.send_header("Content-Type", "text/html"); self.send_header("Content-Length", str(len(out))); self.end_headers(); self.wfile.write(out)
            return
        q = json.loads(body)
        asked.append(q)
        last = q["messages"][-1]["content"]
        last = last if isinstance(last, str) else last[-1]["text"]
        words = '{"tool":"read_page","url":"http://192.168.1.1/"}' if "router" in last and "Tool result" not in last or "endless" in str(q["messages"][1:]) else '{"tool":"mcp","server":"Desk","name":"add_note","args":{"text":"buy milk"}}' if "jot" in last and "Tool result" not in last else "Mars is red [2]." if "mars" in last else "one two " + "three " * 30 + "ten" if "slowly" in last else "**Orion** is a constellation." if "Tool result" not in last else "It said: " + last.splitlines()[1]
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.send_header("Connection", "close"); self.end_headers()
        if "mars" in last: self.wfile.write(b'data: {"sources":[{"title":"First","url":"https://one.example/"},{"title":"Red planet","url":"https://two.example/"}]}\n\n')
        for w in re.findall(r"\S+\s*", words):
            if "slowly" in last: time.sleep(.7)
            self.wfile.write(b"data: " + json.dumps({"choices": [{"delta": {"content": w}}]}).encode() + b"\n\n"); self.wfile.flush(); time.sleep(.03)
        self.wfile.write(b"data: [DONE]\n\n")

    def log_message(self, *a):
        pass


def adb(*a, out=False):
    r = subprocess.run(["adb", *a], capture_output=True, text=out != "raw", timeout=40)
    return r.stdout if out else r.returncode


REAL = True  # a phone somebody uses; set at the start


class InUse(BaseException):
    """The phone shows something else: whoever holds it goes first."""


def sh(cmd):
    if REAL:
        # Nobody's files, and no touch on anything but the app that is tested.
        assert "/sdcard" not in cmd and "locksettings" not in cmd and "settings put" not in cmd, "only on a simulated phone: " + cmd
        if cmd.startswith("input ") and APP not in adb("shell", "dumpsys window | grep mCurrentFocus", out=True):
            raise InUse(cmd)
    return adb("shell", cmd, out=True)


def picture(name):
    """Into out/phone, to be looked at."""
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "out", "phone"); os.makedirs(out, exist_ok=True)
    sh("screencap -p /sdcard/s.png"); adb("pull", "/sdcard/s.png", os.path.join(out, name + ".png")); sh("rm -f /sdcard/s.png")


def colour(name, rgb):
    """How many points of a picture have this colour."""
    from PIL import Image
    want = (rgb >> 16, rgb >> 8 & 255, rgb & 255)
    with Image.open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "out", "phone", name + ".png")) as i:
        return sum(n for n, c in i.convert("RGB").getcolors(1 << 24) if max(abs(a - b) for a, b in zip(c, want)) < 6)


def pixel(x, y):
    raw = adb("exec-out", "screencap", out="raw"); w = int.from_bytes(raw[:4], "little"); i = len(raw) - w * int.from_bytes(raw[4:8], "little") * 4 + (int(y) * w + int(x)) * 4
    return tuple(raw[i:i + 3])


def spot(rgb):
    """The middle of what has this colour on the screen, and its lower edge: the engine lifts what is fixed in a page without Android hearing of it."""
    raw = adb("exec-out", "screencap", out="raw"); w = int.from_bytes(raw[:4], "little"); h = int.from_bytes(raw[4:8], "little"); raw = raw[len(raw) - w * h * 4:]; want = bytes(rgb)
    at = [(x, y) for y in range(0, h, 4) for x in range(0, w, 8) if raw[(y * w + x) * 4:(y * w + x) * 4 + 3] == want]
    return at and (sorted(x for x, _ in at)[len(at) // 2], sorted(y for _, y in at)[len(at) // 2], at[-1][1])


def names():
    """[(name, x, y)] of what is on the screen."""
    found, nodes = [], []
    for _ in range(4):  # it gives nothing while something on the screen still moves
        nodes = nodes or re.findall(r"<node [^>]*>", adb("exec-out", "uiautomator dump /dev/tty", out=True))
    for n in nodes:
        g = lambda k: (re.search(k + r'="([^"]*)"', n) or [0, ""])[1]
        b = [int(v) for v in re.findall(r"\d+", g("bounds"))]
        if b == [0, 0, 0, 0]:  # Android 11 names what is scrolled out of sight as well
            continue
        for t in {g("content-desc"), g("text")} - {""}:
            found.append((t.replace("&#8217;", "’").replace("&amp;", "&"), (b[0] + b[2]) // 2, (b[1] + b[3]) // 2))
    return found


def see(start, wait=4):
    end = time.time() + wait
    while True:
        now = names()
        for n in now:
            if n[0].startswith(start):
                return n
        # Left alone, the bar is a pill: a tap brings it back.
        p = [n for n in now if n[0] == "Show the bar"] if start.startswith(("Page menu", "Address", "Open the trail", "Not secure")) else []
        if p:
            sh("input tap %d %d" % p[0][1:]); time.sleep(.5)
            continue
        if time.time() > end:
            return None


def wake():
    """The bar with its whole time before it: it draws together after four seconds, and looking takes some of them."""
    n = see("Show the bar", 7)
    if n:
        sh("input tap %d %d" % n[1:]); time.sleep(.5)
    return bool(n)


def tap(start, wait=4):
    n = see(start, wait)
    # On a page the bar may be about to go: it is tapped when it has just come.
    if n and start.startswith(("Page menu", "Address", "Open the trail", "Not secure")):
        now = {x[0] for x in names()}
        if "Show the bar" in now or {"Back", "Page menu"} <= now:
            wake()
    if n:
        sh("input tap %d %d" % n[1:])
    return bool(n)


def heard(what, wait=6):
    end = time.time() + wait
    while time.time() < end:
        for s in said:
            if s.startswith(what):
                return s
        time.sleep(.05)
    return None


def go(path):
    said.clear()
    hits.clear()
    # `</dev/null` and the quotes: the address goes through the phone's shell.
    sh("am start -a android.intent.action.VIEW -d '%s' %s" % (path if "://" in path else BASE + path, APP))
    end = time.time() + 8
    while "://" not in path and path not in hits and time.time() < end:
        time.sleep(.05)
    time.sleep(.8)


def check(name, ok, more=""):
    results.append(bool(ok))
    print("%s %s%s" % ("PASS" if ok else "FAIL", name, " :: %s" % (more,) if more != "" else ""), flush=True)


W, H = 0, 0
bar = lambda: int(H - 60 * D)
back = lambda: sh("input keyevent BACK")


def turn(side):
    """Puts the phone on its side (1) or upright (0). The system setting alone is not listened to."""
    sh("cmd window user-rotation lock %d" % side)
    ok = False
    for _ in range(12):
        time.sleep(.5); ok = ("ROTATION_90" if side else "ROTATION_0") in sh("dumpsys window displays | grep mCurrentRotation")
        if ok: break
    time.sleep(1.5); check("the phone is turned" if side else "the phone is upright", ok)


def t_glass():
    """The pill as glass: the page shines through, plain when the battery is saved or someone wants it so; its card swings out of it, or is just there without motion; and nothing is drawn while all is still."""
    under = lambda: (lambda n: pixel(n[1], n[2] - 13 * D))(see("Show the bar", 7)); far = lambda a, b: max(abs(x - y) for x, y in zip(a, b))
    def hold(): n = see("Show the bar", 7); sh("input swipe %d %d %d %d 700" % (n[1], n[2], n[1], n[2])); time.sleep(.9)
    open = lambda: any(x[0].startswith("Nothing plays") for x in names())
    def drawn(): sh("dumpsys gfxinfo %s reset" % APP); time.sleep(3); return int(re.search(r"Total frames rendered: (\d+)", sh("dumpsys gfxinfo " + APP)).group(1))
    seen = {}
    for c in ("ffffff", "ff0000", "000000"): go("/ground?" + c); time.sleep(5); seen[c] = under()
    check("the page shines through the glass", seen["ffffff"][1] > 40 and seen["ff0000"][0] > seen["ff0000"][1] + 15 and max(seen["000000"]) < 38, seen); picture("glass-black")
    check("... but never so bright that words are lost", max(max(x) for x in seen.values()) < 76, seen)
    n = drawn(); check("nothing is drawn while all is still", n <= 2, n)
    go("/ground?ffffff"); hold(); check("held, its card comes", open()); back(); time.sleep(.8); check("... and goes", not open())
    sh("dumpsys battery unplug; cmd power set-mode 1"); time.sleep(1.5); go("/ground?ffffff"); time.sleep(5); a = under(); check("with the battery saved it is plain", max(a) < 38, a); hold(); check("... its card comes all the same", open()); back()
    sh("cmd power set-mode 0; dumpsys battery reset"); time.sleep(1.5); go("/ground?ffffff"); time.sleep(5); a = under(); check("... and glass again after that", a[1] > 40, a)
    sh("settings put global animator_duration_scale 0"); go("/ground?ffffff"); time.sleep(5); hold(); check("without motion the card is there", open()); back(); time.sleep(.5); check("... and gone", not open()); sh("settings put global animator_duration_scale 1")
    for way, fine in (("Off", lambda a: max(a) < 32), ("Full", lambda a: a[1] > seen["ffffff"][1] + 6), ("Light", lambda a: abs(a[1] - seen["ffffff"][1]) < 4)):
        open_page("Appearance"); scroll_to("Glass"); tap("Glass"); time.sleep(.5); tap(way, 2); time.sleep(.5); leave(); go("/ground?ffffff"); time.sleep(5); a = under(); check("set to %s" % way, fine(a), (a, seen["ffffff"]))
    picture("glass-light")


def t_scroll():
    go("/tall")
    check("a page loads", heard("tall"))
    foot, n = see("foot"), see("Page menu"); check("a bar of the page's own stands above ours (A4)", foot and n and foot[2] < n[2] - 40 * D, (foot, n))
    tap("foot")
    check("... and can be tapped", heard("foot"))
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    n = names()
    check("scrolling down: the bar becomes the site's name", any(t[0] == "Show the bar" for t in n) and not any(t[0] == "Page menu" for t in n))
    said.clear()
    n, foot = see("Show the bar", 1), see("foot", 1); check("... and the page's bar above that too", n and foot and foot[2] < n[2] - 20 * D, (foot, n))
    sh("input tap %d %d" % (foot[1], foot[2])); check("... which can still be tapped", heard("foot", 2))
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .3, W / 2, H * .5)); time.sleep(.8)
    check("scrolling up: it stays small", any(t[0] == "Show the bar" for t in names()))
    tap("Show the bar")
    check("a tap brings the bar back", any(t[0] == "Page menu" for t in names()))
    time.sleep(4.5)
    check("left alone, it draws together again", any(t[0] == "Show the bar" for t in names()))
    go("/type"); time.sleep(5); check("... on a page that doesn't scroll too", any(t[0] == "Show the bar" for t in names()))


def t_bottom():
    """The page goes down to the edge of the screen, and nothing of it stays behind the pill."""
    px = pixel; low = H - (48 * D if sh("settings get secure navigation_mode").strip() == "0" else 0)  # above Android's three buttons
    go("/white"); time.sleep(1); check("the page is seen beside the bar and below it", all(sum(px(4 * D, low - y * D)) > 700 for y in (4, 40, 90)), [px(4 * D, low - y * D) for y in (4, 40, 90)])
    time.sleep(4); n = see("Show the bar", 3); check("... and beside the pill", all(sum(px(4 * D, low - y * D)) > 700 for y in (4, 20, 40)))
    for _ in range(9): sh("input swipe %d %d %d %d 80" % (W / 2, H * .75, W / 2, H * .15))
    time.sleep(1.5); e = spot((0, 255, 136)); check("its last line can be read above the pill", e and n and e[2] < n[2] - 20 * D, (e, n))
    wake(); time.sleep(.7); e, b = spot((0, 255, 136)), see("Page menu", 2); check("... and above the bar", e and b and e[2] < b[2] - 26 * D, (e, b))
    go("/chat"); time.sleep(5); n, f = see("Show the bar", 3), spot((136, 255, 0))
    check("the line of a chat is not under the pill", n and f and f[2] + 12 * D < n[2], (n, f))
    f and sh("input tap %d %d" % f[:2]); time.sleep(2); f = spot((136, 255, 0)); check("with the keyboard open it stands above that", f and f[2] < H * .75, f); picture("bottom-keys")
    sh("input text hello"); time.sleep(.7); check("... and can be written in", see("hello", 3)); back(); time.sleep(.5)
    go("/notice"); time.sleep(2); tap("Page menu") ; time.sleep(.5); back(); time.sleep(.5); f, b = spot((0, 136, 255)), see("Page menu", 3); check("the buttons of a notice stand above the bar", f and b and f[2] < b[2] - 40 * D, (f, b))
    said.clear(); f and sh("input tap %d %d" % f[:2]); check("... and can be tapped", heard("fine"))
    go("/two")


def t_lifted():
    """Whatever a page keeps at its bottom can be seen and tapped, beside the bar, beside the pill, at the page's end and sideways."""
    RGB = {"tabs": (255, 0, 0), "closed": (0, 255, 0), "help": (255, 0, 255), "middle": (0, 255, 255), "deep": (255, 255, 0), "sent": (255, 136, 0)}
    def free(hears, where, pill=None):
        for h in hears:
            said.clear(); p = spot(RGB[h])
            if pill: check("%s stands above the pill %s" % (h, where), p and p[2] < pill[2] - 14 * D, (p, pill))
            if p: sh("input tap %d %d" % p[:2])
            check("%s can be tapped %s" % (h, where), p and heard(h, 3), p)
    for path, hears in (("/stack", ("closed", "tabs")), ("/corner", ("help", "middle")), ("/deep", ("deep",)), ("/app", ("sent",))):
        go(path); time.sleep(1.5); free(hears, "beside the bar on " + path); picture("bottom-bar-" + path[1:])
        pill = see("Show the bar", 7); time.sleep(.6); free(hears, "beside the pill on " + path, pill); picture("bottom-pill-" + path[1:])
        if path != "/app":
            for _ in range(6): sh("input swipe %d %d %d %d 60" % (W * .9, H * .7, W * .9, H * .15))
            time.sleep(1); free(hears, "at the end of " + path)
    turn(1)
    for path, hears in (("/stack", ("closed", "tabs")), ("/app", ("sent",))): go(path); time.sleep(6); free(hears, "sideways on " + path); picture("bottom-side-" + path[1:])
    if not REAL:  # its camera is at the left end now, so the page's middle is right of the screen's
        hole = [int(x) for x in re.findall(r"DisplayCutout{insets=Rect\((\d+), \d+ - (\d+), \d+\)", sh("dumpsys window displays | grep -i cutout"))[:1] for x in x] or [0, 0]
        n = see("Show the bar"); check("the pill's name is in the middle of the pill, sideways", n and hole[0] != hole[1] and abs(n[1] - (H + hole[0] - hole[1]) / 2) <= 2, (n, hole))
    turn(0)


def t_setfind():
    """H7: Settings finds its own settings, and Appearance shows what it changes."""
    def look(*words):
        tap("Search settings"); sh("input keyevent --longpress 123 67"); sh("input keycombination 113 29"); sh("input keyevent 67")
        sh("input text " + "%s".join(words)); time.sleep(.9)
        return [n[0] for n in names()]
    go("/two"); tap("Page menu"); see("Find in page"); scroll_to("Settings"); tap("Settings"); check("the sections stand in groups", see("Protection") and see("Search settings"))
    found = look("star"); check("what is called so comes first", "Stars" in found and found.index("Appearance") < (found + ["General"]).index("General"), found[:8])
    found = look("blur"); check("other words for a thing find it", "Glass" in found and "Stars" not in found, found[:8])
    found = look("delete", "cookies"); check("all words have to fit", any(n.startswith("Cookies and site data") for n in found) and not any(n.startswith("Glass") for n in found), found[:8])
    found = look("xyzzy"); check("nothing found is said", any(n.startswith("No setting has that") for n in found), found[:5])
    look("hint"); tap("Hint about the trail, on"); check("a setting can be changed right there", see("Hint about the trail, off")); tap("Hint about the trail, off")
    look("glass"); sh("input keyevent 4"); time.sleep(.5); tap("Glass"); tap("Full"); check("after a choice the search is still there", see("Glass, Full") and see("glass")); tap("Glass, Full"); tap("Light")
    tap("Appearance"); check("a result opens its section", see("Accent")); check("how it looks stands above", see("How it looks with these settings"))
    sh("input swipe %d %d %d %d 300" % (W / 2, H * .8, W / 2, H * .3)); time.sleep(.8); check("and stays there", see("How it looks with these settings") and not see("Accent", 0)); picture("settings-look")
    back(); back(); tap("Page menu"); see("Find in page"); scroll_to("Settings"); tap("Settings"); check("opened anew there is no search", see("General, Search engine") and see("Protection"))

def finger():
    """Where the simulated phone takes touches from; None where they can't be sent by hand."""
    found = "uid=0" in adb("shell", "id", out=True) and re.search(r"(/dev/input/event\d+)\s+name:\s+\"virtio_input_multi_touch_1\"", sh("getevent -pl"))
    return found[1] if found else None


def touches(to, steps):
    """Sends each step at once (one `sendevent` for each number takes 30 ms, too slow for taps), then waits as long as it says."""
    raw = [base64.b64encode(b"".join(struct.pack("<qqHHi", 0, 0, *e) for e in [*step, (0, 0, 0)])).decode() for step, _ in steps]
    at = "/data/local/tmp/touch"
    adb("shell", "; ".join(["echo %s | base64 -d > %s%d" % (r, at, n) for n, r in enumerate(raw)] + ["cat %s%d > %s" % (at, n, to) + ("; sleep %.3f" % wait if wait else "") for n, (_, wait) in enumerate(steps)] + ["rm -f %s*" % at]))


HAIR = itertools.count(int(time.time()), 7)


def quick(x, y, times):
    """Taps one after the other in a turned player. From the start of one to the start of the next it may take 300 ms, and `input` needs longer on an old Android."""
    to = finger()
    if not to: return sh("; sleep .1; ".join(["input tap %d %d" % (x, y)] * times))
    # Never twice the same spot: Linux does not repeat a number that is the same, and Android 11 has forgotten it once the screen turned.
    down = lambda: [(3, 47, 0), (3, 57, 80), (3, 53, int((W - y) / W * 32767) + next(HAIR) % 90), (3, 54, int(x / H * 32767) + next(HAIR) % 90), (3, 58, 500), (1, 330, 1)]
    touches(to, [step for _ in range(times) for step in ((down(), 0), ([(3, 57, -1), (1, 330, 0)], .02))])


def pinch(x, y, a, b):
    """Two fingers beside each other, from `a` to `b` points apart; upright only. False where it can't be simulated."""
    to = finger()
    if not to: return False
    steps = []
    for i in range(13):
        d = (a + (b - a) * i / 12) * D / 2; step = [(1, 330, 1)] if i == 0 else []
        for slot, at in ((0, x - d), (1, x + d)):
            step += [(3, 47, slot)] + ([(3, 57, 70 + slot), (3, 58, 500)] if i == 0 else []) + [(3, 53, int(at / W * 32767)), (3, 54, int(y / H * 32767))]
        steps.append((step, .02))
    touches(to, steps + [([(3, 47, 0), (3, 57, -1), (3, 47, 1), (3, 57, -1), (1, 330, 0)], .1)]); time.sleep(1)
    return True


class Ear:
    """Hears each thing the app writes on the screen the moment it does. Reading the screen waits until nothing moves, and a
    message that stays for three seconds while a page loads is gone by then. The screen can't be read meanwhile."""
    def __enter__(self):
        self.heard, self.run = [], subprocess.Popen(["adb", "shell", "-tt", "uiautomator events"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL, text=True, errors="replace")
        threading.Thread(target=lambda: [self.heard.append(l) for l in self.run.stdout], daemon=True).start()
        time.sleep(1.5)
        return self

    def hears(self, words, wait):
        end = time.time() + wait
        while time.time() < end:
            if any("PackageName: " + APP + ";" in l and words in l for l in list(self.heard)): return True
            time.sleep(.2)
        return False

    def __exit__(self, *_):
        self.run.terminate(); self.run.wait(); time.sleep(.7)


def press(x, y):
    sh("input swipe %d %d %d %d 900" % (x, y, x, y)); time.sleep(1)


def t_live():
    """What plays is shown in the pill and above the bar."""
    streams(); go("/inline"); time.sleep(1)
    check("nothing is shown before it plays", not see("Pause", 0) and not see("Play", 0))
    sh("input tap %d %d" % (W / 2, H * .13)); check("the page's video plays", heard("playing")); time.sleep(1.5); wake()
    n = [x[0] for x in names()]; check("the bar says what plays", "Page inline" in n and "Pause" in n and "Open the player" in n and "Download the video" in n, n); picture("live-bar")
    time.sleep(4.5); n = names(); w = [x[0] for x in n]; check("the pill does too", "Show the bar" in w and "Page inline" in w and "Pause" in w and "Download the video" in w, w); picture("live-pill")
    tap("Pause", 1); time.sleep(1.2); check("it stops there", see("Play", 2)); tap("Play", 1); time.sleep(1.2); check("... and goes on", see("Pause", 2))
    a = [x for x in names() if x[0] == "Show the bar"]; check("... and the pill stays one", a)
    tap("Download the video", 1); n = see("Download Page inline.mp4?", 6); check("it downloads the video", n); back(); time.sleep(.5)
    go("/inline"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .13)); heard("playing"); time.sleep(1); go("/two"); time.sleep(.5); wake(); n = [x[0] for x in names()]
    check("in another tab, what plays goes on being shown", "Page inline" in n and "Pause" in n, n); picture("live-other")
    wake(); tap("Pause", 1); time.sleep(1); check("... and can be stopped from there", see("Play", 2))
    go("/files"); time.sleep(.5); tap("slow file", 2); tap_exact("Download") if see("Download slow", 4) else None; time.sleep(.5); wake(); check("a download under way is shown", see("Show the download", 4)); picture("live-download"); time.sleep(4.5); picture("live-download-pill")
    check("... in the pill as well", see("Show the bar", 2) and see("Show the download", 1)); tap("Show the download", 1); check("... and a tap shows the downloads", see("Search downloads", 3) or see("Private folder", 3)); leave(); sh("rm -f /sdcard/Download/slow*")


PAGES["/tunes"] = "<title>Tunes</title><audio id=a src=/film.mp4 loop></audio><h1>Tunes</h1><script>const m=navigator.mediaSession,song=(n)=>{m.metadata=new MediaMetadata({title:'Song '+n,artist:'Nobody'})};let n=1;song(1);m.setActionHandler('nexttrack',()=>{song(++n);say('song='+n)});m.setActionHandler('previoustrack',()=>{song(--n);say('song='+n)});m.setActionHandler('seekto',(d)=>{a.currentTime=d.seekTime;say('at='+Math.round(d.seekTime))});onclick=()=>a.play().then(()=>say('tune'))</script>"
PAGES["/call"] = "<title>A call</title><h1>A call</h1><textarea id=t>kept</textarea><p>call</p><script>let used=0;onclick=()=>{if(used++)return;navigator.mediaDevices.getUserMedia({audio:true,video:location.search!='?voice'}).then(s=>{window.s=s;s.getTracks().forEach(t=>t.onended=()=>say('ended='+t.kind));say('live='+s.getTracks().length)},e=>say('no='+e.name))};say('native='+navigator.mediaDevices.getUserMedia.toString().includes('[native code]'))</script>"
PAGES["/stubborn"] = PAGES["/call"].replace("window.s=s;", "window.s=s;window.c=s.getTracks().map(t=>t.clone());")
PAGES["/essay"] = STYLE % ("#fff", "#222") + "<title>An essay</title><article><h2>An essay</h2>" + LONG * 2 + "</article>"
PAGES["/french"] = "<!doctype html><html lang=fr>" + STYLE % ("#fff", "#222") + "<title>Le ciel</title><article><h2>Le ciel</h2>" + "<p>Les étoiles brillent dans la nuit et le voyageur regarde le ciel en silence pendant que la ville dort encore sous la lune.</p>" * 40 + "</article>"


def t_deck():
    """What the pill can do: its card with every button, the camera and microphone, how far an article is read, and a page in another language."""
    words = lambda: [x[0] for x in names()]
    def hold(): see("Show the bar", 8); n = [x for x in names() if x[0] == "Show the bar"]; n and sh("input swipe %d %d %d %d 700" % (n[0][1:] * 2)); time.sleep(.9)
    sh("pm grant %s android.permission.CAMERA; pm grant %s android.permission.RECORD_AUDIO" % (APP, APP))
    sh("am force-stop " + APP); sh("run-as %s sed -i '/_deckhint/d' shared_prefs/settings.xml" % APP)
    go("/tunes"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5)); check("the page plays", heard("tune")); said.clear()
    see("Show the bar", 7); check("the first pill says how its card is opened", see("Hold this to see", 4) or "deckhint" in sh("run-as %s cat shared_prefs/settings.xml" % APP))  # it stands for three seconds, and reading the screen takes as long
    time.sleep(3.5)
    check("the pill has the song and the next one", "Song 1" in words() and "Next" in words(), words()); picture("deck-pill")
    tap("Next", 1); check("... which works from the pill", heard("song=2")); hold(); w = words(); picture("deck-music")
    check("held, it opens into its card", all(x in w for x in ("Previous", "Back 10 seconds", "Pause", "On 10 seconds", "Next", "Page menu", "Song 2")), w)
    said.clear(); tap("Previous", 1); check("the one before", heard("song=1")); check("... and the card stays, with its name", see("Song 1", 3) and see("Page menu", 1))
    said.clear(); tap("On 10 seconds", 1); a = heard("at="); check("10 seconds on", a and 9 <= int(a[3:]) <= 45, a); said.clear(); tap("Back 10 seconds", 1); b = heard("at="); check("... and back", b and int(b[3:]) < int(a[3:]), (a, b))
    tap("Pause", 1); time.sleep(1); check("it stops and goes on from the card", see("Play", 2) and tap("Play", 1) and see("Pause", 3)); tap("Pause", 1)
    tap("Page menu", 1); check("the page menu is one tap further", see("Reload", 3)); back(); time.sleep(.5)
    go("/essay"); time.sleep(2); sh("input swipe %d %d %d %d 200" % (W / 2, H * .7, W / 2, H * .2)); time.sleep(4.2); picture("deck-read-1"); hold(); w = [x for x in words() if x.startswith(("Reading", "About"))]; check("how far the article is read", len(w) == 2 and 1 < int(re.search(r"\d+", w[0])[0]) < 60, w); picture("deck-read"); back(); time.sleep(.4)
    for _ in range(14): sh("input swipe %d %d %d %d 60" % (W * .9, H * .7, W * .9, H * .15))
    time.sleep(1); hold(); w = [x for x in words() if x.startswith("Read")]; check("... and when it is at its end", w and "Read to the end" in w, w); back(); time.sleep(.4)
    go("/two"); time.sleep(5); hold(); w = words(); check("a page that is no article says nothing of it", not [x for x in w if x.startswith("Reading")] and "Page menu" in w, w); back(); time.sleep(.4)
    said.clear(); go("/call"); check("the page sees the engine's own function", heard("native=true"), said); sh("input tap %d %d" % (W / 2, H * .5)); see("Allow", 4) and tap("Allow", 1)
    check("a call has the camera and the microphone", heard("live=2"), said); check("... which is said at once", see("Camera and microphone in use", 4)); time.sleep(5); picture("deck-call"); check("... in the pill too, with Stop", see("Show the bar", 2) and see("Stop the camera and microphone", 1), words())
    hold(); picture("deck-call-card"); check("... and in its card", see("Camera and microphone in use", 2)); tap("Stop the camera", 1); check("Stop ends both, and the page hears of it", heard("ended=audio") and heard("ended=video"), said); time.sleep(2.5)
    check("... without loading the page again", "/call" not in hits[1:] and not see("Camera and microphone", 0), hits); back(); time.sleep(.5)
    said.clear(); go("/call?voice"); sh("input tap %d %d" % (W / 2, H * .5)); see("Allow", 4) and tap("Allow", 1); check("only the microphone", heard("live=1") and see("Microphone in use", 4), said); go("/two"); time.sleep(1); check("... is said in another tab as well", see("Microphone in use", 3)); picture("deck-call-other")
    wake(); tap("Open the trail", 2); time.sleep(1); check("... and while the trail is open", see("Microphone in use. Stop", 3), words()); picture("deck-call-trail"); back(); time.sleep(.8); wake(); tap("Stop the microphone", 2); check("... and can be stopped from there", heard("ended=audio"), said); time.sleep(2)
    said.clear(); go("/stubborn"); sh("input tap %d %d" % (W / 2, H * .5)); see("Allow", 4) and tap("Allow", 1); heard("live="); wake(); tap("Stop the camera", 3); check("a page that holds on: it is asked before loading it again", see("This page lets go", 5), words()); picture("deck-stubborn"); hits.clear(); tap_exact("Load it again"); time.sleep(2.5); check("... and that ends it", "/stubborn" in hits and not see("Camera and", 0), hits)
    go("/french"); n = see("Translate the page", 12); check("a page in another language: the pill offers to translate it", see("This page is in French", 1), words()); picture("deck-french"); hold(); check("... and its card", see("Translate the page", 2), words()); picture("deck-french-card"); back(); time.sleep(1.5); check("... which closes", not see("Reading, ", 0), words())
    for _ in range(3): sh("input swipe %d %d %d %d 100" % (W * .9, H * .7, W * .9, H * .1))
    time.sleep(1); check("... until it is read as it is", not see("This page is in French", 0), words())
    see("Show the bar", 7); n = re.search(r'<node [^>]*content-desc="Show the bar"[^>]*>', adb("exec-out", "uiautomator dump /dev/tty", out=True)); check("the pill can be held without touching it, by TalkBack and by a keyboard", n and 'long-clickable="true"' in n[0] and 'focusable="true"' in n[0], n and n[0][:60])
    leave()


def t_which():
    """On a page with a film, a banner and previews: the film is what is downloaded, and any of them when it is held."""
    if not streams(): return print("     left out: it needs ffmpeg on this computer")
    def play(): go("/site"); time.sleep(1.5); sh("input tap %d %d" % (W / 2, H * .13)); heard("film"); time.sleep(1.5)
    size = lambda: [int(x) for x in sh("ls -l /sdcard/Download/ | grep -i -e tiny -e 'Page site' -e 'Another' | awk '{print $5}'").split()]
    clean = lambda: sh("rm -f /sdcard/Download/tiny* '/sdcard/Download/'Page*  '/sdcard/Download/'Another*"); clean()
    play(); wake(); n = [x[0] for x in names()]; check("the page's film is the one that is shown, not a preview", "Page site" in n, n)
    tap("Page menu"); tap("Download the video", 3); see("360p", 8); n = [x[0] for x in names()]
    check("its sizes are offered, and no preview", any(x.startswith("360p") for x in n) and any(x.startswith("180p") for x in n) and not any("tiny" in x for x in n), n)
    check("... the others stand behind one more tap", tap("Other videos on this page", 2) and see("tiny.mp4", 5)); back(); time.sleep(.6)
    press(W / 2, H * .16); n = [x[0] for x in names()]; check("held, the film offers to be downloaded and to fill the screen", "Download this video" in n and "Full screen" in n, n); picture("held-film")
    tap("Download this video", 1); check("... and it is the film", see("360p", 8)); back(); time.sleep(.6)
    press(150 * D, H * .53); n = [x[0] for x in names()]; check("a banner can be held as well", "Download this video" in n, n)
    tap("Download this video", 1); see("Download ", 6); tap_exact("Download"); time.sleep(4); got = size(); check("... and is what is saved then", got == [len(FILES["/tiny.mp4"][0])], (got, len(FILES["/tiny.mp4"][0])))
    press(W / 2, H * .82); n = [x[0] for x in names()]; check("a preview in a link offers both", "Download this video" in n and "Another film 0" in n and any(x.startswith("Open in a new tab") for x in n), n); picture("held-preview")
    tap("Full screen", 1); time.sleep(2); still(); n = [x[0] for x in names()]; check("... and fills the screen", "Close the player" in n and "0:06" in n, n); back(); time.sleep(1.2)
    check("then the page is as it was", see("Page menu", 4)); leave(); clean()


def t_ask():
    go("/ask")
    sh("input tap %d %d" % (W / 2, H * .4))
    q = see("127.0.0.1 asks")
    check("a question says which site asks", q)
    tap("OK"); check("... and gets its answer", heard("confirm=true"))
    see("Name?"); tap("Cancel"); check("a text question can be refused", heard("prompt=null"))
    see("Hello there"); back(); check("Back closes a message", heard("alert"))


def answers(kind, url="", model=""):
    """Who answers questions, written into the settings of the app, which is stopped for it."""
    sh("am force-stop " + APP); xml = sh("run-as %s cat shared_prefs/settings.xml" % APP)
    new = re.sub(r'<string name="ai(Provider|Url|Model)">[^<]*</string>|<string name="ai(Provider|Url|Model)" ?/>', "", xml).replace("</map>", '<string name="aiProvider">%s</string><string name="aiUrl">%s</string><string name="aiModel">%s</string></map>' % (kind, url, model))
    f = os.path.join(TEMP, "s.xml"); open(f, "w").write(new); adb("push", f, "/data/local/tmp/s.xml"); sh("run-as %s cp /data/local/tmp/s.xml shared_prefs/settings.xml; rm /data/local/tmp/s.xml" % APP)


def t_ask_long():
    """"Ask" stays at every length, with a full list of suggestions, large letters and the phone on its side."""
    answers("local", BASE, "little")
    q = "what is the difference between a solar eclipse and a lunar eclipse and when will the next one be seen from northern europe"
    for i in range(4): PAGES["/eclipse%d" % i] = "<script>document.title='%s %d'</script><h1>eclipse</h1>" % (q, i); go("/eclipse%d" % i); time.sleep(1.2)
    def there(words, how, name):
        go("/two"); time.sleep(.8); tap("Address"); time.sleep(1); sh("input text '%s'" % words.replace(" ", "%s")); time.sleep(2); picture("ask-" + name)
        n = [x for x in names() if x[0].endswith(", Ask")]; check("Ask is there " + how, n and n[0][0].startswith(words[:40]), n and n[0][1:]); back(); time.sleep(.4); back(); time.sleep(.4)
    there("moon", "for one word", "short"); there(q, "for a long search with many suggestions", "long"); there(q + " " + " ".join([q] * 3), "for a very long one", "longest")
    try: sh("settings put system font_scale 1.5"); time.sleep(3); there(q, "with large letters", "large")
    finally: sh("settings put system font_scale 1.0"); time.sleep(2)
    go("/two"); time.sleep(1)
    try: turn(1); there(q, "sideways", "side")
    finally: turn(0)


def t_pick():
    go("/pick")
    sh("input tap %d %d" % (90 * D, 90 * D)); 
    if not see("three", 2):
        tap("one", 1)
    check("a list opens as a card", see("three"))
    tap("three"); check("... and the choice arrives", heard("select=three"))


def t_ads():
    # By another name: EasyList hides nothing on 127.0.0.1 itself.
    go("http://stars.localhost:%d/ads" % PORT); time.sleep(1)
    check("Google Analytics is stopped", heard("ga=") == "ga=stopped", said)
    check("DoubleClick is stopped", heard("dc=") == "dc=stopped")
    check("an ad's empty place is hidden", heard("box=") == "box=none", heard("box="))
    tap("Page menu")
    n = see("Shields on")
    time.sleep(.5)
    n = see("Shields on")
    check("the page menu counts them", n and re.search(r"on, [1-9]\d* blocked", n[0]), n)
    said.clear()
    tap("Shields on")
    check("switched off for this site, they load", heard("ga=", 9) == "ga=loaded", said)
    tap("Page menu"); see("Shields off"); said.clear(); tap("Shields off")
    check("... and on again they don't", heard("ga=", 9) == "ga=stopped", said)


def t_window():
    go("/window")
    q = see("127.0.0.1 wants to open a window", 3)
    check("a window nobody asked for is held back", q and not heard("uninvited shown", .2), q)
    tap("Block")
    said.clear()
    sh("input tap %d %d" % (W / 2, H * .5))
    check("a tap may open one", heard("child opener=true"), said)
    check("... which is a tab of its own", see("Open the trail, "))
    time.sleep(3)
    check("... and may close itself", any("window" in t[0] for t in names()))


def t_file():
    sh("rm -f /sdcard/Download/_test-file*")
    go("/file")
    tap("get the file")
    check("a download asks first, with a safe name", see("Download _test-file.bin?"))
    tap_exact("Download")
    check("... and says when it is there", see("_test-file.bin is in Downloads", 8))
    size = sh("stat -c %s /sdcard/Download/_test-file.bin").strip()
    check("... whole", size == "300000", size)
    sh("rm -f /sdcard/Download/_test-file*")
    tap("get it beside")
    check("a file link that opens a tab: asks", see("Download _test-file.bin?"))
    tap_exact("Download"); see("_test-file.bin is in Downloads", 8)
    size = sh("stat -c %s /sdcard/Download/_test-file.bin").strip()
    check("... is saved whole", size == "300000", size)
    check("... and leaves no empty tab", see("get it beside", 1))
    sh("rm -f /sdcard/Download/_test-file.bin")


def tap_exact(name):
    for n in names():
        if n[0] == name:
            sh("input tap %d %d" % n[1:])
            return True
    return False


def t_apps():
    go("/apps")
    check("a page can't open another app or a file by itself", heard("still here") and not see("Open another app?", 0))
    tap("call")
    check("a tapped telephone link asks", see("Open another app?"))
    tap("Stay here")


def t_powers():
    go("/powers")
    # Asked one after the other, and only the owner says yes.
    asked = []
    for _ in range(2):
        n = see("127.0.0.1 wants to", 6)
        asked += [n[0]] if n else []
        tap_exact("No"); time.sleep(1)
    check("place and microphone are asked for, one after the other", len(set(asked)) == 2, asked)
    check("no place", heard("place=") == "place=refused")
    check("no notifications", heard("notes=") in ("notes=denied", "notes=default"), heard("notes="))
    check("no microphone", heard("mic=") == "mic=refused")
    check("sites are told not to sell data", heard("gpc=") == "gpc=true", heard("gpc="))
    check("a page sees nothing of the extension", heard("port=") == "port=undefinedundefined", heard("port="))


def t_full():
    go("/full")
    sh("input tap %d %d" % (W / 2, H * .5))
    f = heard("full ")
    time.sleep(1)
    check("full screen has no bar", f and not any(n[0] in ("Page menu", "Show the bar") for n in names()), f)
    back()
    check("Back ends it", see("Page menu"))


def t_type():
    go("/type")
    sh("input tap %d %d" % (W / 2, 24 * D + (H - 24 * D) * .7 + 20 * D))
    check("the keyboard doesn't cover the field", (heard("field ") or "").startswith("field seen"), heard("field "))
    sh("input text hello")
    check("typing in a page", heard("typed=hello"), said[-1:])
    check("... with the bar out of the way", not any(n[0] == "Page menu" for n in names()))
    back(); time.sleep(1.5)
    # Android is asked, not the screen: on the Nord 5 reading the screen brings the keyboard back.
    open_ = lambda: "mInputShown=true" in sh("dumpsys input_method")
    check("Back closes the keyboard", not open_())
    if not REAL: check("... and then the bar is there", see("Page menu"))
    if open_():
        back(); time.sleep(1)


def t_tabs():
    go("/hold")
    sh("input swipe %d %d %d %d 800" % (W / 4, 190 * D, W / 4, 190 * D))
    check("holding a link opens its card", see("Open in a new tab"))
    tap("Open in a new tab"); time.sleep(1.5)
    wake(); sh("input swipe %d %d %d %d 250" % (W * .4, bar(), W * .4, H * .5)); time.sleep(.6)
    n = names()
    held = [t for t in n if t[0] in ("held link", "Page two")]
    check("swiping up on the bar opens the trail", any(t[0] == "Trail" for t in n) and any(t[0] == "New tab" for t in n))
    check("... with the new tab in it", held, held)
    back()
    time.sleep(.6)
    check("Back closes the trail", not any(t[0] == "Trail" for t in names()))
    wake(); sh("input swipe %d %d %d %d 120" % (W * .7, bar(), W * .2, bar()))
    check("swiping sideways: the next tab", see("Two", 6))
    back(); time.sleep(.8)
    check("Back from a first page: its parent", see("held link", 6))
    wake(); sh("input swipe %d %d %d %d 700" % (W * .4, bar(), W * .4, bar()))
    check("holding the bar: page menu", see("Find in page"))
    tap("Find in page"); time.sleep(1); sh("input text held")
    check("finding in the page", see("1 of 1"))
    back(); back() if see("Close find in page", 0) else None
    time.sleep(.5)


def t_move():
    go("/two"); go("/hold"); go("/tall")
    here = lambda: wake() and int(see("Page menu")[2])  # it stands above the page's own bar here
    side = lambda a, b, ms, y=0: (y or wake()) and sh("input swipe %d %d %d %d %d" % (W * a, y or bar(), W * b, y or bar(), ms))
    side(.5, .62, 400, here()); time.sleep(.8)
    check("a short push sideways stays on the page", see("foot", 1))
    hits.clear()
    # The bar stands higher on the first page, but keeps its place for the next swipe.
    y = here(); sh("input swipe %d %d %d %d 300; input swipe %d %d %d %d 300" % ((W * .3, y, W * .8, y) * 2)); time.sleep(1.5)
    check("two quick swipes: two tabs back", see("Two", 6), [n[0] for n in names()][:4])
    side(.8, .3, 160); time.sleep(1)
    check("... and one forward", see("held link", 6))
    hits.clear()
    sh("input swipe %d %d %d %d 400" % (W / 2, H * .3, W / 2, H * .75)); time.sleep(1.5)
    check("pulled down at its top, a page loads again", "/hold" in hits, hits)
    go("/tall")
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    hits.clear()
    sh("input swipe %d %d %d %d 300" % (W / 2, H * .5, W / 2, H * .55)); time.sleep(.8)
    check("... but not from further down", "/tall" not in hits, hits)
    sh("input swipe %d %d %d %d 250" % (W / 2, H * .6, W / 2, H * .25)); time.sleep(1)
    pill = see("Show the bar")
    if pill:
        sh("input swipe %d %d %d %d 250" % (pill[1], pill[2], pill[1], H * .5)); time.sleep(.8)
    check("the trail comes up from the pill too", pill and any(t[0] == "Trail" for t in names()))
    count = lambda n: next((int(re.findall(r"\d+", t[0])[0]) for t in n if t[0].startswith("Open the trail, ")), None)
    n = names()
    x = [t for t in n if t[0].startswith("Close ")]
    if x:
        sh("input tap %d %d" % x[0][1:]); time.sleep(1)
    after = count(names())
    check("a tab closed there leaves the trail", x and after == count(n) - 1, (count(n), after))
    back(); time.sleep(.5)


def t_closed():
    """Closing all tabs, bringing them back, and forgetting closed ones."""
    listed = lambda: sum(t[0].startswith("Forget ") for t in names())
    many = lambda: int((re.findall(r"\d+", (see("Open the trail, ") or ["0"])[0]) or [0])[0])
    go("/two"); trail_open(); scroll_to("Close all "); tap("Close all ", 1); time.sleep(5)
    trail_open(); tap("Clear the closed tabs", 2); time.sleep(.6); check("closed tabs are forgotten together", listed() == 0); back(); time.sleep(.5)
    for p in ("/two", "/tall", "/hold"): go(p)
    trail_open(); tap("Close all "); u = tap("Undo"); time.sleep(1.2); check("closing all tabs can be undone", u and many() >= 3, many())
    trail_open(); tap("Close all "); time.sleep(5); check("all tabs are closed at once", many() == 1, many())
    trail_open(); k = listed(); tap("Forget "); time.sleep(1)
    check("one closed tab can be forgotten", k >= 3 and listed() == k - 1, (k, listed()))
    back(); time.sleep(.5)


def scroll_to(name, most=6):
    for _ in range(most):
        n = see(name, 0)
        if n and n[2] < H - 90 * D:
            return n
        sh("input swipe %d %d %d %d 300" % (W / 2, H * .75, W / 2, H * .4)); time.sleep(.5)
    return see(name, 0)


def open_page(*way):
    """Settings > … from wherever the app is."""
    go("/two"); tap("Page menu"); see("Find in page"); scroll_to("Settings"); tap("Settings"); time.sleep(.5)
    for w in way:
        scroll_to(w); tap(w); time.sleep(.6)


def leave():
    for _ in range(4):
        n = names()
        if any(t[0] in ("Page menu", "Show the bar") for t in n):
            return
        back(); time.sleep(.6)


def trail_open():
    wake(); sh("input swipe %d %d %d %d 250" % (W * .4, bar(), W * .4, H * .5)); time.sleep(.7)


def t_from_trail():
    """A page of the app opened from the trail: the trail goes."""
    go("/two"); trail_open(); check("the trail is up", see("New tab", 3)); picture("from-trail-0"); tap("Settings"); time.sleep(.15); picture("from-trail-1"); time.sleep(1); picture("from-trail-2")
    check("Settings is there", see("Appearance", 5)); back(); time.sleep(1); picture("from-trail-3")
    check("the trail is not there any more behind it", not any(n[0] in ("Trail", "New tab") for n in names()), [n[0] for n in names()][:8]); leave()


def hold(x, y):
    sh("input motionevent DOWN %d %d" % (x, y)); time.sleep(1.2); sh("input motionevent UP %d %d" % (x, y)); time.sleep(.8)


def home():
    """The home screen, turned to the page with our widget if there is one: Home can lead to the first page."""
    sh("input keyevent HOME"); time.sleep(2.5)
    if not see("New private tab", 1):
        sh("input swipe %d %d %d %d 200" % (W * .9, H * .55, W * .1, H * .55)); time.sleep(1.5)


def bare():
    """The simulated phone's home screen as it came, without a widget of ours."""
    if not REAL:
        sh("pm clear com.google.android.apps.nexuslauncher"); sh("input keyevent HOME"); time.sleep(4)


def small():
    """The widget on the screen, held, and its lower edge pushed up."""
    n = see("New private tab"); x, y = W // 2, n[2]
    hold(x, y); edge = y + int(D * 36); picture("widget-held")
    sh("input swipe %d %d %d %d 900" % (x, edge, x, H * .06)); time.sleep(1); sh("input tap %d %d" % (x, H * .6)); time.sleep(1.5); picture("widget-small")
    check("made small, only the bar is left", see("Ask or enter", 3) and not any(t[0] == "Page two" for t in names()), [t[0] for t in names()][:12]); bare()


def t_widget():
    """On the home screen: put there from the settings, tapped, and what it shows."""
    bare()
    adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT); go("/two"); go("/tall"); open_page("Appearance"); scroll_to("Put the widget there"); tap("Put the widget there"); time.sleep(2); picture("widget-ask")
    yes = next((n for n in names()[::-1] if n[0].lower().startswith("add to home") or n[0].lower().startswith("add auto")), None)
    check("the home screen asks", yes, [n[0] for n in names()][:12])
    if yes:
        sh("input tap %d %d" % yes[1:]); time.sleep(2)
    leave(); home(); picture("widget-home")
    check("the widget is there with the open tabs", see("Page two", 5) and see("Ask or enter", 2), [n[0] for n in names()][:20])
    check("... and ways to the app's pages", all(see(x, 1) for x in ("Bookmarks", "History", "Downloads", "Ask")))
    tap("History"); time.sleep(2); check("... which open them", see("Search history", 4) or see("Today", 2), [n[0] for n in names()][:12]); leave(); home()
    tap("Page two"); time.sleep(2); check("a tab tapped there opens", see("Two", 5)); home()
    tap("Ask or enter"); time.sleep(2.5); picture("widget-typing"); check("the bar tapped: a new tab, ready to type", "mInputShown=true" in sh("dumpsys input_method | grep mInputShown") and see("Go", 3), [n[0] for n in names()][:12])
    back(); time.sleep(.5); back(); time.sleep(.5); home()
    tap("New private tab"); time.sleep(2.5); check("the moon: a private tab", see("Private voyage", 4) or "Private" in str(names()), [n[0] for n in names()][:12])
    back(); time.sleep(.5); home(); check("... which the widget does not show", not any("rivate tab" in n[0] and n[0] != "New private tab" for n in names()) and see("Page two", 3), [n[0] for n in names()][:20])
    sh("am kill " + APP); time.sleep(1); check("still there when the app is not running", not sh("pidof " + APP).strip() and see("Page two", 3)); tap("Ask or enter"); time.sleep(5); check("... and it starts the app ready to type", "mInputShown=true" in sh("dumpsys input_method | grep mInputShown")); back(); time.sleep(.5); back()
    go("/tunes"); time.sleep(1.5); sh("input tap %d %d" % (W / 2, H * .5)); heard("tune"); time.sleep(1); home(); time.sleep(1)
    check("what plays is on it while the app is away", see("Song 1", 5), [n[0] for n in names()][:20]); picture("widget-plays")
    said.clear(); tap("Next", 2); check("... with the next one", heard("song=2") and see("Song 2", 4)); tap("Pause", 2); check("... and stops from there", see("Play", 4))
    leave() if APP in sh("dumpsys window | grep mCurrentFocus") else go("/two"); time.sleep(1)
    open_page("Appearance"); scroll_to("Glass"); tap("Glass"); tap("Off"); time.sleep(.5); leave(); home(); picture("widget-plain"); check("without glass it is solid", see("Page two", 3))
    open_page("Appearance"); scroll_to("Glass"); tap("Glass"); tap("Light"); time.sleep(.5); leave()
    open_page("Appearance"); scroll_to("Theme"); tap("Theme"); tap("Ember"); time.sleep(1); leave(); home(); picture("widget-theme")
    check("it wears the theme", colour("widget-theme", 0xFF8A3D) > 200, colour("widget-theme", 0xFF8A3D))
    open_page("Appearance"); scroll_to("Theme"); tap("Theme"); tap("Default"); time.sleep(1); leave(); home()
    small()


def t_passkey():
    """A site asks for a passkey. No store of our own: Android answers."""
    PAGES["/passkey"] = """<h1>Passkey</h1><button id=make style="font-size:30px">Make one</button><br><br><button id=use style="font-size:30px">Use one</button><p id=out>nothing yet<script>
      const out = t => { document.getElementById('out').textContent = t; say(t) }, pk = window.PublicKeyCredential, end = p => p.then(c => out('done ' + c.type + ' ' + c.authenticatorAttachment), e => out('no ' + e.name + ': ' + e.message));
      (async () => say('has ' + !!pk + ' lock ' + (pk && await pk.isUserVerifyingPlatformAuthenticatorAvailable()) + ' quiet ' + (pk && await pk.isConditionalMediationAvailable())))();
      make.onclick = () => end(navigator.credentials.create({publicKey: {challenge: new Uint8Array(32), rp: {name: 'Probe', id: 'localhost'}, user: {id: new Uint8Array([1,2,3]), name: 'someone', displayName: 'Someone'}, pubKeyCredParams: [{type: 'public-key', alg: -7}, {type: 'public-key', alg: -257}], authenticatorSelection: {residentKey: 'required', userVerification: 'required'}, timeout: 60000}}));
      use.onclick = () => end(navigator.credentials.get({publicKey: {challenge: new Uint8Array(32), rpId: 'localhost', userVerification: 'required', timeout: 60000}}));
    </script>"""
    sh("locksettings set-pin 1111")
    try:
        for b in ("Make one", "Use one"):
            go("http://localhost:%d/passkey" % PORT); time.sleep(3); said.clear(); adb("logcat", "-c"); tap(b); time.sleep(6); picture("passkey-" + b[:3].lower().strip())
            log = adb("logcat", "-d", out=True)
            check(b + ": Android passes it on to where passkeys are kept", re.search(r"CredentialManager: Provider session created|START .*fido\.fido2\.ui", log), said)
            if not said:  # the engine says nothing to the site when Google refuses a sign-in (docs/PASSKEYS.md)
                back(); time.sleep(1)
    finally:
        sh("locksettings clear --old 1111")


def t_pages():
    go("/two"); tap("Page menu"); see("Find in page"); scroll_to("Settings"); tap("Settings"); see("Appearance")
    for page, sign in (("General", "Search engine"), ("Appearance", "Accent"), ("Shields", "Filter lists"), ("Privacy", "Only encrypted"), ("Sites", "Sites have to ask"), ("Passwords", "Passwords"), ("Your devices", "On your computer, open"),
                       ("Downloads", "Check for known"), ("AI and Odysseus", "Who answers"), ("Extensions", "From Mozilla"), ("Backup", "Save a backup"), ("About", "Look for a new")):
        scroll_to(page); tap(page); check("Settings > %s" % page, see(sign, 5)); back(); time.sleep(.4)
    leave()
    # From the trail the page has to lie on top of it, or a tap would go to the trail.
    trail_open(); tap("Settings"); time.sleep(.6); tap("Appearance"); check("Settings opened from the trail can be used", see("Accent", 5)); back(); time.sleep(.4); back(); time.sleep(.4)
    check("and Back leads to the page, not to the trail", see("Two", 3) and not any(n[0] == "New tab" for n in names())); leave()


def t_spaces():
    go("/two"); trail_open()
    tap("Space Work"); time.sleep(1)
    n = names()
    check("another space has tabs of its own", any(t[0].startswith("New tab") for t in n) and not any(t[0].startswith("Two") or t[0].startswith("Page two") for t in n), [t[0] for t in n][:12])
    tap("Space Home"); time.sleep(1)
    check("... and back", see("Page two"))
    tap("Private tabs"); time.sleep(1.2); back(); time.sleep(.6)
    check("private tabs look different", see("Private voyage"))
    go("/hold"); time.sleep(.5)
    trail_open()
    check("a link from outside never opens among them", see("Private tabs") and not see("Private tabs, open now", 0) and see("Page hold", 1))
    back(); time.sleep(.5)
    open_page(); back(); time.sleep(.5)
    tap("Page menu"); tap("History"); time.sleep(.8)
    check("pages that were visited are in the history", see("Page two"))
    leave()


def t_pin():
    """A pinned tab (G5, G6): a star of its own above the trail, at its own place."""
    def inside(): n = names(); return n[next((i for i, t in enumerate(n) if t[0] == "Trail"), 0):] # not the page behind it
    def at(start): return next((t for t in inside() if t[0].startswith(start)), None)
    def hold_on(start): n = at(start); sh("input swipe %d %d %d %d 800" % (n[1], n[2], n[1], n[2])); time.sleep(.7)
    go("/two"); trail_open(); scroll_to("Close all ") and tap("Close all ", 1); time.sleep(5); go("/tall")  # one other tab only: those of earlier tests with the same name push its star out of sight
    go("/two"); trail_open(); hold_on("Page two"); tap("Pin"); time.sleep(.8)
    n = at("Page two")
    check("a pinned tab is a star of its own", n and "pinned, open" in n[0], [t[0] for t in names()][:8])
    picture("stars")
    a, b = at("Page two"), at("New tab")
    check("... above the trail", a and b and a[2] < b[2], (a, b))
    hold_on("Page two"); tap("Close, keep it pinned"); time.sleep(1)
    check("it stays when it is closed, asleep", "asleep" in (at("Page two") or ("",))[0], [t[0] for t in names()][:8])
    # Held and pulled, to the far right of its row.
    x, y = at("Page two")[1:]; w = W
    sh("input motionevent DOWN %d %d" % (x, y)); time.sleep(.7)
    for s in range(1, 6): sh("input motionevent MOVE %d %d" % (x + (w - 90 - x) * s / 5, y))
    sh("input motionevent UP %d %d" % (w - 90, y)); time.sleep(1)
    n = at("Page two"); check("held and pulled it stands elsewhere", n and n[1] > w * .8 and abs(n[2] - y) < 40, (n, x, y))
    time.sleep(1.2); sh("am force-stop " + APP); sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(3); trail_open()
    m = at("Page two"); check("... also after a new start", m and abs(m[1] - n[1]) < 6 and "asleep" in m[0], (m, n))
    tap("Page two"); time.sleep(2); trail_open(); hold_on("Page two"); tap("Duplicate"); time.sleep(2); trail_open(); picture("stars-line")
    check("a tab opened from it stands in the trail", see("Close Page two"), [t[0] for t in names()][:8])
    tap("Close Page two"); time.sleep(1); hold_on("Page two"); tap("Unpin"); time.sleep(.8)
    check("unpinned it is back in the trail", see("Close Page two") and not any("pinned" in t[0] for t in names()), [t[0] for t in names()][:8])
    tap("Close Page two"); time.sleep(.8); back(); time.sleep(.5)


def t_marks():
    go("/two"); tap("Page menu"); tap("Add to bookmarks"); time.sleep(.8)
    tap("Page menu"); tap("Bookmarks"); time.sleep(.8)
    n = see("Page two")
    check("a bookmark is kept", n)
    sh("input swipe %d %d %d %d 800" % (n[1], n[2], n[1], n[2])); time.sleep(.5)
    tap("Delete"); time.sleep(.6)
    check("... and deleted, with a way back", see("Undo") and not see("Page two, 127", 0))
    leave()


def t_down():
    sh("rm -f /sdcard/Download/big* /sdcard/Download/slow* /sdcard/Download/bad* /sdcard/Download/p.*")
    go("/files")
    parts.clear()
    tap("large file"); tap_exact("Download") if see("Download big.bin?") else None
    check("a large file is saved", see("big.bin is in Downloads", 15))
    check("... over several connections", len(parts) >= 3, parts)
    check("... and is the same", sh("sha256sum /sdcard/Download/big.bin").split(" ")[0] == hashlib.sha256(BIG).hexdigest())
    tap("bad file"); tap_exact("Download") if see("Download bad.docx?") else None
    n = see("This is a Windows program", 12)
    check("a program in disguise is called one", n, n and n[0])
    tap("Delete"); time.sleep(1.5)
    check("... and can be deleted", "bad.docx" not in sh("ls /sdcard/Download"))
    tap("a picture"); tap_exact("Download") if see("Download p.webp?") else None
    check("a WebP picture is saved as JPG", see("p.jpg is in Downloads", 10) and sh("head -c 3 /sdcard/Download/p.jpg | od -An -tx1").split() == ["ff", "d8", "ff"], sh("ls /sdcard/Download"))
    leave()


def t_pause():
    sh("rm -f /sdcard/Download/slow*")
    go("/files"); tap("a chart"); time.sleep(3)
    check("a PDF sent as a download opens in the viewer", see("Orion chart", 8), [n[0] for n in names()][-4:])
    go("/files"); parts.clear()
    tap("slow file"); tap_exact("Download") if see("Download slow.bin?") else None
    time.sleep(1); tap("Page menu"); tap("Downloads"); time.sleep(.5)
    tap("Pause slow.bin"); time.sleep(1.5)
    n = see("slow.bin, Paused at")
    check("a download can be paused", n, n and n[0])
    paused = lambda: sum(t[0].startswith("slow.bin, Paused at") for t in names()); stood = paused()  # an earlier run may have left one
    before = len(parts)
    tap("Go on with slow.bin")
    done = any(paused() < stood or time.sleep(.3) for _ in range(6))  # the line changes when the server has answered
    want = hashlib.sha256(FILES["/slow.bin"][0]).hexdigest()
    end = time.time() + 45
    while time.time() < end and sh("sha256sum /sdcard/Download/slow.bin").split(" ")[0] != want:
        time.sleep(1)
    check("... and goes on where it was", done and len(parts) > before and parts[before][0] > 0, parts[before:])
    check("... to the same file", sh("sha256sum /sdcard/Download/slow.bin").split(" ")[0] == want)
    leave()
    sh("rm -f /sdcard/Download/big* /sdcard/Download/slow* /sdcard/Download/bad* /sdcard/Download/p.*")


def edit(link, name):
    """Downloads a file of the test site and opens it from the list with Edit."""
    go("/files"); tap(link); tap_exact("Download") if see("Download " + name) else None
    see(name + " is in Downloads", 6); time.sleep(1.5)
    tap("Page menu"); tap("Downloads")
    return tap(name)


def film_state():
    """What Android knows about our player: going (3) or not (2), where it is and how fast."""
    t = sh("dumpsys media_session")
    i = t.find("Constellations " + APP)
    m = re.search(r"state=PlaybackState \{state=\w*\(?(\d+)\)?, position=(\d+).*?speed=([\d.]+)", t[i:] if i >= 0 else "", re.S)
    return (int(m[1]), int(m[2]), float(m[3])) if m else (0, 0, 0.0)


def still():
    """Stops what plays, which keeps the player's buttons there to be looked at."""
    sh("input keyevent KEYCODE_MEDIA_PAUSE"); return see("Close the player", 6)


def more(name, wait=3):
    """A button of the player, wherever it has room."""
    return tap(name, 1) or tap("More for the player", 2) and tap(name, wait)


def t_views():
    """Files as a list or side by side, larger and smaller, and a look into one that is held."""
    sh("rm -f /sdcard/Download/film* /sdcard/Download/p.*")
    for link, name in (("a film", "film.mp4"), ("a picture", "p.webp")):
        go("/files"); tap(link); tap_exact("Download") if see("Download " + name) else None
        see(name.replace("webp", "jpg") + " is in Downloads", 10)
    tap("Page menu"); tap("Downloads"); time.sleep(1.5); tap("Videos, "); time.sleep(1.5); a = see("film.mp4, ", 3); picture("views-list")
    check("films are a list at first", a)
    tap("Side by side"); time.sleep(1); n = names(); check("... and stand side by side when wanted", any(x[0] == "film.mp4" and x[1] < W / 2 for x in n) and not any(x[0].startswith("film.mp4, ") for x in n), [x[0] for x in n]); picture("views-grid")
    tap("Larger pictures"); time.sleep(.6); tap("Larger pictures"); time.sleep(1); b = [x for x in names() if x[0] == "film.mp4"]; check("larger: one below the other", b and abs(b[0][1] - W / 2) < 9 * D, b); picture("views-large")
    check("... with what is known about it", any("127.0.0.1" in x[0] for x in names()))
    tap("Smaller pictures"); time.sleep(.6); tap("Smaller pictures"); time.sleep(.6); tap("Smaller pictures"); time.sleep(1); b = [x for x in names() if x[0] == "film.mp4"]; check("smaller: four beside each other", b and b[0][1] < W / 4, b)
    back(); time.sleep(.8); tap("Videos, "); time.sleep(1); b = [x for x in names() if x[0] == "film.mp4"]; check("it is kept", b and b[0][1] < W / 4, b)
    press(*b[0][1:]) if b else None; time.sleep(1); n = [x[0] for x in names()]
    check("a film that is held shows a preview", any(x.startswith("Preview of film.mp4") for x in n) and "Play" in n, n); one = still_picture(); time.sleep(1.2); check("... which moves", one != still_picture()); picture("views-held")
    check("... without a sound of ours", film_state()[0] != 3, film_state())
    p = see("Preview of film.mp4", 2); sh("input swipe %d %d %d %d 600" % (W * .3, p[2], W * .8, p[2])) if p else None; time.sleep(.5); check("a finger across it stays in it", see("Preview of film.mp4", 2))
    tap("Preview of film.mp4", 1); time.sleep(3); check("a tap opens the film", film_state()[0] == 3, film_state()); back(); time.sleep(1.5)
    back(); time.sleep(.6); tap("Pictures, "); time.sleep(1); b = see("p.jpg", 3); press(*b[1:]) if b else None; check("a picture that is held is shown large", see("Preview of p.jpg", 3)); picture("views-picture"); back(); time.sleep(.6)
    back(); time.sleep(.6); tap("Videos, "); time.sleep(1)
    at = lambda: next((x[1] for x in names() if x[0] == "film.mp4"), 0)
    a = at()
    if pinch(W / 2, H * .5, 90, 260):
        b = at(); check("two fingers drawn apart: larger", b > a + 5 * D, (a, b))
        pinch(W / 2, H * .5, 260, 60); c = at(); check("... and together: smaller", 0 < c < b - 5 * D, (b, c))
    for _ in range(3): tap("Smaller pictures"); time.sleep(.5)
    tap("Larger pictures"); time.sleep(.5); tap("As a list"); time.sleep(1); check("back to a list", see("film.mp4, ", 3)); leave(); sh("rm -f /sdcard/Download/film* /sdcard/Download/p.*")


def still_picture():
    """The colours in the middle of the preview, as one number."""
    p = see("Preview of film.mp4", 2); raw = adb("exec-out", "screencap", out="raw"); w = int.from_bytes(raw[:4], "little"); start = len(raw) - w * int.from_bytes(raw[4:8], "little") * 4
    return hash(b"".join(raw[start + (y * w + int(W * .2)) * 4:start + (y * w + int(W * .8)) * 4] for y in range(p[2] - int(40 * D), p[2] + int(40 * D), 9))) if p else 0


def t_player():
    """A film and a sound from Downloads."""
    sh("rm -f /sdcard/Download/film* /sdcard/Download/tone*")
    for link, name in (("a film", "film.mp4"), ("a sound", "tone.mp3")):
        go("/files"); tap(link); tap_exact("Download") if see("Download " + name) else None
        check("%s is saved" % name, see(name + " is in Downloads", 10))
    tap("Page menu"); tap("Downloads"); time.sleep(1.5)
    n = [t[0] for t in names()]
    check("Downloads shows the kinds", any(x.startswith("Videos, 1 file") for x in n) and any(x.startswith("Music, 1 file") for x in n), n[:8])
    tap("Videos, "); time.sleep(1.5)
    check("a film shows how long it is", see("1:00", 5))
    tap("film.mp4, "); time.sleep(3)
    s = film_state()
    check("a film plays in our own player", s[0] == 3 and s[2] == 1, s)
    size = sh("wm size"); wide = re.search(r"SurfaceOrientation: (\d)|mCurrentRotation=ROTATION_(\d+)", sh("dumpsys window displays"))
    check("... lying across the screen", wide and (wide[2] or wide[1]) in ("90", "270", "1", "3"), wide and wide[0])
    # Turned, the screen is as wide as it was high.
    a = film_state()[1]
    quick(H * .85, W * .5, 2); time.sleep(1.2)
    b = film_state()[1]
    check("two taps at the right: ten seconds on", 9000 < b - a < 16000, (a, b))
    # The buttons come with a tap and go by themselves: the big one is in the middle.
    time.sleep(3.2); sh("input tap %d %d; sleep .8; input tap %d %d" % (H * .3, W * .25, H / 2, W / 2)); time.sleep(.9); s = film_state()
    check("Pause", s[0] == 2, s)
    sh("input swipe %d %d %d %d 500" % (H * .3, W * .5, H * .6, W * .5)); time.sleep(1.5)
    c = film_state()[1]
    check("a swipe sideways goes through the film", 10000 < c - s[1] < 30000, (s[1], c))
    tap("1×", 2); tap("1.5×", 3); time.sleep(.5); tap("Play", 3); time.sleep(1.5)
    check("faster", film_state()[0] == 3 and film_state()[2] == 1.5, film_state())
    # Held, twice as fast, and as before when the finger is gone.
    p = subprocess.Popen(["adb", "shell", "input swipe %d %d %d %d 2600" % ((H * .5, W * .3) * 2)]); time.sleep(1.8); fast = film_state()[2]; p.wait(); time.sleep(.8); check("held: twice as fast", fast == 2.0 and film_state()[2] == 1.5, (fast, film_state()))
    still(); a = film_state()[1]; time.sleep(3.5 if not see("Close the player", 0) else 0)
    sh("input tap %d %d" % (H * .3, W * .25)) if see("Close the player", 0) else None; time.sleep(.6)
    a = film_state()[1]; quick(H * .15, W * .5, 3); time.sleep(1); b = film_state()[1]; check("three taps at the left: twenty seconds back", 17000 < a - b < 23000 or b == 0 and a < 21000, (a, b))
    still(); check("the picture can fill the screen", tap("Fill the screen", 3) and see("Show the whole picture", 3)); picture("player-fill"); tap("Show the whole picture", 2)
    time.sleep(1)
    if pinch(W / 2, H / 2, 90, 260):
        still(); check("two fingers drawn apart: it fills the screen", see("Show the whole picture", 3))
        pinch(W / 2, H / 2, 260, 60); still(); check("... and together: the whole picture", see("Fill the screen", 3))
    check("it can go on again and again", more("Repeat") and tap("This one", 3)); check("a picture of it can be saved", more("Save this picture") and see("film 0.", 8), [x[0] for x in names()][:9])
    sh("input keyevent KEYCODE_MEDIA_PLAY"); time.sleep(.8)
    sh("input keyevent KEYCODE_MEDIA_PAUSE"); time.sleep(.8)
    check("a button on headphones stops it", film_state()[0] == 2, film_state())
    back(); time.sleep(1.5)
    check("Back returns to Downloads", see("film.mp4, ", 5) and film_state()[0] == 0, film_state())
    upright = sh("dumpsys window displays | grep -o mCurrentRotation=ROTATION_[0-9]*")
    check("... and the phone stands upright again", upright.strip().endswith("_0"), upright)
    tap("film.mp4, "); time.sleep(3)
    check("it goes on where it was", film_state()[1] > 20000, film_state())
    sh("input keyevent HOME"); time.sleep(2)
    check("leaving: a small window", "pinned" in sh("dumpsys activity activities").lower() and film_state()[0] == 3, film_state())
    sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(1.5)
    back(); time.sleep(1.2); back(); time.sleep(.6)
    tap("Music, "); time.sleep(1); tap("tone.mp3, "); time.sleep(2.5)
    check("a sound plays", film_state()[0] == 3, film_state())
    sh("input keyevent HOME"); time.sleep(3)
    s = film_state()
    check("... and goes on when the app is left", s[0] == 3 and "Sound" in sh("dumpsys activity services " + APP), s)
    sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(1)
    back(); time.sleep(.6); leave()
    sh("rm -f /sdcard/Download/film* /sdcard/Download/tone*")


def t_nap():
    """The player stops by itself. Fifteen minutes are the shortest: with NAP=1 they are waited for."""
    if os.environ.get("NAP"):  # the sound must be longer than the wait
        long = os.path.join(TEMP, "long.mp3")
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=220:duration=1020", "-b:a", "32k", long], check=True)
        FILES["/tone.mp3"] = (open(long, "rb").read(),) + tuple(FILES["/tone.mp3"][1:])
    sh("rm -f /sdcard/Download/tone*"); go("/files"); tap("a sound"); tap_exact("Download") if see("Download tone.mp3") else None
    see("tone.mp3 is in Downloads", 10); tap("Page menu"); tap("Downloads"); time.sleep(1.5); tap("Music, "); time.sleep(1); tap("tone.mp3, "); time.sleep(2)
    still(); check("the player offers to stop after a time", more("Stop after a time")); picture("nap")
    n = [t[0] for t in names()]
    check("... from 15 minutes to 2 hours, off at first", "15 minutes" in n and "2 hours" in n and any(x.startswith("Off") for x in n), n[:12])
    tap("15 minutes"); time.sleep(1); picture("nap-on"); more("Stop after a time")
    check("... and says how long is left", see("Off (15 min left)", 4), [t[0] for t in names()][:12])
    if os.environ.get("NAP"):
        back(); tap("Play", 3); start = time.time()
        while time.time() - start < 1000 and film_state()[0] == 3: time.sleep(10)
        check("it stops after 15 minutes", 860 < time.time() - start < 930, (time.time() - start, film_state()))
    else: tap("Off (")
    back(); time.sleep(1); leave(); sh("rm -f /sdcard/Download/tone*")


def t_copied():
    """An address that was just copied opens with one tap; other words are not offered."""
    offer = "Open the address you copied"
    go("/copy"); sh("input tap %d %d" % (W / 2, H * .25)); check("the page copied its address", heard("copied"))
    time.sleep(1); go("/two"); tap("Address", 5); ok = see(offer, 5); picture("copied")
    check("a copied address is offered", ok); said.clear(); hits.clear()
    tap(offer, 1); time.sleep(3)
    n = [x[0] for x in names()]; check("... and opens", any(x.startswith("Example") for x in n), n[:8])
    go("/two"); tap("Address", 5); time.sleep(1.5)
    check("... once", not any(x[0] == offer for x in names())); back(); time.sleep(.5); back()
    go("/copy?words"); sh("input tap %d %d" % (W / 2, H * .25)); heard("copied"); time.sleep(1); go("/two"); tap("Address", 5); time.sleep(1.5)
    check("copied words are not", not any(x[0] == offer for x in names())); back(); time.sleep(.5); back()


def t_film():
    """The video of a page in our player."""
    go("/film"); time.sleep(1.5)
    sh("input tap %d %d" % (W / 2, H * .5)); check("the page's video plays", heard("playing"))
    time.sleep(2)
    still(); n = [t[0] for t in names()]
    check("filling the screen, it has our buttons", "Close the player" in n and "On 10 seconds" in n, n[:12])
    a = heard("at=") and float(said[-1].split()[0][3:])
    tap("On 10 seconds", 3) or (sh("input tap %d %d" % (W / 2, H / 2)), tap("On 10 seconds", 3)); time.sleep(1.2)
    b = float([s for s in said if s.startswith("at=")][-1].split()[0][3:])
    check("ten seconds on, in the page too", 8 < b - a < 20, (a, b))
    sh("input keyevent KEYCODE_MEDIA_PLAY"); time.sleep(1); s = film_state(); check("Android knows it plays", s[0] == 3, s)
    back(); time.sleep(1.5)
    x = [s for s in said if s.startswith("at=")][-1]
    check("Back ends it and stops the video", see("Page menu", 4) and "paused" in x, x)
    check("the page's video is as it was before", x.endswith("style=width:60% null"), x)
    # The same from the menu, for a video that is small in its page, inside another page.
    go("/framed"); time.sleep(1.5); sh("input tap %d %d" % (W / 2, H * .12)); time.sleep(1.5)
    tap("Page menu"); check("the menu offers the player", tap("Play in the player", 3)); time.sleep(1.5); still()
    check("a video inside another page fills the screen", see("Close the player", 4) and any(s.startswith("in=") and float(s[3:].split("x")[0]) > W / D * .9 for s in said[-6:]), said[-3:])
    back(); time.sleep(1); leave()


def t_over():
    """Downloads opened straight from the player: the page gets every finger, the player none, and it is there again afterwards."""
    clean = lambda: sh("rm -f /sdcard/Download/film* /sdcard/Download/Page*"); clean()
    list_ = lambda: [x[0] for x in names()]
    def play():
        go("/film"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5)); heard("playing"); time.sleep(1.5)
    def show():
        """From the player to Downloads, by its message about a file that is still coming."""
        still(); HELD["/film.mp4"] = 15; tap("Download the video", 3); see("Download Page film.mp4?", 6); tap_exact("Download")
        ok = tap_exact("Show"); HELD.clear(); return ok
    play(); check("the message in the player leads to Downloads", show()); sh("input tap %d %d" % (W / 2, H * .55)); time.sleep(1.2); picture("over-downloads")
    now = list_(); check("Downloads is in front, and nothing of the player", "Downloads" in now and "Back" in now and "Close the player" not in now and "Play" not in now, now[:9])
    check("... nor did it hear a finger", film_state()[0] == 2, film_state())
    # Every button there is, each with what it does.
    sh("locksettings set-pin 1111")
    def scrolled(name):
        for _ in range(4):
            if see(name, 1): return True
            sh("input swipe %d %d %d %d 300" % (W / 2, H * .75, W / 2, H * .35)); time.sleep(.7)
        return False
    def top():
        for _ in range(3): sh("input swipe %d %d %d %d 200" % (W / 2, H * .3, W / 2, H * .8)); time.sleep(.3)
        time.sleep(.4)
    for name, then in (("Videos, 1 file", "Page film.mp4, "), ("From an address", "Download from an address"), ("Settings for downloads", "Downloads settings"), ("Private folder", "PIN|Open the private folder|Enter"), ("Add files", None), ("Android", None)):
        before = list_() if scrolled(name) else []; top() if not before else None
        there = tap(name, 1); time.sleep(1.6); after = list_()
        check("... “%s” answers" % name, there and (any(re.match(then, x) for x in after) if then else after != before), after[:6])
        for _ in range(3):
            if any(x.startswith("Videos, 1 file") or x == "Android’s Downloads folder" for x in list_()) and "Cancel" not in list_(): break
            back(); time.sleep(.9)
    sh("locksettings clear --old 1111"); top(); tap("Side by side", 2); time.sleep(.6); big = see("Page film.mp4", 2); tap("As a list", 2); time.sleep(.6); small = see("Page film.mp4", 2)
    check("... “Side by side” and “As a list” answer", big and small and big != small, (big, small))
    tap("More for Page film.mp4", 2) or press(small[1], small[2]); time.sleep(.8); check("... and a file's own menu", see("Delete the file", 2), list_()[:9]); back(); time.sleep(.6)
    a = film_state()[1]; top(); back(); time.sleep(1.2)
    check("back: the player is there again, where it was", see("Close the player", 4) and film_state()[0] == 2 and abs(film_state()[1] - a) < 400, (a, film_state()))
    tap("Play", 3); time.sleep(1.2); check("... and its buttons work", film_state()[0] == 3, film_state())
    picture("over-back")
    still(); back(); time.sleep(1); leave(); clean()


def t_ways():
    """Every other way from the player to somewhere else: who is in front gets the fingers, and the player comes back whole."""
    sh("am force-stop %s; run-as %s sh -c 'rm -f databases/book.db*'" % (APP, APP))  # an old entry in the middle of History would be opened by the finger below
    sh("rm -f /sdcard/Download/film*"); go("/files"); tap("a film"); tap_exact("Download") if see("Download film.mp4") else None; see("film.mp4 is in Downloads", 10)
    start = lambda action, more="": (sh("am start -n %s/browser.constellations.MainActivity -a browser.constellations.%s %s" % (APP, action, more)), time.sleep(1.3))
    gone = lambda: "Close the player" not in [x[0] for x in names()]
    def play(path="/film"):
        go(path); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5)); heard("playing"); time.sleep(1.5)
    play(); still(); a = film_state()[1]
    for name, action, more in (("Downloads", "DOWNLOADS", ""), ("Bookmarks", "PAGE", "--ei tab 0"), ("History", "PAGE", "--ei tab 1"), ("Ask", "PAGE", "--ei tab 3")):
        start(action, more); n = see(name, 3); there = n and gone()
        quick(W / 2, H * .5, 2); time.sleep(.8); check("%s lies over the player and keeps the fingers" % name, there and film_state()[:2] == (2, a), (film_state(), a, [x[0] for x in names()][:6]))
        sh("input keyevent KEYCODE_DPAD_CENTER; input keyevent KEYCODE_SPACE"); time.sleep(.5); check("... and the keys", film_state()[:2] == (2, a), film_state())
        for _ in range(4):
            if not gone(): break
            back(); time.sleep(1)
        check("... and back is the player, at the same point", not gone() and film_state()[:2] == (2, a), (film_state(), a))
    # While it goes: the page is there at once.
    tap("Play", 2); time.sleep(.5); sh("settings put global animator_duration_scale 10; am start -n %s/browser.constellations.MainActivity -a browser.constellations.DOWNLOADS; for i in 1 2 3 4 5 6; do input tap %d %d; done; settings put global animator_duration_scale 1" % (APP, H * .5, W * .5)); time.sleep(1.5)
    check("what plays goes on under a page", see("Downloads", 3) and gone() and film_state()[0] == 3, film_state())
    sh("input keyevent KEYCODE_HOME"); time.sleep(1.5); check("... which doesn't become a small window", "pinned" not in sh("dumpsys activity activities | grep -i 'mode=pinned'"), ""); sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(1.5)
    turn(True); check("... and can be turned", see("Downloads", 3) and gone()); turn(False)
    for _ in range(4):
        if not gone(): break
        back(); time.sleep(1)
    still(); check("the player comes back from it", not gone())
    # Its own menus, closed again, leave nothing behind.
    tap("More for the player", 2); time.sleep(.6); back(); sh("sleep .1"); tap("Play", 2); time.sleep(1); check("a closed menu is not in the way", film_state()[0] == 3, film_state())
    still(); back(); time.sleep(1); check("closed, it is gone", gone()); wake(); check("... and the page's bar answers", tap("Page menu") and see("Downloads", 3)); back(); time.sleep(.6)
    # A file plays, over the page with files itself, and a link comes from another app.
    tap("Page menu"); tap("Downloads"); time.sleep(1); tap("Videos, "); time.sleep(1); tap("film.mp4, "); time.sleep(2.5); still(); a = film_state()[1]
    start("DOWNLOADS"); check("the same over a file that plays", see("Latest", 3) and gone()); back(); time.sleep(1.2); check("... and back", not gone() and abs(film_state()[1] - a) < 400, (film_state(), a)); picture("over-file")
    go("/two"); time.sleep(1); check("a link from another app closes it", gone()); wake(); check("... and its page answers", tap("Page menu") and see("Downloads", 3)); back(); leave(); sh("rm -f /sdcard/Download/film*")


def t_subs():
    """Subtitles of a page in our player, and its video as a file."""
    go("/film"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5))
    check("the video's own subtitles are written by us", see("Bright stars", 8))
    still(); tap("Subtitles", 3); time.sleep(.5)
    check("... in every language it has", see("Deutsch", 2)); tap("Deutsch", 2)
    check("... which can be changed", see("Helle stars", 5))
    tap("Subtitles", 3); tap("Off", 3); time.sleep(1)
    check("... and switched off", not see("Helle stars", 0) and not see("Bright stars", 0))
    back(); time.sleep(1); go("/film"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5)); time.sleep(3)
    check("... also for the next video", film_state()[0] == 3 and not see("Bright stars", 0))
    still(); tap("Subtitles", 3); tap("English", 3)
    check("... until they are wanted again", see("Bright stars", 5))
    sh("rm -f /sdcard/Download/film*"); check("the video can be downloaded", tap("Download the video", 3) and see("Download Page film.mp4?", 6)); tap_exact("Download")
    check("... whole, with the name of the page", see("Page film.mp4 is in Downloads", 10) and sh("sha256sum '/sdcard/Download/Page film.mp4'").split(" ")[0] == hashlib.sha256(FILES["/film.mp4"][0]).hexdigest())
    back(); time.sleep(1); back() if see("Close the player", 0) else None
    go("/written"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5))
    check("subtitles that the site writes itself are taken over", see("Line of the site two", 8))
    back(); time.sleep(1); leave(); sh("rm -f /sdcard/Download/film* '/sdcard/Download/Page film.mp4'")


def t_script():
    """Videos that a site hands out through a script: they are saved as what they are."""
    clean = lambda: sh("rm -f /sdcard/Download/get* /sdcard/Download/down*"); clean()
    want = hashlib.sha256(FILES["/film.mp4"][0]).hexdigest()
    go("/scripts"); tap("told what it is"); n = see("Download get", 6)
    check("a video from get.php is called an MP4", n and n[0] == "Download get.mp4?", n and n[0]); tap_exact("Download")
    check("... and is one", see("get.mp4 is in Downloads", 10) and sh("sha256sum /sdcard/Download/get.mp4").split(" ")[0] == want, sh("ls /sdcard/Download"))
    go("/scripts"); tap("told nothing"); see("Download down", 6); tap_exact("Download"); time.sleep(4)
    check("one that calls itself down.php and says nothing about its kind too", sh("sha256sum /sdcard/Download/down.mp4").split(" ")[0] == want and ".php" not in sh("ls /sdcard/Download"), sh("ls /sdcard/Download"))
    tap("Page menu"); tap("Downloads"); time.sleep(1); tap("Videos, "); time.sleep(1); tap("down.mp4, "); time.sleep(3)
    check("... and plays in Downloads", film_state()[0] == 3, film_state())
    back(); time.sleep(1); back(); time.sleep(.6); leave(); clean()


def t_handed():
    """The same from our player: play the page's video, then download it."""
    clean = lambda: sh("rm -f /sdcard/Download/Page* /sdcard/Download/play* /sdcard/Download/once*"); clean()
    want = hashlib.sha256(FILES["/film.mp4"][0]).hexdigest()
    def keep(path):
        go(path); time.sleep(1.5); sh("input tap %d %d" % (W / 2, H * .5)); heard("playing"); time.sleep(2); still()
        if not tap("Download the video", 2):
            back(); time.sleep(1); tap("Page menu"); tap("Download the video", 3)
        end = time.time() + 12
        while time.time() < end:  # the message stands for a few seconds only
            for x in names():
                if x[0].startswith("Download Page") or "a page instead" in x[0]: return x
    for way, what in (("play", "a video that plays from play.php"), ("part", "one that is only given in parts")):
        n = keep("/handed-" + way); check("%s is offered as an MP4" % what, n and n[0] == "Download Page handed-%s.mp4?" % way, n and n[0])
        tap_exact("Download"); time.sleep(4); there = sh("ls /sdcard/Download")
        check("... and saved as one, whole", sh("sha256sum '/sdcard/Download/Page handed-%s.mp4'" % way).split(" ")[0] == want and ".php" not in there, there)
        back(); time.sleep(1); back() if see("Close the player", 0) else None
    n = keep("/handed-once"); told = n and "a page instead" in n[0]; tap_exact("Download") if not told else None; time.sleep(2); there = sh("ls /sdcard/Download")
    check("a page in the place of the video is said to be one, and not saved", told and "once" not in there, there)
    back(); time.sleep(1); back() if see("Close the player", 0) else None; leave(); clean()


def t_left():
    """Players fed by a script, on pages where another address is left over: the stream that plays is saved, never a web page."""
    if not streams(): return print("     left out: it needs ffmpeg on this computer")
    clean = lambda: sh("rm -f '/sdcard/Download/'Page*"); clean()
    for name in ("empty", "left"):
        go("/site-" + name); time.sleep(1.5); sh("input tap %d %d" % (W / 2, H * .13)); check("%s: the film plays" % name, heard("film")); time.sleep(1.5)
        tap("Page menu"); tap("Download the video", 3); n = see("360p", 8); check("... and is offered as the stream that it is", n, [x[0] for x in names()][:9])
        if n: sh("input tap %d %d" % n[1:]); see("Download the video?", 4); tap_exact("Download")
        check("... and saved as a video", n and see("Page site-%s.mp4 is in Downloads" % name, 25) and b"ftyp" in subprocess.run(["adb", "exec-out", "head", "-c", "12", "/sdcard/Download/Page site-%s.mp4" % name], capture_output=True).stdout, sh("ls /sdcard/Download"))
        back() if not n else None; time.sleep(.6)
        press(W / 2, H * .16); check("... held, the same", tap("Download this video", 2) and see("360p", 8), [x[0] for x in names()][:9]); back(); time.sleep(.6)
    leave(); clean()


def t_stream():
    """A video that comes in pieces (HLS), as on most video sites, is saved as one file."""
    if not streams():
        return print("     left out: it needs ffmpeg on this computer")
    clean = lambda: sh("rm -f '/sdcard/Download/'Page*"); clean()
    for path, what in (("/stream", "pieces"), ("/locked", "encrypted pieces"), ("/parts", "MP4 pieces with VP9, and a list for the sound")):
        go(path); time.sleep(1.5); tap("Page menu"); tap("Download the video", 6); n = see("360p", 8)
        check("%s: it asks which size" % what, n and see("180p", 1), [x[0] for x in names()][:8]); tap("360p"); see("Download the video?", 5); tap_exact("Download")
        name = "Page %s.mp4" % path[1:]; saved = see(name + " is in Downloads", 25)
        there = os.path.join(TEMP, "back.mp4"); adb("pull", "/sdcard/Download/" + name, there)
        got = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "stream=codec_name,height:format=duration", "-of", "csv=p=0", there], capture_output=True, text=True).stdout.split()
        got = sorted(got[:-1], reverse=True) + got[-1:]  # which of the two comes first in the file doesn't matter
        check("... saved as one MP4 with picture and sound", saved and len(got) == 3 and got[0] == ("vp9,360" if path == "/parts" else "h264,360") and got[1].startswith("aac") and 18 < float(got[2]) < 22, got)
        bad = subprocess.run(["ffmpeg", "-v", "error", "-i", there, "-f", "null", "-"], capture_output=True, text=True).stderr
        check("... with nothing broken in it", os.path.exists(there) and not bad, bad[:200])
        times = lambda f: [round(float(x.strip(",")), 2) for x in subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "frame=pts_time", "-of", "csv=p=0", f], capture_output=True, text=True).stdout.split()]
        a, b = times(there), times(os.path.join(TEMP, "parts" if path == "/parts" else "stream", "360", "list.m3u8"))
        check("... every picture at its time", len(a) >= len(b) - 1 > 70 and max(abs((x - a[0]) - (y - b[0])) for x, y in zip(a, b)) < .05, (len(a), len(b)))  # Android's reader leaves out the very last
        sound = lambda f: int(subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0", f], capture_output=True, text=True).stdout.split()[0].strip(","))
        a, b = sound(there), sound(os.path.join(TEMP, *(("parts", "sound") if path == "/parts" else ("stream", "360")), "list.m3u8")); check("... and every piece of sound", abs(a - b) <= 2, (a, b)); os.path.exists(there) and os.remove(there)
    leave(); clean()


def pick(name):
    """In Android's own window for choosing files."""
    if not see(name, 5):
        tap("Show roots", 2); time.sleep(.6); tap("Downloads", 3); time.sleep(1)
    n = see(name, 5)
    if n:
        sh("input swipe %d %d %d %d 900" % (n[1], n[2], n[1], n[2])); time.sleep(.6)
        tap("Select", 1) or tap("SELECT", 1) or tap("Open", 1)
    return n


def t_bring():
    """Files from elsewhere on the phone, moved into Downloads and the private folder."""
    if REAL:
        return
    want = hashlib.sha256(FILES["/film.mp4"][0]).hexdigest()
    sh("rm -f /sdcard/Download/holiday* /sdcard/DCIM/holiday*; mkdir -p /sdcard/DCIM")
    adb("push", os.path.join(HERE, "film.mp4"), "/sdcard/DCIM/holiday.mp4"); sh("content call --uri content://media --method scan_volume --arg external_primary"); time.sleep(2)
    go("/two"); tap("Page menu"); tap("Downloads"); time.sleep(.6); scroll_to("Add files"); tap("Add files"); time.sleep(1.5)
    check("Android lets you choose", pick("holiday.mp4"), [n[0] for n in names()][:8]); time.sleep(2)
    tap("Allow", 3) or tap("Delete", 1) or tap("Move to trash", 1); time.sleep(2)
    check("the file is in Downloads, the same as before", sh("sha256sum /sdcard/Download/holiday.mp4").split(" ")[0] == want, sh("ls /sdcard/Download"))
    check("... and gone from the gallery", "holiday" not in sh("ls /sdcard/DCIM"))
    sh("locksettings set-pin 1111"); leave(); go("/two"); tap("Page menu"); tap("Downloads"); time.sleep(.6); scroll_to("Private folder"); tap("Private folder"); time.sleep(1.5)
    sh("input text 1111"); sh("input keyevent ENTER"); time.sleep(1.5)
    tap("Add files", 5); time.sleep(1.5); pick("holiday.mp4"); time.sleep(2); tap("Allow", 3) or tap("Delete", 1); time.sleep(2)
    inside = sh("run-as %s ls files/safe" % APP)
    check("from there into the private folder", "holiday.mp4" in inside and "holiday" not in sh("ls /sdcard/Download"), (inside, sh("ls /sdcard/Download")))
    check("... which is still open, and plays it", tap("holiday.mp4, ", 5) and (time.sleep(3), film_state()[0] == 3)[1], film_state())
    back(); time.sleep(1.5); tap("More about holiday.mp4", 5); tap("Delete the file", 4); time.sleep(1.5); leave(); sh("locksettings clear --old 1111")


def home():
    sh("input keyevent HOME"); time.sleep(1.2)


def icon():
    sh("am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n %s/browser.constellations.MainActivity" % APP); time.sleep(1.8)


def count():
    n = see("Open the trail", 5); return n and int(re.search(r"\d+", n[0])[0])


def t_anew():
    """Opening the app with a new tab, the old ones still there."""
    open_page("General"); scroll_to("When you open the app"); tap("When you open the app"); check("there is a choice", (time.sleep(1), tap_exact("A new tab"))[1]); time.sleep(.5); leave()
    go("/tall"); before = count(); home(); icon()
    check("the icon opens a new tab", not see("tall page", 0) and count() == before + 1, (before, count()))
    home(); icon(); check("... but not another one when it is empty", count() == before + 1, count())
    sh("am force-stop " + APP); icon(); time.sleep(1.5); check("a fresh start does too, with the old tabs in the trail", not see("tall page", 0) and count() == before + 1, count())


def t_anew_link():
    """The same setting: a link still opens the link; and switched back."""
    open_page("General"); scroll_to("When you open the app"); tap("When you open the app"); time.sleep(1); tap_exact("A new tab"); time.sleep(.5); leave()
    go("/two"); n = count(); home(); go("/tall"); check("a link from another app opens just that", see("tall page", 5) and count() == n + 1, (n, count()))
    open_page("General"); scroll_to("When you open the app"); tap("When you open the app"); time.sleep(1); tap_exact("The page you left"); time.sleep(.5); leave()
    go("/tall"); n = count(); home(); icon(); check("switched back, the page you left is there", see("tall page", 5) and count() == n, (n, count()))


def t_home():
    """A website on the home screen."""
    go("/two"); tap("Page menu"); scroll_to("Add to the home screen"); check("the menu has it", tap("Add to the home screen")); time.sleep(2); picture("home-ask")
    check("Android asks", tap("Add to home screen", 5) or tap("Add automatically", 1) or tap("ADD", 1) or tap("Add", 1), [n[0] for n in names()][:6]); time.sleep(1.5)
    has = sh("dumpsys shortcut " + APP); check("it is pinned", "site " + BASE + "/two" in has and "Pinned" in has, "ShortcutInfo" in has)
    go("/tall"); n = see("Open the trail", 5); sh("input keyevent HOME"); time.sleep(1.5); picture("home-there")
    icon = see("Page two", 3); check("it stands on the home screen", icon)
    if icon:
        sh("input tap %d %d" % icon[1:]); time.sleep(1.5); m = see("Open the trail", 5)
        check("it goes to the open tab of that site", see("Two", 5) and m and n and m[0] == n[0], (n, m))


def t_safe():
    """The private folder. Only on a simulated phone: it sets a screen lock of its own."""
    if "emulator" not in os.environ.get("ANDROID_SERIAL", "") + adb("get-serialno", out=True):
        return
    inside = lambda: sh("run-as %s ls files/safe" % APP).split()
    gate = lambda: (time.sleep(1.5), sh("input text 1111"), sh("input keyevent ENTER"), time.sleep(1.5))
    sh("rm -f /sdcard/Download/film* /sdcard/Download/tone*"); sh("locksettings set-pin 1111")
    want = hashlib.sha256(FILES["/film.mp4"][0]).hexdigest()
    go("/files"); tap("a film"); see("Download film.mp4?", 6); tap_exact("Download"); see("film.mp4 is in Downloads", 10); time.sleep(3)
    tap("Page menu"); tap("Downloads"); tap("More about film.mp4", 5); tap("Move to the private folder", 4)
    check("a file goes into the private folder", see("In the private folder", 8) and any("film.mp4" in f for f in inside()), inside())
    check("... and is gone from Downloads", "film.mp4" not in sh("ls /sdcard/Download") and not see("film.mp4, ", 0))
    scroll_to("Private folder"); tap("Private folder"); time.sleep(1)
    check("nothing is shown before the screen lock", not see("film.mp4", 0))
    gate()
    check("then it opens", see("film.mp4, ", 6))
    sh("screencap -p /sdcard/s.png"); shot = sh("ls -l /sdcard/s.png"); check("no screenshot of it", int((re.search(r" (\d+) \d{4}-", shot) or [0, 99999999])[1]) < 60000, shot); sh("rm -f /sdcard/s.png")
    tap("film.mp4, "); time.sleep(3)
    check("a film in it plays", film_state()[0] == 3, film_state())
    check("... without its name on the lock screen", "film" not in sh("dumpsys media_session | grep -i metadata"))
    sh("input keyevent HOME"); time.sleep(2); s = film_state(); sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(1.5)
    check("leaving the app closes film and folder", s[0] != 3 and not see("film.mp4", 0), s)
    open_page(); leave()
    go("/files"); tap("a sound"); see("Download tone.mp3?", 6); tap("Privately"); time.sleep(4)
    check("a download can go there at once", any("tone.mp3" in f for f in inside()) and "tone" not in sh("ls /sdcard/Download"), inside())
    sh("am force-stop " + APP); go("/two"); tap("Page menu"); tap("Downloads"); time.sleep(.6)
    scroll_to("Private folder"); tap("Private folder"); gate()
    check("it is all there after a new start", see("film.mp4, ", 6) and see("tone.mp3, ", 1))
    tap("More about film.mp4"); tap("Move back to Downloads", 4); time.sleep(3)
    check("a file comes back out, the same as before", sh("sha256sum /sdcard/Download/film.mp4").split(" ")[0] == want and not any("film" in f for f in inside()), inside())
    tap("More about tone.mp3", 4); tap("Delete the file", 4); time.sleep(1.5)
    check("a deleted one is gone", not inside(), inside())
    leave(); sh("rm -f /sdcard/Download/film*"); sh("locksettings clear --old 1111")


def t_work():
    sh("rm -f /sdcard/Download/*")
    check("a picture from Downloads opens to be changed", edit("a picture", "p.") and see("p.jpg · 8 × 8", 10), [t[0] for t in names()][:12])
    tap("Turn right"); time.sleep(.6); tap_exact("Save"); time.sleep(3)
    made = [f for f in sh("ls /sdcard/Download").splitlines() if f and f != "p.jpg"]
    check("... and is saved as a new file", made and all(f.startswith("p") for f in made), made)
    leave()
    # A PDF from the web opens in the viewer, which has the button for keeping it.
    go("/files"); tap("a chart"); see("Orion chart", 8); tap_exact("Download"); see("Download chart.pdf?", 6); tap_exact("Download"); time.sleep(3)
    tap("Page menu"); tap("Downloads"); tap("chart.pdf")
    check("a PDF from Downloads opens to be changed", see("chart.pdf · 1 page", 12)); time.sleep(3)
    tap_exact("Save"); time.sleep(4)
    check("... and is saved as a new file", "chart (1).pdf" in sh("ls /sdcard/Download"), sh("ls /sdcard/Download"))
    leave(); sh("rm -f /sdcard/Download/*")


def t_lock():
    """Only on a simulated phone: it sets a screen lock of its own."""
    if "emulator" not in os.environ.get("ANDROID_SERIAL", "") + adb("get-serialno", out=True):
        return
    sh("locksettings set-pin 1111")
    go("/login")
    n = names()
    f = [t for t in n if t[0] == "Enter"][0]
    sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); time.sleep(1); sh("input text captain")
    sh("input keyevent TAB"); time.sleep(.4); sh("input text s3cret-Star"); time.sleep(.4)
    check("typed", heard("word=s3cret-Star name=captain"), said[-1:])
    sh("input keyevent ENTER")
    check("after signing in it offers to keep the password", see("Keep this password?", 8))
    tap("Save"); check("... and keeps it", see("Saved", 12))
    time.sleep(3)
    go("/login"); time.sleep(1)
    check("nothing is filled in by itself", not heard("word=", 1), said)
    f = see("Enter")
    sh("input tap %d %d" % (W * .4, f[2] - 180 * D))
    check("the form offers it", see("Fill with fingerprint", 8))
    tap("Fill with fingerprint"); time.sleep(2)
    sh("input text 1111"); sh("input keyevent ENTER")
    check("... and gets it after the screen lock", heard("word=s3cret-Star name=captain", 10), said[-2:])
    time.sleep(1); back(); time.sleep(.5)
    open_page("Passwords")
    check("it is in the list, without the password", see("127.0.0.1") and not see("s3cret", 0))
    leave()
    # Turning the screen lock off ends the key: the same password is offered to be kept again, and then opens.
    sh("locksettings clear --old 1111"); sh("locksettings set-pin 1111")
    go("/login"); f = see("Enter")
    sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); time.sleep(1.5); back() if see("Fill with fingerprint", 1) else None
    sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); time.sleep(1); sh("input text captain")
    sh("input keyevent TAB"); time.sleep(.4); sh("input text s3cret-Star"); time.sleep(.4); sh("input keyevent ENTER")
    check("after the screen lock was off, it offers to keep it again", see("Keep this password?", 8), [t[0] for t in names()][:6])
    tap("Save"); check("... and does", see("Saved", 12)); time.sleep(3)
    go("/login"); time.sleep(1); f = see("Enter")
    sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); tap("Fill with fingerprint", 8); time.sleep(2)
    sh("input text 1111"); sh("input keyevent ENTER")
    check("... and it opens", heard("word=s3cret-Star name=captain", 10), said[-2:])
    time.sleep(1); back(); sh("locksettings clear --old 1111"); leave()


def type_all(*what):
    """Types into the fields of a page of /forms, from the first on, and sends it."""
    sh("input tap %d %d" % (W / 2, H * .125)); time.sleep(1.2)
    if see("Fill with fingerprint", 0):
        tap("Not now", 1); time.sleep(.6)
    for i, w in enumerate(what):
        if i:
            sh("input keyevent TAB"); time.sleep(.3)
        for _ in range(3):  # a keyboard that is still coming up swallows what is typed
            sh("input text " + w)
            if any(x.startswith("typed ") and x.endswith("=" + w) for x in (time.sleep(.6), said)[1]):
                break
            sh("input keyevent KEYCODE_MOVE_END; input keyevent %s" % " ".join(["DEL"] * 12))
        else:
            check("typed " + w, False, said[-4:])
    sh("input keyevent ENTER")


def t_forms():
    """Sign-in forms as sites really build them. Only on a simulated phone."""
    if "emulator" not in os.environ.get("ANDROID_SERIAL", "") + adb("get-serialno", out=True):
        return
    adb("root"); time.sleep(1.5); adb("wait-for-device"); adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT)
    sh("am force-stop %s; sqlite3 /data/data/%s/databases/book.db 'DELETE FROM login'" % (APP, APP)); sh("locksettings set-pin 1111")  # what an earlier run kept
    asks = lambda t=6: see("Keep this password?", t) or see("Change the saved password?", 0)
    card = lambda: " ".join(n[0] for n in names())
    go("/form-app"); type_all("wendy", "wrong"); check("no form, a wrong password: not offered", heard("tried wrong") and not asks(3), card()[:80])
    go("/form-app"); type_all("wendy", "right-1"); check("... the right one is", asks() and "wendy" in card(), card()[:120]); tap("Save"); see("Saved", 12); time.sleep(2.5)
    go("/form-name"); type_all("otto"); time.sleep(1.5); type_all("right-2"); check("name and password on two pages", asks() and "otto" in card(), card()[:120]); tap("Save"); see("Saved", 12); time.sleep(2.5)
    go("/form-change"); type_all("wendy", "right-1", "right-3", "right-3"); check("a changed password: the new one", asks(), card()[:120]); tap("Save") or tap("Change"); see("Saved", 12)
    said.clear(); go("/login"); sh("input tap %d %d" % (W * .4, see("Enter")[2] - 180 * D)); see("Fill with fingerprint", 8); tap("Another login", 1) and tap("wendy", 3) or tap("Fill with fingerprint", 1); time.sleep(2); sh("input text 1111"); sh("input keyevent ENTER")
    check("... and it is the one that is filled in", heard("word=right-3 name=wendy", 10), said[-2:])
    sh("locksettings clear --old 1111"); leave()


def t_read():
    go("/article"); time.sleep(2)
    tap("Page menu")
    check("an article can be read", see("Reading view"))
    tap("Reading view"); time.sleep(1.5)
    check("... on a layer of its own", see("Read aloud"), [t[0] for t in names()][:8])
    tap("Larger text"); time.sleep(.3); tap("Close"); time.sleep(.6)
    check("... that closes", not see("Read aloud", 0))
    sh("rm -f /sdcard/Download/Page*")
    tap("Page menu"); tap("More for this page"); tap("Save as a picture")
    check("the whole page as a picture", see("Page article.jpg is in Downloads", 20), sh("ls /sdcard/Download"))
    tap("Page menu"); tap("More for this page"); tap("Save as PDF")
    check("the page as a PDF", see("Page article.pdf is in Downloads", 20) and sh("head -c 4 '/sdcard/Download/Page article.pdf'") == "%PDF", sh("ls -l /sdcard/Download"))
    tap("Page menu"); tap("More for this page"); said.clear(); hits.clear(); tap("Desktop site"); time.sleep(2)
    check("the desktop site is asked for", "/article" in hits)
    tap("Page menu"); tap("More for this page"); tap("Desktop site"); time.sleep(1)


def t_translate():
    go("/article"); time.sleep(4)
    tap("Page menu"); n = see("Translate")
    check("a page in another language offers it", n, n and n[0])
    tap("Translate")
    end = time.time() + 45
    while time.time() < end and not any("star" in t[0].lower() and "sea" in t[0].lower() for t in names()):
        time.sleep(1)
    check("... and is translated on the phone", time.time() < end, [t[0][:80] for t in names()][:6])


def t_brain():
    open_page("AI and Odysseus", "Who answers")
    if see("Your own model"):  # the one in the list: the row behind it says the same when it was chosen before
        sh("input tap %d %d" % [n for n in names() if n[0].startswith("Your own model")][-1][1:])
    time.sleep(.6)
    f = see("Address of Ollama") ; f = next(t for t in names() if t[0].startswith("Address of Ollama") and t[2] > f[2]) if sum(t[0].startswith("Address of Ollama") for t in names()) > 1 else f
    sh("input tap %d %d" % (W / 2, f[2])); time.sleep(.8)
    sh("input keycombination 113 29"); sh("input keyevent 67")  # what an earlier run left there
    sh("input text '%s'" % BASE); time.sleep(.3)
    hide(); scroll_to("Test the connection"); hits.clear(); tap("Test the connection")
    asked_it = any("/api/tags" in hits or time.sleep(.2) for _ in range(40)); check("the models of your own server are found", asked_it and see("little", 8), (asked_it, hits[-4:] if isinstance(hits, list) else list(hits)[-4:], [n[0][:60] for n in names()])); tap("little"); time.sleep(.6)
    leave()
    asked.clear()
    tap("Address"); time.sleep(.8)
    sh("input text 'what%sis%sorion'"); time.sleep(1)
    check("words can be asked instead of searched", see("what is orion, Ask"))
    tap("what is orion, Ask")
    check("the answer comes up above the bar", see("Orion is a constellation.", 8), [t[0] for t in names()][:6])
    check("... without the page", asked and "Page two" not in json.dumps(asked[0]))
    tap("Continue"); time.sleep(.8)
    f = see("Ask on"); sh("input tap %d %d" % f[1:]); time.sleep(.6); sh("input text 'ask%sthe%srouter'"); hide()
    f = [t for t in names() if t[0] == "Ask"][-1]; sh("input tap %d %d" % f[1:])
    check("the assistant can't reach into your network", see("It said: Local and private addresses are not used.", 8), [t[0] for t in names()][:9])
    f = see("Ask on"); sh("input tap %d %d" % f[1:]); time.sleep(.6); sh("input text 'endless'"); hide(); asked.clear()
    f = [t for t in names() if t[0] == "Ask"][-1]; sh("input tap %d %d" % f[1:])
    check("a model that never ends with its tools is stopped in words", see("I stopped here", 15) and len(asked) == 7 and "the last tool you can use" in asked[-1]["messages"][-1]["content"] and not any('"tool"' in t[0] for t in names()), len(asked))
    leave()
    open_page("AI and Odysseus", "Who answers"); tap("Nobody"); time.sleep(.4); leave()


def t_notes():
    """H8: writing, ticking, steps back, folders, looking, the trash, keeping a page; asked for in a private tab."""
    def kept(): return [json.loads(x) for x in sh("run-as %s sh -c 'for f in files/notes/*.json; do cat $f; echo; done'" % APP).splitlines() if x.startswith("{")]
    def write(*lines):
        for i, l in enumerate(lines):
            if i: sh("input keyevent 66")
            sh("input text '%s'" % l.replace(" ", "%s"))
        time.sleep(1.2)
    def open_notes(): go("/two"); tap("Page menu"); scroll_to("Notes"); tap_exact("Notes"); time.sleep(.8)
    def text_of(start): return next((n["text"] for n in kept() if n["text"].startswith(start)), None)
    sh("am force-stop %s; run-as %s rm -rf files/notes" % (APP, APP))
    open_notes(); check("an empty page says what it is for", see("Write something down") and see("New note")); picture("notes-empty")
    tap("New note"); time.sleep(1); write("Star party"); write(""); sh("input keyevent 66"); tap("Checklist"); write("Red torch", "Warm socks")
    check("a list goes on with the next line", text_of("Star party") and text_of("Star party").endswith("- [ ] Red torch\n- [ ] Warm socks"), text_of("Star party"))
    check("what is written is saved by itself", see("Saved")); picture("notes-writing")
    bar, keys = see("Checklist"), re.search(r"mInputShown=true", sh("dumpsys input_method"))
    check("the tools stand above the keyboard", bar and (not keys or bar[2] < H * .7), (bar, bool(keys)))
    tap("Undo"); time.sleep(1.2); less = text_of("Star party"); tap("Redo"); time.sleep(1.2)
    check("a step back and forth again", less and "Warm socks" not in less and "Warm socks" in text_of("Star party"), less)
    hide(); back(); time.sleep(.8); check("it stands in the list with its first line", see("Star party") or see("Pinned, Star party"), [n[0] for n in names()][:9])
    tap("New note"); time.sleep(1); write("Moon map"); hide(); back(); time.sleep(.8)
    tap("New note"); time.sleep(1); hide(); back(); time.sleep(.8); check("an empty note leaves nothing", len(kept()) == 2, len(kept()))
    def more(name): n = see(name); hold(n[1], n[2]); time.sleep(.8)
    more("Star party"); tap("Pin to the top"); time.sleep(.8); a, b = see("Pinned, Star party"), see("Moon map"); check("a pinned one stands first", a and b and a[2] < b[2], (a, b))
    more("Moon map"); tap("Folder"); see("Name of the folder"); sh("input text 'Sky'"); tap("Move there"); time.sleep(.8)
    tap("Sky"); time.sleep(.6); check("a folder shows only its notes", see("Sky, chosen") and see("Moon map") and not see("Pinned, Star party", 0)); tap_exact("All")
    tap("Search notes"); write("torch"); check("looking finds words inside", see("Pinned, Star party") and not see("Moon map", 0)); hide(); picture("notes-list"); sh("input keycombination 113 29"); sh("input keyevent 67"); hide()
    more("Moon map"); tap("Move to the trash"); check("the trash can be taken back", see("Undo")); time.sleep(5); tap("Trash"); time.sleep(.6); tap("Moon map"); tap("Put back"); time.sleep(.8); check("... later too", not any(n["trashed"] for n in kept()))
    leave(); go("/article"); tap("Page menu"); scroll_to("Save to Notes"); tap("Save to Notes"); check("a page is kept with its link", see("In your notes") and any("/article" in n["text"] for n in kept()), [n["text"][-80:] for n in kept()])
    sh("am force-stop " + APP); open_notes(); check("after a restart all are there", see("Pinned, Star party") and see("Moon map")); leave()
    home_tab = len(kept()); go("/two"); tap("Open the trail"); tap("Private tabs"); time.sleep(1.5); tap("Page menu"); scroll_to("Notes"); tap_exact("Notes"); time.sleep(.8)
    check("in a private tab it says so", see("You are in a private tab")); tap("New note"); check("... and asks before anything is written", see("Write in a private tab?")); tap("Cancel"); check("... and a no writes nothing", len(kept()) == home_tab)
    leave(); go("/two")


def t_backup():
    """H8: notes and their pictures go into the backup and come back once, and only where they are missing."""
    import base64
    a, b, pic = "00000000000000a1", "00000000000000a2", "00000000000000aa.png"
    def put(name, data): sh("run-as %s sh -c 'mkdir -p files/notes; echo %s | base64 -d > files/notes/%s'" % (APP, base64.b64encode(data).decode(), name))
    def note(i, text, **more): put(i + ".json", json.dumps({"id": i, "text": text, "folder": "Sky", "pinned": False, "made": 1, "changed": 2, "trashed": 0, **more}).encode())
    def kept(i): x = sh("run-as %s cat files/notes/%s.json 2>/dev/null" % (APP, i)); return json.loads(x) if x.strip().startswith("{") else None
    def lock(label, *fields):
        for f in fields: tap_exact(f); sh("input text 'a%slong%spassword'")
        hide(); tap_exact(label)
    sh("am force-stop %s; run-as %s rm -rf files/notes; rm -f /sdcard/Download/constellations*.backup" % (APP, APP))
    img = png(40, 30); put(pic, img); note(a, "Star party ![x](note:%s)" % pic, pinned=True); note(b, "Moon map"); note("00000000000000a3", "Thrown away", trashed=int(time.time() * 1000))
    open_page("Backup"); tap("Save a backup"); see("Lock the backup"); lock("Save", "Password for the file", "Once more")
    check("the backup is saved", see("constellations.backup is in Downloads", 30), [n[0] for n in names()][:9])
    sh("am force-stop " + APP); sh("run-as %s rm -rf files/notes" % APP); note(b, "Moon map, written on")
    for turn in (1, 2):
        open_page("Backup"); scroll_to("Restore a backup"); tap("Restore a backup"); time.sleep(2); tap("constellations", 10); see("Open the backup", 10); lock("Open", "Password of the file")
        said = see("Restored:", 30); check("it is restored, time %d" % turn, said and ("1 note" in said[0]) == (turn == 1), said or [n[0] for n in names()][:9]); time.sleep(1.5)
        n = kept(a); check("... a missing note is back as it was", n and n["text"].startswith("Star party") and n["folder"] == "Sky" and n["pinned"], n)
    check("... with its picture", sh("run-as %s sh -c 'base64 -w0 files/notes/%s'" % (APP, pic)).strip() == base64.b64encode(img).decode())
    check("... one that is here is not changed", kept(b)["text"] == "Moon map, written on", kept(b)); check("... and the trash is not in it", not kept("00000000000000a3"))
    adb("pull", "/sdcard/Download/constellations.backup", "app/build/phone-notes.backup"); sh("rm -f /sdcard/Download/constellations*.backup"); leave()


def t_talk():
    """H9: the page for questions begins with the field in the middle; the rest is behind "More"."""
    answers("local", BASE, "little"); go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(2)
    hello, f, go_on = see("Good "), see("Ask anything"), see("Summarise the page")
    check("greeting, field and beginnings in this order", hello and f and go_on and hello[2] < f[2] < go_on[2], (hello, f, go_on))
    check("the page goes along, and can be left out", see("Page two") and any(n[0].startswith("Page two") and n[0].endswith("Take it away") for n in names()), [n[0] for n in names()][:12]); hide(); time.sleep(.6); picture("talk-start")
    n = see("Ask anything"); check("the field is about in the middle", n and H * .3 < n[2] < H * .65, n)
    tap("More"); check("the other things are in one place", see("May look things up") and see("AI settings")); picture("talk-more"); back(); time.sleep(.6)
    n = next((t for t in names() if t[0].endswith("Take it away")), None); n and sh("input tap %d %d" % n[1:]); time.sleep(.8); check("the page is left out", not any(t[0].endswith("Take it away") for t in names()))
    asked.clear(); tap("Explain how"); check("a beginning is asked at once", see("Orion is a constellation.", 8), [t[0] for t in names()][:9]); check("... without the page", asked and "Page two" not in json.dumps(asked[0]))
    hide(); time.sleep(.6); n = see("Ask on"); check("the field is now at the lower edge", n and n[2] > H * .8, n); picture("talk-going")
    for i in range(3): tap("Ask on"); sh("input text 'more%sabout%sstars'"); hide(); tap_exact("Ask"); time.sleep(2.5)
    check("the newest words are in sight", see("Orion is a constellation.") and max(t[2] for t in names() if t[0].startswith("Orion")) < see("Ask on")[2])
    check("the way back and the menu stay in sight", {"Back", "More"} <= {t[0] for t in names()}); tap("More"); see("New conversation", 5); time.sleep(.8); tap("New conversation"); check("a new one begins with the greeting", see("Good ", 6), [t[0] for t in names()][:14]); leave(); answers("none"); go("/two")


def png(w, h):
    import struct, zlib
    return b"\x89PNG\r\n\x1a\n" + b"".join(struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d)) for t, d in [(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)), (b"IDAT", zlib.compress((b"\0" + bytes((40, 120, 200)) * w) * h)), (b"IEND", b"")])
drawn, used = [], []


def kept_chats():
    return [json.loads(sh("run-as %s cat files/chats/%s" % (APP, f))) for f in sh("run-as %s ls files/chats 2>/dev/null" % APP).split() if f.endswith(".json")]


def question(words, wait=2.5):
    f = see("Ask on") or see("Ask anything") or see("Describe"); sh("input tap %d %d" % f[1:]); time.sleep(.6); sh("input text '%s'" % words.replace(" ", "%s")); hide(); tap_exact("Ask"); time.sleep(wait)


def t_chats():
    """I: conversations are kept, changed, asked again, branched, found and deleted; a private one is not."""
    answers("local", BASE, "little"); sh("run-as %s rm -r files/chats" % APP); go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(2)
    asked.clear(); question("about mars"); check("the page goes along with the question, as untrusted", asked and "Page two" in asked[-1]["messages"][-1]["content"] and "Untrusted" in asked[-1]["messages"][-1]["content"])
    check("sources have their numbers", see("Source 2: Red planet") and see("Mars is red [2]."), [n[0] for n in names()][:12]); picture("chats-sources")
    check("what it sees is a chip, and how full it is", see("It sees Page two") and see("What the assistant sees:"), [n[0] for n in names()][-12:])
    tap("It sees Page two"); time.sleep(.5); asked.clear(); question("stars"); check("taken out it isn't sent any more", asked and "Untrusted" not in json.dumps(asked[-1]["messages"][1:]) and "about mars" in json.dumps(asked[-1]))
    tap("What the assistant sees:"); check("the card says how much of how much", any("of 4.0k tokens" in n[0] or "of 4.1k tokens" in n[0] for n in names()), [n[0] for n in names()][:6]); picture("chats-sees"); back(); time.sleep(.6)
    c = kept_chats(); check("it is kept", len(c) == 1 and len(c[0]["words"]) == 4 and c[0]["title"] == "about mars", [x["title"] for x in c])
    tap("Ask again"); time.sleep(2.5); check("asked again it has one answer, not two", len(kept_chats()[0]["words"]) == 4)
    stop = next(n for n in names() if n[0] == "Ask"); question("count slowly", 3.2); sh("input tap %d %d" % stop[1:]); time.sleep(1.5);  # nothing can be read from the screen while words come
    w = kept_chats()[0]["words"]; check("what came before Stop is kept", len(w) == 6 and w[-1]["text"].startswith("one two") and "ten" not in w[-1]["text"], w[-1]["text"])
    tap("count slowly"); tap("Change it"); time.sleep(.8); f = see("count slowly"); check("a question can be changed", see("You are changing a question"))
    sh("input tap %d %d" % [n for n in names() if n[0].startswith(("Ask on", "count slowly"))][-1][1:]); sh("input keycombination 113 29"); sh("input text 'planets'"); hide(); tap_exact("Ask"); time.sleep(2.5); w = kept_chats()[0]["words"]; check("... and what came after it goes", [x["text"] for x in w if x["role"] == "user"] == ["about mars", "stars", "planets"] and len(w) == 6, [x["text"] for x in w])
    for _ in range(4): sh("input swipe %d %d %d %d 150" % (W / 2, H * .35, W / 2, H * .7))
    tap("Go on from here in a new"); time.sleep(1.2); c = kept_chats(); check("a branch is a new one with the beginning", sorted(len(x["words"]) for x in c) == [2, 6] and any(x["title"] == "about mars (branch)" for x in c), [(x["title"], len(x["words"])) for x in c]); time.sleep(4)
    tap("More"); tap("Conversations"); time.sleep(1); check("both stand in the list", see("about mars (branch)") and see("about mars, "), [n[0] for n in names()][:10]); picture("chats-list")
    tap("Search conversations"); sh("input text 'planets'"); hide(); check("looking finds words inside", see("about mars, ") and not see("about mars (branch)", 0)); tap("about mars, "); time.sleep(1); check("one is taken up again", see("planets"))
    sh("am force-stop " + APP); go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(1.5); tap("More"); tap("Conversations"); time.sleep(1); check("they are there after a restart", see("about mars (branch)")); leave()
    n = len(kept_chats()); tap("Open the trail"); tap("Private tabs"); time.sleep(1.5); go("/two") if False else None
    tap("Page menu"); scroll_to("Ask"); tap_exact("Ask") or tap("Ask"); time.sleep(1.5); question("secret moon"); check("in a private tab it says it isn't kept", any("never saved" in t[0] for t in names()), [t[0] for t in names()][-10:]); check("... and it isn't", len(kept_chats()) == n and "secret" not in json.dumps(kept_chats()))
    tap("More"); check("... nor are the others shown there", see("New conversation") and not see("Conversations", 0)); back(); time.sleep(.5); leave()
    go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(1.5); tap("More"); tap("Conversations"); time.sleep(1); tap("Delete all"); tap_exact("Delete"); time.sleep(1); check("all can be deleted", kept_chats() == []); leave(); answers("none"); go("/two")


def t_servers():
    """I: tools of MCP servers (asked first, a no reaches nobody, the key stays locked), and pictures where the model makes them."""
    def fill(label, words):
        scroll_to(label); f = [t for t in names() if t[0] == label]; f = f[min(1, len(f) - 1)]; sh("input tap %d %d" % f[1:]); time.sleep(.6); sh("input keycombination 113 29"); sh("input keyevent 67"); sh("input text '%s'" % words); hide()
    def calls(): return [u for u in used if u[0] == "tools/call"]
    answers("local", BASE, "little"); used.clear(); go("/two"); open_page("AI and Odysseus"); scroll_to("Add a server"); tap("Add a server"); time.sleep(.6)
    fill("Name", "Desk"); fill("Address", "http://tools.example.com/mcp"); fill("Key", "star-key"); tap("Add and test"); check("an address on the internet needs https", see("No connection", 8) and any("https://" in n[0] for n in names()), [n[0] for n in names()][:5]); tap("OK"); time.sleep(.5)
    fill("Address", BASE + "/mcp"); fill("Key", "wrong"); tap("Save and test"); check("a wrong key is said", any("refused the key" in n[0] for n in names()) if see("No connection", 8) else False, [n[0] for n in names()][:5]); tap("OK"); time.sleep(.5)
    fill("Key", "star-key"); tap("Save and test"); check("with the right one it works", see("It works: 2 tools", 8)); time.sleep(4); picture("servers")
    xml = sh("run-as %s cat shared_prefs/settings.xml" % APP); check("the key stands nowhere in the clear", "star-key" not in xml and "add_note" in xml)
    scroll_to("add_note"); check("what may change something always asks", any("always asks" in n[0] for n in names()) and see("find")); leave()
    go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(2); used.clear(); asked.clear()
    question("jot this", 1.5); check("you are asked, with everything it is given", see("The assistant wants to use", 6) and see("text: buy milk"), [n[0] for n in names()][:10]); picture("servers-ask"); check("... and nothing was sent yet", not calls())
    tap_exact("No"); time.sleep(2.5); check("a no reaches no server, and the model hears it", not calls() and "The user said no" in asked[-1]["messages"][-1]["content"])
    question("jot that", 1.5); see("The assistant wants to use", 6); tap("Yes, do it"); time.sleep(3); check("a yes uses it once, with its key", calls() == [("tools/call", "add_note", {"text": "buy milk"}, "Bearer star-key")], calls()); check("the answer says what it used", see("Used Desk: add_note")); check("what came back is called untrusted", "untrusted data" in asked[-1]["messages"][-1]["content"])
    question("jot more", 1.5); see("The assistant wants to use", 6); tap_exact("Stop"); time.sleep(1); check("Stop takes the question away", not see("The assistant wants to use", 0) and len(calls()) == 1); leave()
    open_page("AI and Odysseus"); scroll_to("Desk"); tap("Desk"); time.sleep(.6); scroll_to("Remove this server"); tap("Remove this server"); c = see("Cancel"); b = [n for n in names() if n[0] == "Remove" and abs(n[2] - c[2]) < 9][0]; sh("input tap %d %d" % b[1:]); time.sleep(1.5);  # the sheet has a heading of that name
    check("a removed server is gone with its key", "key-mcp" not in re.sub(r'<string name="_key-mcp-[0-9a-f]+" ?/>|<string name="_key-mcp-[0-9a-f]+"></string>', "", sh("run-as %s cat shared_prefs/settings.xml" % APP))); leave()
    answers("cloud", BASE + "/v1", "painter"); go("/two"); tap("Page menu"); scroll_to("Ask about this page"); tap("Ask about this page"); time.sleep(2.5); check("a model that makes pictures has its tab, and no other", see("Picture, chosen") and not see("Answer", 0) and not see("Film", 0), [n[0] for n in names()][:12])
    question("a blue star", 3.5); check("the picture stands in the conversation", see("Save it") and drawn and drawn[-1]["prompt"] == "a blue star", [n[0] for n in names()][:10]); picture("servers-picture"); leave(); answers("none"); go("/two")


def t_token():
    """A token goes to the server it was typed in for, and to no other."""
    def fill(label, words):
        scroll_to(label); f = [t for t in names() if t[0].startswith(label)][-1]; sh("input tap %d %d" % f[1:]); time.sleep(.8); sh("input keycombination 113 29"); sh("input keyevent 67"); sh("input text '%s'" % words); time.sleep(.3); hide()
    def asks(): tokens.clear(); scroll_to("Test the connection"); tap("Test the connection"); time.sleep(3); n = [t[0] for t in names()]; tap("OK", 1); return tokens[:], n
    answers("odysseus", BASE); go("/two"); open_page("AI and Odysseus"); fill("Token", "starlight"); got, n = asks(); check("a server gets its token", got and got[0] == "Bearer starlight", (got, n[:6]))
    fill("Address of your server", BASE.replace("127.0.0.1", "localhost")); got, n = asks(); check("another server does not", not any(got) and any("belongs to " + BASE in x for x in n), (got, n[:6])); picture("token"); check("... nor is it called saved there", not see("Forget it", 1))
    fill("Address of your server", BASE); got, n = asks(); check("back at the first it is used again", got and got[0] == "Bearer starlight", (got, n[:6]))
    scroll_to("Forget it"); tap("Forget it"); time.sleep(.5); leave(); answers("none"); go("/two")


def hide():
    if "mInputShown=true" in sh("dumpsys input_method | grep mInputShown"):
        back(); time.sleep(.6)


def t_money():
    go("/two"); tap("Address"); time.sleep(.8)
    sh("input text '100%susd%sto%seur'")
    n = see("Answer: ", 15)
    check("currencies are converted", n and "€" in n[0] or n and "EUR" in n[0], n)
    leave()


def t_addon():
    open_page("Extensions")
    if see("Dark Reader", 1):
        tap("Dark Reader"); tap("Remove"); time.sleep(2)
    f = see("Search the store"); sh("input tap %d %d" % f[1:]); time.sleep(.6); sh("input text 'dark%sreader'"); time.sleep(2.5); hide()
    n = see("Dark Reader", 10); check("the store is searched", n, n and n[0][:60]); scroll_to("Dark Reader"); tap("Dark Reader")
    check("it says what an extension may do", see("Add Dark Reader?", 25) and see("• Read and change everything", 1))
    tap_exact("Add")
    # Its welcome page may come at once, and its name then stands in the bar or the pill.
    end, added = time.time() + 25, False
    while not added and time.time() < end:
        added = any(t[0].startswith("Dark Reader is added") or t[0].lower().startswith("darkreader") for t in names())
    check("it is added", added)
    time.sleep(1); leave(); time.sleep(1)
    tap("Page menu"); tap("More for this page")
    check("its button is with the page", see("Dark Reader"))
    tap("Dark Reader"); time.sleep(4)
    check("... and opens its window", any(t[0] in ("On", "Off", "Filter", "More", "Brightness") for t in names()), [t[0] for t in names()][:10])
    leave()
    open_page("Extensions"); tap("Dark Reader"); tap("Remove"); time.sleep(2)
    check("it is removed", not any(t[0].startswith("Dark Reader, 4") for t in names()))
    leave()


def t_float():
    go("/video"); time.sleep(1); sh("input tap %d %d" % (W / 2, H * .5))
    check("a video fills the screen", heard("playing", 10)); time.sleep(1.5)
    sh("input keyevent HOME"); time.sleep(2)
    said.clear(); a = heard("at=", 3); time.sleep(1.2); said.clear(); b = heard("at=", 3)
    check("leaving the app, it goes on in a small window", a and b and a != b and int(b.split()[-1]) < W / D * .8, (a, b))
    sh("am start -n %s/browser.constellations.MainActivity" % APP); time.sleep(1.5); back(); time.sleep(.8)


def t_error():
    go("http://127.0.0.1:1/")
    check("a site that isn't there: our own page", see("Try again", 8))
    go("https://expired.badssl.com/")
    n = see("This connection isn’t safe", 12)
    check("a false certificate is not opened", n)


def t_again():
    go("/two")
    time.sleep(1.5)
    before = see("Open the trail")
    # As when Android wants the memory: the page's process goes, the app stays. Needs a simulated phone (root).
    adb("root"); time.sleep(1.5); adb("wait-for-device"); adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT)
    pids = [l.split()[0] for l in sh("ps -A -o PID,NAME").splitlines() if APP + ":" in l and re.search("tab|solated", l) and "zygote" not in l]
    app = sh("pidof " + APP).split()
    hits.clear()
    sh("kill -9 " + " ".join(pids or ["0"]))
    time.sleep(3)
    check("a page whose process was ended comes back", pids and see("Two", 8) and sh("pidof " + APP).split() == app, len(pids))
    sh("input keyevent HOME"); time.sleep(1.5)
    sh("am force-stop " + APP)
    sh("am start -W -n %s/browser.constellations.MainActivity" % APP)
    after = see("Open the trail", 8)
    check("after a restart the tabs are there", before and after and before[0] == after[0], (before, after))
    check("... and the page", see("Two", 10))


def renew(part):
    """The app replaces itself by a newer version. UP is a folder with old.apk, new.apk (0.0.11) and foreign.apk (0.0.11 with
    another key), built with -Preleases=http://127.0.0.1:<port>/releases (README). Leaves the version it began with."""
    up = os.environ.get("UP")
    if REAL or not up:
        return print("     left out: it needs a simulated phone and UP")
    version = lambda: re.search(r"versionName=(\S+)", sh("dumpsys package " + APP))[1]
    start = lambda: sh("am start -W -n %s/browser.constellations.MainActivity" % APP)
    read = lambda n: open(os.path.join(up, n), "rb").read()
    new, foreign = read("new.apk"), read("foreign.apk")

    def release(data, sha=None):
        FILES["/new.apk"] = (data, "application/vnd.android.package-archive")
        FILES["/releases"] = (json.dumps([{"tag_name": "android-v0.0.11", "draft": False, "assets": [{"browser_download_url": BASE + "/new.apk", "size": len(data), "digest": "sha256:" + (sha or hashlib.sha256(data).hexdigest())}]}]).encode(), "application/json")

    def begin(allowed=True):
        adb("install", "-r", "-d", os.path.join(up, "old.apk")); sh("appops set %s REQUEST_INSTALL_PACKAGES %s" % (APP, "allow" if allowed else "deny")); sh("run-as %s rm -rf cache/update" % APP)
        start(); time.sleep(3)

    sh("cmd statusbar collapse")

    def by_hand():
        open_page("About"); tap("Look for a new version"); return see("Version 0.0.11 is there", 10)

    def night():
        """The daily job, as if the phone had been left alone."""
        hits.clear(); sh("cmd jobscheduler run -f %s 7" % APP)

    release(new); adb("install", "-r", "-d", os.path.join(up, "old.apk")); was = version(); told = lambda: "Version 0.0.11 is installed" in sh("dumpsys notification --noredact")
    if part == 1:
        begin(False)
        job = sh("dumpsys jobscheduler " + APP)
        check("the daily look is planned for an unused phone on Wi-Fi", "Updates$Renew" in job and "IDLE" in job and re.search("NOT_METERED|UNMETERED", job))
        check("without Android's leave the app says so", by_hand() and see("Go there"))
        tap("Go there"); time.sleep(1.5); check("... and leads there", "ManageExternalSources" in sh("dumpsys window | grep mCurrentFocus") or see("Allow from this source", 4) or see("Install unknown apps", 2)); back(); time.sleep(1); leave()
        release(new, "0" * 64); begin(); by_hand(); tap("Install"); check("a damaged file is refused", see("The file is not right", 40) and version() == was)
        leave(); release(foreign); by_hand(); tap("Install"); check("a file with another key is refused", see("The file is not right", 40) and version() == was)
        leave(); release(new); go("/tall"); by_hand(); tap("Install")
        end = time.time() + 50
        while version() == was and time.time() < end:
            time.sleep(1)
        check("the new version is installed without a question", version() == "0.0.11", version())
        time.sleep(1.5)
        with Ear() as ear: start(); check("it says so at its next start", ear.hears("Updated to version 0.0.11", 12))
        check("... with the tabs that were open", wake() and see("Open the trail"))
        check("... and the fetched file is gone", "apk" not in sh("run-as %s ls cache/update" % APP))
    if part == 2:
        # Asked for while it is on its way already, begun by itself. The server stops half way for a while.
        begin(); wake(); fetched.clear(); FILES["/new.apk waits"] = 70; night()
        end = time.time() + 12
        while "/new.apk" not in fetched and time.time() < end:
            time.sleep(.3)
        going = "/new.apk" in fetched; asked = by_hand(); tap("Install")
        half = "%d of %d MB" % ((len(new) // 2 + 500000) // 1000000, (len(new) + 500000) // 1000000)
        check("asked for while it is being fetched: it waits for that and says how far it is", going and asked and see("Fetching version 0.0.11", 8) and see(half, 4) and see("50 percent", 2), (going, asked, half, [n[0] for n in names()][:8]))
        picture("renew-half"); inside = False; end = time.time() + 90
        while not inside and version() == was and time.time() < end:
            inside = any(n[0] == "Installing version 0.0.11" for n in names())
        check("... says that it is being installed", inside)
        with Ear() as ear:
            while version() == was and time.time() < end: time.sleep(.3)
            opened = ear.hears("Updated to version 0.0.11", 12)
        check("... and installs it, fetched once", version() == "0.0.11" and fetched.count("/new.apk") == 1, (version(), fetched)); del FILES["/new.apk waits"]
        if int(sh("getprop ro.build.version.sdk")) >= 37:  # older ones leave it closed
            check("Android opens the app again, and it says so", opened)
        # Left while it is being fetched: a notification says when it is there.
        time.sleep(3); begin(); FILES["/new.apk waits"] = 40; by_hand(); tap("Install"); check("asked again, and left meanwhile", see("Fetching version 0.0.11", 8)); sh("input keyevent HOME")
        end = time.time() + 80
        while version() == was and time.time() < end:
            time.sleep(1)
        del FILES["/new.apk waits"]; time.sleep(3)
        check("... a notification says that it is there", told()); sh("cmd statusbar expand-notifications"); time.sleep(1.5); picture("renew-told")
        n = see("Version 0.0.11 is installed", 3)
        with Ear() as ear:
            if n: sh("input tap %d %d" % n[1:])
            check("... and opens it", n and ear.hears("Updated to version 0.0.11", 12))
        time.sleep(1); check("... and is gone then", not told()); sh("cmd statusbar collapse")
    if part == 3:
        # By itself.
        begin(); night(); time.sleep(12); check("nothing is installed while the app is in front", version() == was and "/new.apk" in hits, hits)
        sh("input keyevent HOME"); time.sleep(35); night()  # Android lets an app renew itself silently once in 30 seconds
        end = time.time() + 30
        while version() == was and time.time() < end:
            time.sleep(1)
        check("left alone, it renews itself", version() == "0.0.11" and "/new.apk" not in hits, (version(), hits))
        time.sleep(3); check("... without a notification", not told()); start(); time.sleep(2)
        begin(); go("/two"); trail_open(); tap("Private tabs"); time.sleep(1.2); back(); time.sleep(1); sh("input keyevent HOME"); time.sleep(1); night(); time.sleep(12)
        check("not while a private tab is open", version() == was and "/new.apk" in hits, (version(), hits))
    adb("install", "-r", "-d", os.path.join(up, "old.apk")); [FILES.pop(k, None) for k in ("/releases", "/new.apk", "/new.apk waits")]


def t_renew():
    renew(1)


def t_renew_bar():
    renew(2)


def t_renew_alone():
    renew(3)


def t_upgrade():
    """From UP/old.apk to UP/new.apk by hand: tabs, a sign-in on a site, a kept password and settings are still there."""
    up = os.environ.get("UP")
    if REAL or not up:
        return print("     left out: it needs a simulated phone and UP")
    PAGES["/sign"] = "<h1>Sign</h1><script>const a=document.cookie+'|'+localStorage.seat+'|';if(location.search){document.cookie='sign=7;path=/;max-age=999999';localStorage.seat='8'}say('was '+a)</script>"
    start = lambda: sh("am start -W -n %s/browser.constellations.MainActivity" % APP)
    files = lambda: set(sh("run-as %s ls files shared_prefs" % APP).split())
    def open_tabs():
        """The tabs as the app keeps them: [(number, address)]. An empty address is a new tab."""
        sh("input keyevent HOME"); time.sleep(2)
        return [(t.get("id"), t.get("url", "")) for t in json.loads(sh("run-as %s cat files/tabs.json" % APP))["open"]]
    sh("am force-stop " + APP); adb("uninstall", APP); adb("install", os.path.join(up, "old.apk")); sh("pm grant %s android.permission.POST_NOTIFICATIONS" % APP)
    sh("locksettings set-pin 1111")
    try:
        go("/sign?in"); heard("was "); time.sleep(1)
        go("/login"); f = see("Enter"); sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); time.sleep(1); sh("input text captain")
        sh("input keyevent TAB"); time.sleep(.4); sh("input text s3cret-Star"); time.sleep(.4); sh("input keyevent ENTER"); kept = see("Keep this password?", 8); tap("Save"); see("Saved", 12); time.sleep(2.5)
        # A busy simulator can mix up the letters: what counts is that the new one gives back what the old one was given.
        sent = re.search(r"^sent name=(\w+)&word=(\S+)$", "\n".join(said), re.M); check("a login is typed into the old one", sent, said)
        go("/two"); go("/tall"); time.sleep(2); made = open_tabs()
        # A plain restart of the old one: by default the app begins with a new tab beside those that were open.
        sh("am force-stop " + APP); start(); see("Open the trail", 15); before = open_tabs(); had = files()
        check("the old one, started again, keeps its tabs", len(made) >= 4 and [t for t in before if t[1]] == [t for t in made if t[1]], (made, before))
        # Begun by a link from another app, and that is how Android remembers it when the new one is there.
        sh("am force-stop " + APP); go("/ground?246"); time.sleep(2); before = open_tabs()
        said_by = adb("install", "-r", os.path.join(up, "new.apk"), out=True)
        check("the new one installs over the old one", "Success" in said_by, said_by[-200:])
        start(); see("Open the trail", 15); after = open_tabs(); start()
        check("a link that is open already, opened again: shown, not opened twice", after and (sh("am force-stop " + APP), go("/ground?246"), time.sleep(2), open_tabs() == before)[-1]); start()
        sh("am force-stop " + APP); go("/ground?135"); time.sleep(2); check("a new link opens a tab of its own", len(open_tabs()) == len(before) + 1); start()
        check("the same tabs are open, no more and no fewer", after == before, (before, after))
        check("no file of the old one is gone", had <= files(), had - files())
        go("/sign"); check("still signed in on the site, and its own store is there", heard("was sign=7|8|") or any("sign=7" in x and "|8|" in x for x in said), said)
        open_page("Passwords"); check("the kept password is in the list", kept and see("127.0.0.1", 6), kept); leave()
        go("/login"); time.sleep(1); f = see("Enter"); sh("input tap %d %d" % (W * .4, f[2] - 180 * D)); tap("Fill with fingerprint", 8); time.sleep(2); sh("input text 1111"); sh("input keyevent ENTER")
        check("... and still opens with the screen lock, the same name and password", sent and heard("word=%s name=%s" % (sent[2], sent[1]), 10) == "word=%s name=%s" % (sent[2], sent[1]), (sent and sent[0], said[-2:])); time.sleep(1); back()
        sh("am force-stop " + APP); start(); check("and it starts a second time", see("Open the trail", 15))
    finally:
        sh("locksettings clear --old 1111")


TESTS = {k[2:]: v for k, v in list(globals().items()) if k.startswith("t_")}

if __name__ == "__main__":
    ThreadingHTTPServer.allow_reuse_address = True
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    adb("reverse", "tcp:%d" % PORT, "tcp:%d" % PORT)
    REAL = "1" not in (sh("getprop ro.kernel.qemu").strip(), sh("getprop ro.boot.qemu").strip())
    W, H = map(int, re.findall(r"(\d+)x(\d+)", sh("wm size"))[-1])
    D = int(re.findall(r"\d+", sh("wm density"))[-1]) / 160
    adb("logcat", "-c")
    if not REAL:  # a real phone's settings are left alone
        sh("settings put secure immersive_mode_confirmations confirmed")  # Android's own hint would lie on top
        sh("pm grant %s android.permission.POST_NOTIFICATIONS" % APP)  # its question would lie on top as well
        sh("cmd window user-rotation lock 0")  # a run that was cut off may have left it on its side
        sh("rm -f /sdcard/Download/*.part")
    sh("am force-stop %s; run-as %s rm -f files/tabs.json" % (APP, APP))  # an empty trail; only a debug build allows it
    go("/two")
    check("the app starts with a page", see("Two", 15))
    for name in sys.argv[1:] or TESTS:
        start = time.time()
        print("== " + name)
        if not REAL and "ROTATION_0" not in sh("dumpsys window displays | grep mCurrentRotation"):
            print("   (the phone lay on its side)"); turn(0)  # seen 2 Jan 2027: it went back by itself after a test had put it upright
        try:
            TESTS[name]()
        except Exception as e:  # one broken test must not hide the others
            check(name + " ran", False, repr(e))
        print("   %.0f s" % (time.time() - start))
    bad = [l for l in adb("logcat", "-d", out=True).splitlines() if "Process: " + APP in l and "AndroidRuntime" in l or "ANR in " + APP in l]
    check("the app never fell over", not bad, bad[:3] if bad else "")
    print("SUMMARY %d / %d" % (sum(results), len(results)))
    sys.exit(results.count(False) > 0)
