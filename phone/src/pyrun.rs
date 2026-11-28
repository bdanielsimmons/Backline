//! yt-dlp on an iPhone. An iPhone runs no programs but the app itself, so Python (the iPhone build its makers
//! publish, packed into the app by phone/ios/build_ios.sh) runs inside Backline, with yt-dlp in it; what yt-dlp prints
//! comes back line by line, as from the program Android runs, so `ytdlp` reads it the same way. YouTube's player code
//! (yt-dlp's challenges) is worked out by QuickJS inside the app too, the engine RustyPipe already brings, standing in
//! for the qjs program Android gives yt-dlp. yt-dlp itself comes with the app and is brought up to date from its GitHub
//! releases into the app's storage.

use crate::api;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: c_int = 0x2;
const RTLD_GLOBAL: c_int = 0x8;

struct Py {
    gil_ensure: unsafe extern "C" fn() -> c_int,
    gil_release: unsafe extern "C" fn(c_int),
    run: unsafe extern "C" fn(*const c_char) -> c_int,
}
// (the functions are Python's own, callable from any thread holding its lock)
unsafe impl Send for Py {}
unsafe impl Sync for Py {}

static PY: OnceLock<Result<Py, String>> = OnceLock::new();
/// One yt-dlp at a time (its printing goes through Python's one stdout).
static RUN: Mutex<()> = Mutex::new(());
/// yt-dlp was updated: the next run reads the new copy.
static FRESH: AtomicBool = AtomicBool::new(false);

/// The app's own folder (Backline.app).
fn bundle() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default()
}

fn dir() -> PathBuf {
    api::config_dir().join("yt-dlp")
}

/// The yt-dlp Python runs: the app's storage copy (updated), set up from the one the app brings.
fn zip() -> PathBuf {
    dir().join("yt-dlp.zip")
}

/// The copy the app brings put in place when there's none, or when the app brought a newer one than it has (a
/// version is its release's date, 2026.11.20).
fn place_ytdlp() -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir());
    let brought = bundle().join("python").join("yt-dlp.zip");
    let brought_v = std::fs::read_to_string(bundle().join("python").join("yt-dlp.version")).unwrap_or_default();
    let have_v = std::fs::read_to_string(dir().join("version.txt")).unwrap_or_default();
    if !zip().exists() || brought_v.trim() > have_v.trim() {
        std::fs::copy(&brought, zip()).map_err(|e| format!("couldn't set up yt-dlp: {}", e))?;
        let _ = std::fs::write(dir().join("version.txt"), brought_v.trim());
    }
    Ok(())
}

/// Python started (once): pointed at its files in the app, yt-dlp on its path, the helpers below loaded, its lock let
/// go so any thread can take it.
fn start() -> Result<Py, String> {
    let home = bundle().join("python");
    let lib = bundle().join("Frameworks").join("Python.framework").join("Python");
    if !lib.exists() || !home.join("lib").exists() {
        return Err("this copy of the app has no Python in it".to_string());
    }
    place_ytdlp()?;
    std::env::set_var("PYTHONHOME", &home);
    std::env::set_var("PYTHONPATH", zip());
    std::env::set_var("PYTHONDONTWRITEBYTECODE", "1");
    std::env::set_var("PYTHONIOENCODING", "utf-8");
    std::env::set_var("PYTHONEXECUTABLE", std::env::current_exe().unwrap_or_default());
    // (the certificates the downloads are checked against: an iPhone's own aren't open to OpenSSL)
    std::env::set_var("SSL_CERT_FILE", home.join("cacert.pem"));
    unsafe {
        let path = CString::new(lib.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let h = dlopen(path.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
        if h.is_null() {
            let why = if dlerror().is_null() { String::new() } else { CStr::from_ptr(dlerror()).to_string_lossy().into_owned() };
            return Err(format!("Python didn't load: {}", why));
        }
        let sym = |n: &str| -> Result<*mut c_void, String> {
            let c = CString::new(n).unwrap_or_default();
            let p = dlsym(h, c.as_ptr());
            if p.is_null() {
                Err(format!("Python has no {}", n))
            } else {
                Ok(p)
            }
        };
        // (without Python's own signal handlers: they're the app's)
        let init: unsafe extern "C" fn(c_int) = std::mem::transmute(sym("Py_InitializeEx")?);
        let save: unsafe extern "C" fn() -> *mut c_void = std::mem::transmute(sym("PyEval_SaveThread")?);
        let py = Py {
            gil_ensure: std::mem::transmute(sym("PyGILState_Ensure")?),
            gil_release: std::mem::transmute(sym("PyGILState_Release")?),
            run: std::mem::transmute(sym("PyRun_SimpleString")?),
        };
        let t0 = std::time::Instant::now();
        init(0);
        let exe: String = std::env::current_exe().unwrap_or_default().to_string_lossy().bytes().map(|b| format!("{:02x}", b)).collect();
        let boot = BOOT.replace("@EXE@", &exe).replace("@LINE@", &(line_cb as usize).to_string()).replace("@JS@", &(js_cb as usize).to_string());
        let boot = CString::new(boot).map_err(|e| e.to_string())?;
        let rc = (py.run)(boot.as_ptr());
        save();
        api::log(&format!("Python started in {:.1} s", t0.elapsed().as_secs_f32()));
        if rc != 0 {
            return Err("Python couldn't load yt-dlp's helper".to_string());
        }
        Ok(py)
    }
}

/// What a run collects: where its printed lines go as they come, all of them, and how it ended.
struct Sink {
    line: *mut (dyn FnMut(&str) + 'static),
    out: String,
    err: String,
    code: i32,
}
thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// yt-dlp run with these arguments, as the program would be: (its exit code, what it printed, its errors). Each line
/// it prints goes to `line` as it comes.
pub(crate) fn run(args: &[&str], line: &mut dyn FnMut(&str)) -> Result<(i32, String, String), String> {
    let py = PY.get_or_init(start).as_ref().map_err(|e| e.clone())?;
    let _g = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let argv = serde_json::to_string(args).map_err(|e| e.to_string())?;
    let hex: String = argv.bytes().map(|b| format!("{:02x}", b)).collect();
    let fresh = if FRESH.swap(false, Ordering::Relaxed) { "True" } else { "False" };
    let code = CString::new(format!("import _bl, json\n_bl.go(json.loads(bytes.fromhex('{}').decode()), {})\n", hex, fresh)).map_err(|e| e.to_string())?;
    // (the borrow lasts this call only: the sink is taken back before it returns)
    let ptr: *mut (dyn FnMut(&str) + '_) = line;
    let ptr: *mut (dyn FnMut(&str) + 'static) = unsafe { std::mem::transmute(ptr) };
    SINK.with(|s| *s.borrow_mut() = Some(Sink { line: ptr, out: String::new(), err: String::new(), code: -1 }));
    unsafe {
        let g = (py.gil_ensure)();
        let rc = (py.run)(code.as_ptr());
        (py.gil_release)(g);
        if rc != 0 {
            api::log("yt-dlp's run in Python failed");
        }
    }
    let s = SINK.with(|s| s.borrow_mut().take()).ok_or("yt-dlp's output was lost")?;
    Ok((s.code, s.out, s.err))
}

/// A line yt-dlp printed (1 its output, 2 its errors), or how it ended (9).
extern "C" fn line_cb(stream: c_int, text: *const c_char) {
    if text.is_null() {
        return;
    }
    let t = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    SINK.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            match stream {
                1 => {
                    let f = unsafe { &mut *s.line };
                    f(t.as_ref());
                    s.out.push_str(&t);
                    s.out.push('\n');
                }
                9 => s.code = t.trim().parse().unwrap_or(1),
                _ => {
                    s.err.push_str(&t);
                    s.err.push('\n');
                }
            }
        }
    });
}

/// The last answer `js_cb` gave (kept until Python has read it).
static JS_OUT: Mutex<Option<CString>> = Mutex::new(None);

/// yt-dlp's challenge script run by QuickJS: what it printed (one line of JSON), or an error marked as one.
extern "C" fn js_cb(code: *const c_char) -> *const c_char {
    let src = if code.is_null() { String::new() } else { unsafe { CStr::from_ptr(code) }.to_string_lossy().into_owned() };
    let t0 = std::time::Instant::now();
    // (on a thread of its own with room to go deep: YouTube's player code is big)
    let got = std::thread::Builder::new().stack_size(64 << 20).spawn(move || js_eval(&src)).ok().and_then(|h| h.join().ok()).unwrap_or_else(|| Err("the JavaScript engine stopped".to_string()));
    api::log(&format!("YouTube's challenges worked out in {:.1} s{}", t0.elapsed().as_secs_f32(), if got.is_err() { " (failed)" } else { "" }));
    let text = match got {
        Ok(s) => s,
        Err(e) => format!("BACKLINE-JS-ERROR:{}", e),
    };
    let c = CString::new(text.replace('\0', "")).unwrap_or_default();
    let mut slot = JS_OUT.lock().unwrap_or_else(|e| e.into_inner());
    *slot = Some(c);
    slot.as_ref().map(|c| c.as_ptr()).unwrap_or(std::ptr::null())
}

fn js_eval(src: &str) -> Result<String, String> {
    use rquickjs::prelude::{Coerced, Rest};
    use rquickjs::{Context, Function, Object, Runtime};
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_max_stack_size(48 << 20);
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    let out = std::rc::Rc::new(RefCell::new(String::new()));
    let o2 = out.clone();
    ctx.with(|ctx| -> Result<(), String> {
        let e = |e: rquickjs::Error| e.to_string();
        let console = Object::new(ctx.clone()).map_err(e)?;
        let log = Function::new(ctx.clone(), move |args: Rest<Coerced<String>>| {
            let mut o = o2.borrow_mut();
            o.push_str(&args.0.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(" "));
            o.push('\n');
        })
        .map_err(e)?;
        let quiet = Function::new(ctx.clone(), |_args: Rest<Coerced<String>>| {}).map_err(e)?;
        console.set("log", log.clone()).map_err(e)?;
        console.set("info", log.clone()).map_err(e)?;
        console.set("error", quiet.clone()).map_err(e)?;
        console.set("warn", quiet.clone()).map_err(e)?;
        console.set("debug", quiet).map_err(e)?;
        ctx.globals().set("console", console).map_err(e)?;
        ctx.globals().set("print", log).map_err(e)?;
        match ctx.eval::<(), _>(src) {
            Ok(()) => Ok(()),
            Err(rquickjs::Error::Exception) => {
                let v = ctx.catch();
                Err(v.as_exception().and_then(|x| x.message()).unwrap_or_else(|| format!("{:?}", v)))
            }
            Err(x) => Err(x.to_string()),
        }
    })?;
    let s = out.borrow().clone();
    Ok(s)
}

/// yt-dlp brought up to date from its GitHub releases (what happened). The new copy is read from the next run on.
pub(crate) fn update() -> Result<String, String> {
    let _ = place_ytdlp();
    let http = reqwest::blocking::Client::builder().user_agent("Backline").timeout(std::time::Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
    // (the newest release's own address says its version: .../releases/download/2026.11.20/yt-dlp, where GitHub's
    // first answer sends you)
    let latest = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";
    let once = reqwest::blocking::Client::builder().user_agent("Backline").redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let r = once.head(latest).send().map_err(|e| e.to_string())?;
    let at = r.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_string).ok_or("GitHub didn't say which yt-dlp is newest")?;
    let tag = at.split("/download/").nth(1).and_then(|t| t.split('/').next()).unwrap_or("").to_string();
    let _ = std::fs::write(dir().join(".checked"), "");
    let have = std::fs::read_to_string(dir().join("version.txt")).unwrap_or_default();
    if !tag.is_empty() && have.trim() == tag {
        return Ok(format!("yt-dlp is up to date ({})", tag));
    }
    let b = http.get(&at).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| e.to_string())?;
    if b.len() < 1_000_000 || !b.starts_with(b"#!") {
        return Err("the yt-dlp download looks incomplete".to_string());
    }
    let part = dir().join("yt-dlp.zip.part");
    std::fs::write(&part, &b).map_err(|e| e.to_string())?;
    {
        let _g = RUN.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::rename(&part, zip()).map_err(|e| e.to_string())?;
        let _ = std::fs::write(dir().join("version.txt"), &tag);
        FRESH.store(true, Ordering::Relaxed);
    }
    Ok(format!("Updated yt-dlp to {}", tag))
}

/// Python's side: `go` runs yt-dlp's own main with its printing sent back to the app, and the QuickJS that yt-dlp
/// knows (its "quickjs" runtime) answered by the app's QuickJS, not a program.
const BOOT: &str = r#"
import sys, types
# (the app itself: Python finds its binary modules beside it, in Frameworks/)
sys.executable = bytes.fromhex('@EXE@').decode()
_m = types.ModuleType('_bl')
sys.modules['_bl'] = _m
exec(r'''
import sys, io, ctypes, json
_LINE = ctypes.CFUNCTYPE(None, ctypes.c_int, ctypes.c_char_p)(@LINE@)
_JS = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_char_p)(@JS@)

class Out(io.TextIOBase):
    def __init__(self, n):
        self.n = n
        self.buf = ''
    def writable(self):
        return True
    def isatty(self):
        return False
    @property
    def encoding(self):
        return 'utf-8'
    def write(self, s):
        self.buf += s
        while '\n' in self.buf:
            l, self.buf = self.buf.split('\n', 1)
            _LINE(self.n, l.encode('utf-8', 'replace'))
        return len(s)
    def end(self):
        if self.buf:
            _LINE(self.n, self.buf.encode('utf-8', 'replace'))
            self.buf = ''

def js(code):
    p = _JS(code.encode('utf-8'))
    return ctypes.string_at(p).decode('utf-8', 'replace') if p else 'BACKLINE-JS-ERROR:no answer'

patched = False

def patch():
    global patched
    from yt_dlp.extractor.youtube.jsc._builtin.quickjs import QuickJSJCP
    from yt_dlp.extractor.youtube.jsc.provider import JsChallengeProviderError
    from yt_dlp.utils._jsruntime import JsRuntimeInfo
    info = JsRuntimeInfo(name='quickjs', path='backline', version='2025-04-26', version_tuple=(2025, 4, 26), supported=True)
    QuickJSJCP.runtime_info = property(lambda self: info)
    def run(self, stdin, /):
        out = js(stdin)
        if out.startswith('BACKLINE-JS-ERROR:'):
            raise JsChallengeProviderError(out[18:])
        return out
    QuickJSJCP._run_js_runtime = run
    patched = True

def reload():
    global patched
    for k in [k for k in sys.modules if k.split('.')[0] in ('yt_dlp', 'yt_dlp_ejs')]:
        del sys.modules[k]
    import zipimport
    zipimport._zip_directory_cache.clear()
    sys.path_importer_cache.clear()
    patched = False

def go(argv, fresh):
    if fresh:
        reload()
    o, e = sys.stdout, sys.stderr
    sys.stdout, sys.stderr = Out(1), Out(2)
    code = 0
    try:
        import yt_dlp
        if not patched:
            patch()
        yt_dlp.main(argv)
    except SystemExit as x:
        c = x.code
        if c is None:
            code = 0
        elif isinstance(c, int):
            code = c
        else:
            print(c, file=sys.stderr)
            code = 1
    except BaseException:
        import traceback
        traceback.print_exc()
        code = 1
    finally:
        sys.stdout.end()
        sys.stderr.end()
        sys.stdout, sys.stderr = o, e
    _LINE(9, str(code).encode())
''', _m.__dict__)
"#;
