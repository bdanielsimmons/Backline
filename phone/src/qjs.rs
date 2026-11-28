//! JavaScript run by QuickJS inside the app (rquickjs, the engine RustyPipe brings): yt-dlp's YouTube challenges on an
//! iPhone (`pyrun`), where it can't run the qjs program Android uses. What the script prints with console.log comes
//! back as text. examples/qjs.rs is the same engine as a qjs-like program, to try it with yt-dlp on the PC.

use std::cell::RefCell;

/// The script run to its end: everything it printed with console.log or print, one line each.
pub fn eval(src: &str) -> Result<String, String> {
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
