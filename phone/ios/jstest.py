# YouTube's challenge script, made from the yt-dlp the app carries and YouTube's current TV player, as yt-dlp makes
# it: python3 jstest.py <out.js> <yt-dlp.zip>. (A DIAG line says where an engine stops, if one does.)
import json, re, sys, urllib.request, zipfile
out, zp = sys.argv[1], sys.argv[2]
z = zipfile.ZipFile(zp)
lib = z.read("yt_dlp_ejs/yt/solver/lib.min.js").decode()
core = z.read("yt_dlp_ejs/yt/solver/core.min.js").decode()
ua = {"User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"}
get = lambda u: urllib.request.urlopen(urllib.request.Request(u, headers=ua), timeout=60).read().decode()
pid = re.search(r"player\\?/([0-9a-fA-F]{8})\\?/", get("https://www.youtube.com/iframe_api")).group(1)
player = get(f"https://www.youtube.com/s/player/{pid}/tv-player-ias.vflset/tv-player-ias.js")
data = {"type": "player", "player": player, "requests": [{"type": "n", "challenges": ["BdE-E7PXFI2Yxu1YI"]}, {"type": "sig", "challenges": ["".join(chr(i) for i in range(100))]}], "output_preprocessed": False}
nl = chr(10)
# (where the iPhone's engine stops, if it does: the function it couldn't read, around the place)
diag = r"""(function(){var F=Function;var W=function(){try{return F.apply(this,arguments)}catch(e){var b=String(arguments[arguments.length-1]);var L=b.split(String.fromCharCode(10));var n=(e.line||1)-3;var c=e.column||0;console.log('DIAG '+JSON.stringify({msg:String(e),len:b.length,lines:L.length,line:e.line,col:c,at:L.slice(Math.max(0,n-1),n+2).map(function(l){return l.length>500?l.slice(Math.max(0,c-250),c+250):l}),end:b.slice(-300)}));throw e}};W.prototype=F.prototype;globalThis.Function=W})();"""
open(out, "w", encoding="utf-8").write(diag + nl + lib + nl + "Object.assign(globalThis, lib);" + nl + core + nl + "console.log(JSON.stringify(jsc(" + json.dumps(data) + ")));" + nl)
print("challenge script:", pid, len(player), "chars of player")
