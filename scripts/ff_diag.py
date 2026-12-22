"""Temporary: time a review copy's start in Firefox under several settings."""
import sys, time
from pathlib import Path
from playwright.sync_api import sync_playwright

url = Path(sys.argv[1]).resolve().as_uri()
VARIANTS = {
    "default": {},
    "no-webgpu": {"dom.webgpu.enabled": False},
    "webgl-forced": {"webgl.force-enabled": True, "webgl.disabled": False},
    "no-webgl": {"webgl.disabled": True},
}
STATE = """() => { const o = document.getElementById('coursecraft_loading');
  return {loading: !!o && getComputedStyle(o).display !== 'none', text: o ? o.innerText : null,
    name: !!document.querySelector('#coursecraft_review [data-review="name"]'),
    canvas: [...document.querySelectorAll('canvas')].map(c => [c.width, c.height])}; }"""
GL = """() => { const out = {gpu: !!navigator.gpu, cores: navigator.hardwareConcurrency};
  for (const k of ['webgl2', 'webgl']) { const t = performance.now();
    const g = document.createElement('canvas').getContext(k);
    const d = g && g.getExtension('WEBGL_debug_renderer_info');
    out[k] = g ? (d ? g.getParameter(d.UNMASKED_RENDERER_WEBGL) : g.getParameter(g.RENDERER)) : null;
    out[k + '_ms'] = performance.now() - t; }
  return out; }"""
HOOK = """(() => { const t0 = performance.now(); const say = (...a) => console.log('DIAG', Math.round(performance.now() - t0), ...a);
  for (const n of ['instantiate', 'instantiateStreaming', 'compile', 'compileStreaming']) { const f = WebAssembly[n]; if (!f) continue;
    WebAssembly[n] = async (...a) => { say('wasm', n, 'start'); try { const r = await f.apply(WebAssembly, a); say('wasm', n, 'done'); return r; } catch (e) { say('wasm', n, 'failed', String(e)); throw e; } }; }
  const gc = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (k, ...a) { const t = performance.now(); const r = gc.call(this, k, ...a); say('getContext', k, !!r, Math.round(performance.now() - t) + 'ms'); return r; };
  if (navigator.gpu) { const ra = navigator.gpu.requestAdapter.bind(navigator.gpu); navigator.gpu.requestAdapter = async (...a) => { say('requestAdapter start'); const r = await ra(...a); say('requestAdapter', !!r); return r; }; }
  let n = 0; const raf = window.requestAnimationFrame.bind(window); window.requestAnimationFrame = cb => raf(t => { const s = performance.now(); cb(t); n++; const d = performance.now() - s; if (n <= 5 || d > 500) say('frame', n, Math.round(d) + 'ms'); });
  window.addEventListener('error', e => say('error', e.message)); window.addEventListener('unhandledrejection', e => say('rejection', String(e.reason)));
})();"""
with sync_playwright() as p:
    for label, prefs in VARIANTS.items():
        b = p.firefox.launch(firefox_user_prefs=prefs)
        try:
            blank = b.new_page(); blank.set_default_timeout(60000)
            print(f"=== {label} (Firefox {b.version})", flush=True)
            try: print("graphics:", blank.evaluate(GL), flush=True)
            except Exception as e: print("graphics failed:", str(e)[:300], flush=True)
            blank.close()
            page = b.new_page(); page.set_default_timeout(240000); page.add_init_script(HOOK)
            t = time.monotonic()
            page.on("console", lambda m: print(f"  {time.monotonic()-t:6.1f}s {m.type}: {m.text[:300]}", flush=True))
            page.on("pageerror", lambda e: print(f"  {time.monotonic()-t:6.1f}s pageerror: {str(e)[:300]}", flush=True))
            try:
                page.goto(url, wait_until="commit")
                last = None
                while time.monotonic() - t < 200:
                    s = page.evaluate(STATE)
                    if s != last: print(f"  {time.monotonic()-t:6.1f}s state {s}", flush=True); last = s
                    if s["name"]: print(f"  STARTED after {time.monotonic()-t:.1f}s", flush=True); break
                    page.wait_for_timeout(1000)
                else: print("  NEVER STARTED in 200s", flush=True)
            except Exception as e: print("  probe failed:", str(e)[:400], flush=True)
        finally:
            b.close()
