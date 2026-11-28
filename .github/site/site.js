/* Backline's download site (.github/site, put on GitHub Pages by .github/publish_site.py). The demo songs, the
   classic mini player that plays them, the try-it loop panel, the downloads with their install steps, the screens.
   window.SITE (filled in by publish_site.py) lists the files: { files: { name: { path, size } } }. */
/* Shared by the four download-page ideas: the words, the demo song and what the visualizers read from it.
   BL.play() / BL.pause() / BL.toggle(), BL.bands(n) -> n levels 0..1 (low to high), BL.scope(n) -> n samples -1..1,
   BL.time / BL.dur, BL.seek(t), BL.rate(r) (speed, pitch kept), BL.on(fn) (play/pause/time changes),
   BL.peaks(n) -> Promise of n wave heights 0..1 for the whole clip. Before you press play the bars idle gently. */
window.BL = (() => {
  const C = {
    name: 'Backline',
    line: 'A music player made for practicing.',
    sub: 'Play your own songs and YouTube. Loop the hard part, slow it down, change the key, count yourself in, and record yourself playing along.',
    features: [
      ['Loop the hard part', 'Mark A and B on the waveform and it plays that bit over and over. Name your loops and come back to them.'],
      ['Slow it down', 'Take it down to half speed or slower without the pitch dropping, then bring it back up as you get it.'],
      ['Change the key', 'Move the song up or down by half steps to practice it where you play it.'],
      ['Count off and metronome', 'Backline finds the song\'s tempo, counts you in before the loop, and keeps a click going if you want one.'],
      ['Record yourself', 'Play along, then listen back to you and the song together.'],
      ['Looks and visuals', 'Studio, Classic, Hardware and Ambient looks, old Winamp skins, and visualizers.'],
    ],
    phone: 'On your phone: search YouTube or paste a link, and the song goes straight into the same practice tools.',
    // songs to try it on: Kevin MacLeod (incompetech.com), CC BY 4.0, a minute or so of each
    songs: [
      { title: 'Bossa Antigua', artist: 'Kevin MacLeod', file: 'songs/bossa.mp3', len: 72, style: 'Bossa nova' },
      { title: 'Backbay Lounge', artist: 'Kevin MacLeod', file: 'songs/lounge.mp3', len: 72, style: 'Jazz' },
      { title: 'Funkorama', artist: 'Kevin MacLeod', file: 'songs/funk.mp3', len: 72, style: 'Funk' },
      { title: 'Hot Swing', artist: 'Kevin MacLeod', file: 'songs/swing.mp3', len: 50, style: 'Swing' },
    ],
    credit: 'Songs: "Bossa Antigua", "Backbay Lounge", "Funkorama" and "Hot Swing" by Kevin MacLeod (incompetech.com), licensed under Creative Commons: By Attribution 4.0.',
  };

  let audio = null, ctx = null, an = null, freq = null, wave = null, playing = false, speed = 1, cur = 0;
  const subs = new Set();
  const emit = () => subs.forEach((f) => { try { f(); } catch (e) {} });

  function ensure() {
    if (audio) return;
    audio = new Audio(C.songs[cur].file);
    audio.loop = true;
    audio.preload = 'auto';
    audio.preservesPitch = true; audio.mozPreservesPitch = true; audio.webkitPreservesPitch = true;
    audio.addEventListener('play', () => { playing = true; emit(); try { if (parent !== window) parent.postMessage('bl-play', '*'); } catch (e) {} });
    audio.addEventListener('pause', () => { playing = false; emit(); });
    audio.addEventListener('timeupdate', emit);
  }
  function graph() {
    if (ctx) return;
    try {
      ctx = new (window.AudioContext || window.webkitAudioContext)();
      const src = ctx.createMediaElementSource(audio);
      an = ctx.createAnalyser();
      an.fftSize = 2048;
      an.smoothingTimeConstant = 0.7;
      src.connect(an);
      an.connect(ctx.destination);
      freq = new Uint8Array(an.frequencyBinCount);
      wave = new Uint8Array(an.fftSize);
    } catch (e) { an = null; }
  }
  async function play() {
    ensure(); graph();
    try { if (ctx && ctx.state === 'suspended') await ctx.resume(); } catch (e) {}
    try { await audio.play(); } catch (e) {}
  }
  function pause() { if (audio) audio.pause(); }
  // (in the review sheet only one idea plays at a time: the sheet asks the others to stop)
  window.addEventListener('message', (e) => { if (e.data === 'bl-pause') pause(); });
  function toggle() { (!audio || audio.paused) ? play() : pause(); }
  function stop() { if (audio) { audio.pause(); audio.currentTime = 0; emit(); } }
  function seek(t) { ensure(); audio.currentTime = Math.max(0, Math.min(t, (audio.duration || C.songs[cur].len) - 0.05)); emit(); }
  // another song: plays at once if one was playing (or `go`)
  function pick(i, go) {
    i = ((i % C.songs.length) + C.songs.length) % C.songs.length;
    const was = playing || go;
    cur = i; ensure();
    audio.src = C.songs[i].file; audio.playbackRate = speed;
    audio.preservesPitch = true; audio.mozPreservesPitch = true; audio.webkitPreservesPitch = true;
    emit();
    if (was) play();
  }
  function rate(r) { speed = r; ensure(); audio.playbackRate = r; emit(); }

  // idle bars: a slow, quiet made-up spectrum so the page looks alive before anything plays
  const idle = (i, n, t) => {
    const x = i / n;
    const base = 0.55 * Math.exp(-x * 2.4) + 0.12;
    const wob = 0.5 + 0.5 * Math.sin(t * 1.7 + i * 0.55) * Math.sin(t * 0.63 + i * 0.21);
    return Math.max(0, Math.min(1, base * (0.45 + 0.55 * wob)));
  };
  const lastB = {};
  function bands(n) {
    const out = new Array(n);
    const t = performance.now() / 1000;
    if (an && playing) {
      an.getByteFrequencyData(freq);
      const bins = freq.length, lo = 2, hi = Math.floor(bins * 0.72);
      for (let i = 0; i < n; i++) {
        const a = Math.floor(lo * Math.pow(hi / lo, i / n)), b = Math.max(a + 1, Math.floor(lo * Math.pow(hi / lo, (i + 1) / n)));
        let m = 0;
        for (let k = a; k < b; k++) m = Math.max(m, freq[k]);
        out[i] = Math.pow(m / 255, 1.4) * (0.85 + 0.35 * i / n);
      }
    } else {
      for (let i = 0; i < n; i++) out[i] = idle(i, n, t) * (playing ? 1 : 0.6);
    }
    // falling slowly, like a real meter
    const prev = lastB[n] || new Array(n).fill(0);
    for (let i = 0; i < n; i++) out[i] = Math.min(1, Math.max(out[i], prev[i] - 0.035));
    lastB[n] = out;
    return out;
  }
  function scope(n) {
    const out = new Array(n);
    if (an && playing) {
      an.getByteTimeDomainData(wave);
      let s = 0;
      for (let k = 1; k < wave.length / 2; k++) if (wave[k - 1] < 128 && wave[k] >= 128) { s = k; break; }
      for (let i = 0; i < n; i++) out[i] = (wave[(s + Math.floor(i * (wave.length / 2) / n)) % wave.length] - 128) / 128;
    } else {
      const t = performance.now() / 1000;
      for (let i = 0; i < n; i++) out[i] = 0.08 * Math.sin(i * 0.13 + t * 3) * Math.sin(i * 0.031 + t);
    }
    return out;
  }
  const peaksP = {};
  function peaks(n, which) {
    const f = C.songs[which == null ? cur : which].file;
    if (!peaksP[f]) {
      peaksP[f] = fetch(f).then((r) => r.arrayBuffer()).then((buf) => {
        const oc = new (window.OfflineAudioContext || window.webkitOfflineAudioContext)(1, 44100, 44100);
        return new Promise((ok, no) => oc.decodeAudioData(buf, ok, no));
      }).then((ab) => ab.getChannelData(0)).catch(() => null);
    }
    return peaksP[f].then((d) => {
      const out = new Array(n).fill(0);
      if (!d) { for (let i = 0; i < n; i++) out[i] = 0.35 + 0.3 * Math.abs(Math.sin(i * 0.37) * Math.sin(i * 0.051)); return out; }
      const step = Math.floor(d.length / n);
      let top = 0;
      for (let i = 0; i < n; i++) {
        let m = 0;
        for (let k = i * step; k < (i + 1) * step; k += 16) { const v = Math.abs(d[k]); if (v > m) m = v; }
        out[i] = m; if (m > top) top = m;
      }
      return out.map((v) => v / (top || 1));
    });
  }
  // the visitor's device, from what their browser says it is (to mark its download)
  function device() { const ua = navigator.userAgent; return /iPhone|iPad|iPod/.test(ua) ? 'iPhone' : /Android/.test(ua) ? 'Android' : /Macintosh|Mac OS X/.test(ua) ? 'Mac' : /Windows/.test(ua) ? 'Windows' : ''; }
  const fmt = (s) => { s = Math.max(0, Math.floor(s)); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0'); };

  // 7-segment digits on a canvas (the LCD time): ctx, text like "1:07", x, y, digit height, lit colour, unlit colour
  const SEG = { '0': 'abcdef', '1': 'bc', '2': 'abged', '3': 'abgcd', '4': 'fgbc', '5': 'afgcd', '6': 'afgedc', '7': 'abc', '8': 'abcdefg', '9': 'abcdfg', '-': 'g', ' ': '' };
  function digits(g, text, x, y, h, on, off) {
    const w = h * 0.55, th = Math.max(2, h * 0.12), gap = th * 0.25;
    const segs = {
      a: [gap, 0, w - 2 * gap, th], d: [gap, h - th, w - 2 * gap, th], g: [gap, h / 2 - th / 2, w - 2 * gap, th],
      f: [0, gap, th, h / 2 - gap * 2], b: [w - th, gap, th, h / 2 - gap * 2],
      e: [0, h / 2 + gap, th, h / 2 - gap * 2], c: [w - th, h / 2 + gap, th, h / 2 - gap * 2],
    };
    let cx = x;
    for (const ch of text) {
      if (ch === ':') {
        g.fillStyle = on;
        g.fillRect(cx + th * 0.3, y + h * 0.28, th, th);
        g.fillRect(cx + th * 0.3, y + h * 0.62, th, th);
        cx += th * 2.2;
        continue;
      }
      const lit = SEG[ch] || '';
      for (const k of 'abcdefg') {
        const [sx, sy, sw, sh] = segs[k];
        const col = lit.includes(k) ? on : off;
        if (col) { g.fillStyle = col; g.fillRect(cx + sx, y + sy, sw, sh); }
      }
      cx += w + th * 1.4;
    }
    return cx - x;
  }

  // a canvas kept sharp at the screen's pixel density; draw(g, w, h) each frame while it's on screen
  function canvas(el, draw) {
    const g = el.getContext('2d');
    let vis = true;
    try { new IntersectionObserver((e) => { vis = e[0].isIntersecting; }).observe(el); } catch (e) {}
    const reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
    function frame() {
      if (vis) {
        const r = el.getBoundingClientRect(), d = window.devicePixelRatio || 1;
        const W = Math.max(1, Math.round(r.width * d)), H = Math.max(1, Math.round(r.height * d));
        if (el.width !== W || el.height !== H) { el.width = W; el.height = H; }
        g.setTransform(d, 0, 0, d, 0, 0);
        g.clearRect(0, 0, r.width, r.height);
        draw(g, r.width, r.height);
      }
      if (!reduce || playing) requestAnimationFrame(frame); else setTimeout(() => requestAnimationFrame(frame), 500);
    }
    requestAnimationFrame(frame);
  }

  return {
    C, play, pause, toggle, stop, seek, rate, pick, bands, scope, peaks, fmt, digits, canvas, device,
    on: (f) => { subs.add(f); return () => subs.delete(f); },
    get playing() { return playing; },
    get time() { return audio ? audio.currentTime : 0; },
    get dur() { return (audio && audio.duration) || C.songs[cur].len; },
    get cur() { return cur; },
    get song() { return C.songs[cur]; },
    get speed() { return speed; },
  };
})();

/* The working pieces the pages share (after common.js):
   BLMini(el, {playlist}) - Backline's classic mini player, scaled to el's width, with its playlist of songs to try.
   BLTry(el)              - try it: the song's waveform, drag A and B, speed that keeps the pitch, song chips. */
(() => {
  const C = BL.C;
  const h = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const css = (id, text) => { if (document.getElementById(id)) return; const s = document.createElement('style'); s.id = id; s.textContent = text; document.head.appendChild(s); };
  const reduce = () => window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;

  /* ---------------- the classic mini player ---------------- */
  css('bl-mini-css', `
.blm{width:100%}
.blm-fit{position:relative;width:100%}
.blm-mp{position:absolute;left:0;top:0;width:550px;height:232px;transform-origin:0 0;background:linear-gradient(#45474c,#2e3034);border:1px solid #0a0a0b;box-shadow:inset 1px 1px 0 #55585e,inset -1px -1px 0 #1b1c1f,0 24px 60px rgba(0,0,0,.5);user-select:none;-webkit-user-select:none;font-family:Silkscreen,"Courier New",monospace;color:#d7dbe0}
.blm-mp *{position:absolute;box-sizing:border-box}
.blm-bev{background:#0b0c0d;box-shadow:inset 1px 1px 0 #000,inset -1px -1px 0 #4a4d52}
.blm-name{left:228px;top:6px;width:94px;height:18px;background:#111214;font-size:12px;line-height:18px;text-align:center;letter-spacing:.12em}
.blm-m{left:10px;top:6px;width:18px;height:18px;border:1px solid #111;background:linear-gradient(#5a5d63,#36383c)}
.blm-m::after{content:"";position:absolute;left:4px;top:4px;width:8px;height:8px;border-top:2px solid #ddd;border-bottom:2px solid #ddd;box-sizing:border-box}
.blm-tb{top:7px;width:14px;height:14px;border:1px solid #111;background:linear-gradient(#5a5d63,#36383c)}
.blm-clut{left:20px;top:42px;width:16px;height:86px;background:#232428;color:#8d939b;font-size:9px;line-height:16px;text-align:center;writing-mode:vertical-lr;text-orientation:upright;letter-spacing:-2px;padding-top:6px}
.blm-time{left:40px;top:44px;width:170px;height:82px}
.blm-mq{left:216px;top:42px;width:320px;height:22px;overflow:hidden}
.blm-mq span{white-space:nowrap;font-size:12px;line-height:22px;left:0;top:0}
.blm-tag{top:82px;height:20px;font-size:12px;line-height:20px}
.blm-tag i,.blm-tag b{position:static;font-style:normal;font-weight:400}
.blm-tag i{background:#0b0c0d;box-shadow:inset 1px 1px 0 #000,inset -1px -1px 0 #4a4d52;padding:1px 5px}
.blm-tag b{padding:0 4px}
.blm-ms{left:425px;top:82px;width:111px;height:20px;font-size:11px;line-height:20px;display:flex;justify-content:space-around}
.blm-ms span{position:static;color:#3a3f45}.blm-ms .on{color:#d7dbe0}
.blm-sl{top:118px;height:20px;background:linear-gradient(#202124,#2c2e32);box-shadow:inset 1px 1px 0 #000,inset -1px -1px 0 #4a4d52;cursor:pointer}
.blm-th{top:-1px;width:30px;height:22px;background:linear-gradient(#6b6e74,#3c3e42);border:1px solid #111;box-shadow:inset 1px 1px 0 #8a8d93}
.blm-th::after{content:"";position:absolute;left:9px;top:5px;width:10px;height:10px;background:repeating-linear-gradient(90deg,#cfd3d8 0 2px,transparent 2px 4px)}
.blm-tog{top:118px;height:22px;width:44px;font-size:11px;line-height:20px;text-align:center;background:linear-gradient(#55585e,#34363a);border:1px solid #111;cursor:pointer}
.blm-tog::before,.blm-long::before{content:"";position:absolute;left:5px;top:8px;width:4px;height:4px;background:#25282c}
.blm-tog.on::before,.blm-long.on::before{background:#9fd3ff;box-shadow:0 0 6px #9fd3ff}
.blm-seek{left:30px;top:146px;width:498px;height:16px;background:#151618;box-shadow:inset 1px 1px 0 #000,inset -1px -1px 0 #4a4d52;cursor:pointer}
.blm-seek .blm-th{height:18px;width:56px}
.blm-btn{top:172px;width:46px;height:38px;background:linear-gradient(#5b5e64,#33353a);border:1px solid #0d0d0e;box-shadow:inset 1px 1px 0 #7b7e84;cursor:pointer}
.blm-btn:active,.blm-btn.on{background:linear-gradient(#2a2c30,#3f4146);box-shadow:inset 1px 1px 0 #000}
.blm-btn svg{left:50%;top:50%;transform:translate(-50%,-50%)}
.blm-long{top:180px;height:24px;font-size:11px;line-height:22px;text-align:center;background:linear-gradient(#55585e,#34363a);border:1px solid #111;cursor:pointer}
.blm-long::before{top:9px;left:6px}
.blm-star{left:500px;top:180px;font-size:16px;line-height:24px}
.blm-pl{margin-top:10px;background:linear-gradient(#3f4146,#2c2e32);border:1px solid #0a0a0b;box-shadow:inset 1px 1px 0 #55585e,inset -1px -1px 0 #1b1c1f,0 14px 40px rgba(0,0,0,.4);font-family:Silkscreen,"Courier New",monospace;color:#d7dbe0}
.blm-plt{display:flex;justify-content:center;align-items:center;height:24px}
.blm-plt span{background:#111214;font-size:11px;letter-spacing:.12em;padding:1px 10px}
.blm-plb{margin:0 10px;background:#0b0c0d;box-shadow:inset 1px 1px 0 #000,inset -1px -1px 0 #4a4d52}
.blm-row{display:flex;gap:10px;align-items:baseline;width:100%;padding:8px 12px;font:12px/1.3 Silkscreen,"Courier New",monospace;color:#c3c8ce;background:none;border:0;border-bottom:1px solid #1a1c1f;text-align:left;cursor:pointer}
.blm-row:hover,.blm-row:focus-visible{background:#1d3550;outline:none}
.blm-row.on{color:#fff;background:#24425f}
.blm-row .n{color:#8d939b;min-width:2ch}.blm-row .l{margin-left:auto;color:#8d939b}
.blm-plf{display:flex;justify-content:space-between;padding:6px 12px 8px;font-size:10px;color:#8d939b}
`);
  const ICON = {
    prev: '<svg width="18" height="14"><path d="M2 1v12M16 1L6 7l10 6z" fill="#e6e9ed" stroke="#e6e9ed" stroke-width="2"/></svg>',
    play: '<svg width="14" height="16"><path d="M1 1l12 7-12 7z" fill="#e6e9ed"/></svg>',
    pause: '<svg width="14" height="16"><path d="M1 1h4v14H1zM9 1h4v14H9z" fill="#e6e9ed"/></svg>',
    stop: '<svg width="14" height="14"><path d="M1 1h12v12H1z" fill="#e6e9ed"/></svg>',
    next: '<svg width="18" height="14"><path d="M16 1v12M2 1l10 6-10 6z" fill="#e6e9ed" stroke="#e6e9ed" stroke-width="2"/></svg>',
    eject: '<svg width="16" height="14"><path d="M8 1l7 7H1zM1 11h14v2H1z" fill="#e6e9ed"/></svg>',
  };
  window.BLMini = (el, opt) => {
    opt = opt || {};
    el.classList.add('blm');
    el.innerHTML = `<div class="blm-fit"><div class="blm-mp">
      <div class="blm-m"></div><div class="blm-name">BACKLINE</div>
      <div class="blm-tb" style="left:490px"></div><div class="blm-tb" style="left:508px"></div><div class="blm-tb" style="left:526px"></div>
      <div class="blm-bev" style="left:20px;top:42px;width:192px;height:86px"></div><div class="blm-clut">OAIDV</div>
      <canvas class="blm-time"></canvas>
      <div class="blm-mq blm-bev"><span></span></div>
      <div class="blm-tag" style="left:216px"><i>128</i><b>KBPS</b></div><div class="blm-tag" style="left:320px"><i>44</i><b>KHZ</b></div>
      <div class="blm-ms blm-bev"><span>MONO</span><span class="on">STEREO</span></div>
      <div class="blm-sl" style="left:216px;width:134px"><div class="blm-th" style="left:84px"></div></div>
      <div class="blm-sl" style="left:356px;width:74px"><div class="blm-th" style="left:22px"></div></div>
      <div class="blm-tog on" data-t style="left:440px">&nbsp;&nbsp;EQ</div><div class="blm-tog on" data-t style="left:490px">&nbsp;&nbsp;PL</div>
      <div class="blm-seek"><div class="blm-th" style="left:0"></div></div>
      <div class="blm-btn" data-k="prev" style="left:33px" title="Previous">${ICON.prev}</div>
      <div class="blm-btn" data-k="play" style="left:80px" title="Play">${ICON.play}</div>
      <div class="blm-btn" data-k="pause" style="left:127px" title="Pause">${ICON.pause}</div>
      <div class="blm-btn" data-k="stop" style="left:174px" title="Stop">${ICON.stop}</div>
      <div class="blm-btn" data-k="next" style="left:221px" title="Next">${ICON.next}</div>
      <div class="blm-btn" style="left:274px;width:40px" title="Open">${ICON.eject}</div>
      <div class="blm-long" data-t style="left:330px;width:90px">&nbsp;SHUFFLE</div><div class="blm-long on" data-t style="left:424px;width:56px">&nbsp;&nbsp;REP</div>
      <div class="blm-star">&#10022;</div></div></div>`;
    const fit = el.querySelector('.blm-fit'), mp = el.querySelector('.blm-mp'), mq = el.querySelector('.blm-mq span'), seekT = el.querySelector('.blm-seek .blm-th');
    const size = () => { const k = fit.clientWidth / 550; mp.style.transform = 'scale(' + k + ')'; fit.style.height = 232 * k + 'px'; };
    new ResizeObserver(size).observe(fit); size();
    let mqx = 0, mqFor = -1;
    const mqText = () => { const s = BL.song; const t = (s.artist + ' - ' + s.title + ' (' + BL.fmt(s.len) + ')  ×  ' + s.style + '  ×  ').toUpperCase(); mq.textContent = t + t; mqFor = BL.cur; };
    mqText();
    BL.canvas(el.querySelector('.blm-time'), (g, w0) => {
      const k = w0 / 170; g.scale(k, k);
      if (mqFor !== BL.cur) mqText();
      g.fillStyle = BL.playing ? '#e6e9ed' : '#4a4f55';
      g.beginPath(); g.moveTo(12, 14); g.lineTo(22, 20); g.lineTo(12, 26); g.fill();
      BL.digits(g, BL.fmt(BL.time).padStart(5, '0'), 50, 6, 32, '#e9edf2', 'rgba(233,237,242,.07)');
      g.font = '11px Silkscreen, monospace'; g.fillStyle = '#c8ccd2'; g.fillText('/' + BL.fmt(BL.dur), 118, 52);
      const b = BL.bands(19);
      for (let i = 0; i < b.length; i++) { const bh = Math.max(1, b[i] * 30), x = 8 + i * 5.4; g.fillStyle = '#9aa1a9'; g.fillRect(x, 78 - bh, 4, bh); g.fillStyle = '#e9edf2'; g.fillRect(x, 78 - bh, 4, 1.5); }
      if (!reduce()) { mqx -= BL.playing ? 0.6 : 0.3; const half = mq.scrollWidth / 2; if (half && -mqx > half) mqx += half; mq.style.transform = 'translateX(' + mqx + 'px)'; }
      seekT.style.left = (BL.time / BL.dur) * 442 + 'px';
    });
    const act = { play: () => BL.play(), pause: () => BL.pause(), stop: () => BL.stop(), prev: () => (BL.time > 3 ? BL.seek(0) : BL.pick(BL.cur - 1)), next: () => BL.pick(BL.cur + 1) };
    el.querySelectorAll('[data-k]').forEach((b) => b.addEventListener('click', () => { act[b.dataset.k](); if (opt.onPress) opt.onPress(); }));
    el.querySelectorAll('[data-t]').forEach((b) => b.addEventListener('click', () => b.classList.toggle('on')));
    el.querySelector('.blm-seek').addEventListener('click', (e) => { const r = e.currentTarget.getBoundingClientRect(); BL.seek((e.clientX - r.left) / r.width * BL.dur); });
    if (opt.playlist) {
      const pl = h('div', 'blm-pl'); const t = h('div', 'blm-plt'); t.appendChild(h('span', '', 'PLAYLIST: SONGS TO TRY'));
      const body = h('div', 'blm-plb'); const rows = [];
      C.songs.forEach((s, i) => {
        const r = h('button', 'blm-row'); r.type = 'button';
        r.append(h('span', 'n', (i + 1) + '.'), h('span', '', (s.artist + ' - ' + s.title).toUpperCase()), h('span', 'l', BL.fmt(s.len)));
        r.addEventListener('click', () => { BL.pick(i, true); if (opt.onPress) opt.onPress(); });
        body.appendChild(r); rows.push(r);
      });
      const f = h('div', 'blm-plf'); f.append(h('span', '', 'TAP A SONG TO PLAY IT'), h('span', '', C.songs.length + ' SONGS'));
      pl.append(t, body, f); el.appendChild(pl);
      const paint = () => rows.forEach((r, i) => r.classList.toggle('on', i === BL.cur));
      BL.on(paint); paint();
    }
  };

  /* ---------------- try it: loop, speed, songs ---------------- */
  css('bl-try-css', `
.blt{display:grid;gap:12px}
.blt-songs{display:flex;gap:6px;flex-wrap:wrap}
.blt-chip{border:0;background:var(--chip);color:var(--fg);font:600 14px/1 var(--body,system-ui);padding:9px 13px;cursor:pointer;border-radius:var(--rad,0)}
.blt-chip[aria-pressed="true"]{background:var(--fg);color:var(--panel)}
.blt-chip:focus-visible,.blt-play:focus-visible{outline:3px solid var(--loop);outline-offset:2px}
.blt-wb{position:relative;height:170px;touch-action:none;cursor:crosshair}
.blt-wb canvas{width:100%;height:100%;display:block}
.blt-h{position:absolute;top:0;bottom:0;width:30px;margin-left:-15px;cursor:ew-resize;display:flex;justify-content:center;touch-action:none}
.blt-h::before{content:"";width:2px;background:var(--loop)}
.blt-h span{position:absolute;top:-2px;background:var(--loop);color:#fff;font:600 12px/20px ui-monospace,monospace;padding:0 7px;white-space:nowrap}
.blt-ctrl{display:flex;gap:10px;flex-wrap:wrap;align-items:center}
.blt-play{width:52px;height:52px;border-radius:50%;border:0;background:var(--fg);color:var(--panel);cursor:pointer;display:grid;place-items:center;flex:none}
.blt-play svg{fill:currentColor}
.blt-lbl{font-size:13px;color:var(--fg2);margin-right:2px}
.blt-time{margin-left:auto;font:500 15px ui-monospace,monospace;font-variant-numeric:tabular-nums}
.blt-note{font-size:13px;color:var(--fg2);margin:0}
`);
  window.BLTry = (el) => {
    el.classList.add('blt');
    el.innerHTML = `<div class="blt-songs" role="group" aria-label="Song"></div>
      <div class="blt-wb"><canvas></canvas><div class="blt-h" data-h="A"><span>A</span></div><div class="blt-h" data-h="B"><span>B</span></div></div>
      <div class="blt-ctrl"><button class="blt-play" type="button" aria-label="Play"><svg width="16" height="18"><path d="M1 0l15 9-15 9z"/></svg></button>
        <span class="blt-lbl">Speed</span><span class="blt-spd" role="group" aria-label="Speed"></span><span class="blt-time">0:00</span></div>
      <p class="blt-note">Drag A and B over the part you want, pick a speed, press play. It loops, and slower doesn't make it lower.</p>`;
    const songs = el.querySelector('.blt-songs'), wb = el.querySelector('.blt-wb'), hA = el.querySelector('[data-h="A"]'), hB = el.querySelector('[data-h="B"]');
    const play = el.querySelector('.blt-play'), spd = el.querySelector('.blt-spd'), tme = el.querySelector('.blt-time');
    let A = 18, B = 30, peaks = null, peaksFor = -1;
    const load = () => { peaksFor = BL.cur; peaks = null; const want = BL.cur; BL.peaks(500, want).then((p) => { if (want === BL.cur) peaks = p; }); };
    const chips = C.songs.map((s, i) => { const b = h('button', 'blt-chip', s.style); b.type = 'button'; b.title = s.title; b.onclick = () => { BL.pick(i); A = Math.min(18, BL.song.len - 13); B = A + 12; place(); }; songs.appendChild(b); return b; });
    [0.5, 0.75, 1].forEach((r) => { const b = h('button', 'blt-chip', Math.round(r * 100) + '%'); b.type = 'button'; b.dataset.r = r; b.onclick = () => { BL.rate(r); paint(); }; spd.appendChild(b); spd.append(' '); });
    const place = () => { const d = BL.dur; hA.style.left = (A / d * 100) + '%'; hB.style.left = (B / d * 100) + '%'; hA.firstChild.textContent = 'A ' + BL.fmt(A); hB.firstChild.textContent = 'B ' + BL.fmt(B); };
    const paint = () => {
      chips.forEach((c, i) => c.setAttribute('aria-pressed', String(i === BL.cur)));
      spd.querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', String(Math.abs(parseFloat(b.dataset.r) - BL.speed) < 0.01)));
      if (play.dataset.on !== String(BL.playing)) {
        play.dataset.on = String(BL.playing);
        play.innerHTML = BL.playing ? '<svg width="16" height="18"><path d="M1 0h5v18H1zM10 0h5v18h-5z"/></svg>' : '<svg width="16" height="18"><path d="M1 0l15 9-15 9z"/></svg>';
        play.setAttribute('aria-label', BL.playing ? 'Pause' : 'Play');
      }
    };
    BL.on(paint); paint(); place(); load();
    BL.canvas(el.querySelector('canvas'), (g, w, hh) => {
      if (peaksFor !== BL.cur) { load(); place(); }
      const cs = getComputedStyle(el), wave = cs.getPropertyValue('--wave').trim() || '#888', loop = cs.getPropertyValue('--loop').trim() || '#e44', lbg = cs.getPropertyValue('--loopbg').trim() || 'rgba(228,68,47,.12)', fg = cs.getPropertyValue('--fg').trim() || '#fff';
      const d = BL.dur, ax = A / d * w, bx = B / d * w, mid = hh / 2 + 8, n = Math.floor(w / 3), px = BL.time / d * w;
      g.fillStyle = lbg; g.fillRect(ax, 0, bx - ax, hh);
      for (let i = 0; i < n; i++) {
        const v = peaks ? peaks[Math.floor(i / n * peaks.length)] : 0.15 + 0.1 * Math.abs(Math.sin(i * 0.3));
        const x = i * 3, y = Math.max(1, v * (hh / 2 - 16));
        g.fillStyle = x >= ax && x <= bx ? loop : (x < px ? fg : wave);
        g.fillRect(x, mid - y, 2, y * 2);
      }
      g.fillStyle = fg; g.fillRect(px, 18, 1.5, hh - 18);
      tme.textContent = BL.fmt(BL.time) + ' / ' + BL.fmt(d);
    });
    let drag = null;
    const at = (e) => { const r = wb.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * BL.dur; };
    [hA, hB].forEach((hd) => hd.addEventListener('pointerdown', (e) => { drag = hd.dataset.h; try { wb.setPointerCapture(e.pointerId); } catch (x) {} e.stopPropagation(); e.preventDefault(); }));
    wb.addEventListener('pointerdown', (e) => { if (!drag) BL.seek(at(e)); });
    wb.addEventListener('pointermove', (e) => { if (!drag) return; const t = at(e); if (drag === 'A') A = Math.min(t, B - 1); else B = Math.max(t, A + 1); place(); });
    const end = () => { drag = null; }; wb.addEventListener('pointerup', end); wb.addEventListener('pointercancel', end);
    let mine = false;
    setInterval(() => { if (mine && BL.playing && (BL.time >= B || BL.time < A - 0.25)) BL.seek(A); }, 60);
    play.onclick = () => { if (!BL.playing && (BL.time < A || BL.time > B)) BL.seek(A); mine = true; BL.toggle(); };
    // (the loop is this panel's: a page lets go of it when something else starts the song)
    el.release = () => { mine = false; };
  };

})();
