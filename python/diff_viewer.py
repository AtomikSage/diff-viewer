# -*- coding: utf-8 -*-
"""
Diff Viewer — сравнение двух текстов построчно с подсветкой различий.
Веб-интерфейс: http://localhost:5053
Закрыли вкладку — утилита выключается сама (heartbeat, ~15 сек).
"""
import ctypes
import difflib
import json
import os
import sys
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 5053
HEARTBEAT_TIMEOUT_SEC = 15
last_heartbeat = time.time()


def hide_console():
    if sys.platform.startswith("win"):
        try:
            ctypes.windll.user32.ShowWindow(ctypes.windll.kernel32.GetConsoleWindow(), 0)
        except Exception:
            pass


def make_diff(a, b):
    """Построчный diff: список {type: same/add/del, left, right}."""
    sm = difflib.SequenceMatcher(None, a.splitlines(), b.splitlines())
    rows = []
    stats = {"added": 0, "removed": 0, "same": 0}
    for tag, i1, i2, j1, j2 in sm.get_opcodes():
        if tag == "equal":
            for x, y in zip(range(i1, i2), range(j1, j2)):
                rows.append({"type": "same", "left": a.splitlines()[x], "right": b.splitlines()[y],
                             "ln_l": x + 1, "ln_r": y + 1})
                stats["same"] += 1
        else:
            if tag in ("replace", "delete"):
                for x in range(i1, i2):
                    rows.append({"type": "del", "left": a.splitlines()[x], "right": "",
                                 "ln_l": x + 1, "ln_r": ""})
                    stats["removed"] += 1
            if tag in ("replace", "insert"):
                for y in range(j1, j2):
                    rows.append({"type": "add", "left": "", "right": b.splitlines()[y],
                                 "ln_l": "", "ln_r": y + 1})
                    stats["added"] += 1
    return rows, stats


HTML = r"""<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><title>Diff Viewer</title>
<style>
  * { margin:0; padding:0; box-sizing:border-box; font-family:'Segoe UI',system-ui,sans-serif; }
  body { min-height:100vh; background: radial-gradient(1200px 600px at 20% 10%, #1b2a4a 0%, #0d1117 55%); color:#e6edf3; padding:24px; display:flex; justify-content:center; }
  .wrap { width:100%; max-width:1000px; }
  .card { background:rgba(22,27,34,.92); border:1px solid #30363d; border-radius:16px; padding:28px; box-shadow:0 20px 60px rgba(0,0,0,.5); backdrop-filter:blur(8px); margin-bottom:16px; overflow:hidden; }
  h1 { font-size:22px; color:#79c0ff; margin-bottom:4px; }
  .sub { color:#8b949e; font-size:13px; margin-bottom:20px; }
  .cols { display:flex; gap:12px; margin-bottom:14px; }
  .cols > div { flex:1; }
  label { font-size:12px; color:#8b949e; text-transform:uppercase; letter-spacing:.5px; display:block; margin-bottom:6px; }
  textarea { width:100%; min-height:160px; padding:10px 12px; background:#0d1117; border:1px solid #30363d; border-radius:8px; color:#e6edf3; font-size:13px; font-family:Consolas,monospace; resize:vertical; }
  textarea:focus { outline:none; border-color:#388bfd; }
  button.go { padding:11px 24px; border:none; border-radius:10px; font-size:14px; font-weight:600; cursor:pointer; color:#fff; background:linear-gradient(135deg,#1f6feb,#388bfd); }
  button.go:hover { background:linear-gradient(135deg,#388bfd,#58a6ff); }
  .stats { color:#8b949e; font-size:13.5px; margin:12px 0; }
  .stats b { color:#e6edf3; }
  .add-n { color:#3fb950; } .del-n { color:#f85149; }
  table { width:100%; border-collapse:collapse; font-family:Consolas,monospace; font-size:12.5px; }
  td { padding:3px 8px; vertical-align:top; white-space:pre-wrap; word-break:break-all; }
  td.ln { width:44px; color:#484f58; text-align:right; user-select:none; border-right:1px solid #21262d; }
  tr.same td.txt { color:#8b949e; }
  tr.add { background:rgba(63,185,80,.12); } tr.add td.txt { color:#7ee787; }
  tr.del { background:rgba(248,81,73,.12); } tr.del td.txt { color:#ffa198; text-decoration:line-through; }
  .empty { color:#8b949e; text-align:center; padding:20px; }
</style></head><body>
<div class="wrap">
<div class="card">
  <h1>Diff Viewer</h1>
  <div class="sub">Сравнение двух текстов построчно · всё локально (127.0.0.1)</div>
  <div class="cols">
    <div><label>Версия 1 (было)</label><textarea id="a" placeholder="Первый текст..."></textarea></div>
    <div><label>Версия 2 (стало)</label><textarea id="b" placeholder="Второй текст..."></textarea></div>
  </div>
  <button class="go" onclick="compare()">Сравнить</button>
  <div class="stats" id="stats"></div>
</div>
<div class="card" id="card-res" style="display:none">
  <table id="tbl"></table>
</div>
</div>
<script>
function esc(s){ return (s||'').replace(/&/g,'&amp;').replace(/</g,'&lt;'); }
async function compare(){
  const a = document.getElementById('a').value, b = document.getElementById('b').value;
  const r = await (await fetch('/api/diff', {method:'POST', headers:{'Content-Type':'application/json'},
    body: JSON.stringify({a, b})})).json();
  document.getElementById('stats').innerHTML =
    `<b>${r.stats.same}</b> строк совпадает · <span class="add-n">+${r.stats.added} добавлено</span> · <span class="del-n">−${r.stats.removed} удалено</span>`;
  document.getElementById('tbl').innerHTML = r.rows.map(row =>
    `<tr class="${row.type}"><td class="ln">${row.ln_l}</td><td class="ln">${row.ln_r}</td>` +
    `<td class="txt">${row.type === 'add' ? '' : esc(row.left)}</td><td class="txt">${row.type === 'del' ? '' : esc(row.right)}</td></tr>`
  ).join('');
  document.getElementById('card-res').style.display = 'block';
}
setInterval(()=>fetch('/api/heartbeat'), 3000);
</script></body></html>"""


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, data, ctype="application/json; charset=utf-8"):
        if isinstance(data, str):
            data = data.encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def _json(self, obj):
        self._send(json.dumps(obj, ensure_ascii=False))

    def do_GET(self):
        global last_heartbeat
        path = self.path.split("?")[0]
        if path == "/":
            last_heartbeat = time.time()
            self._send(HTML, "text/html; charset=utf-8")
        elif path == "/api/heartbeat":
            last_heartbeat = time.time()
            self._json({"ok": True})
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        path = self.path.split("?")[0]
        if path != "/api/diff":
            self.send_response(404)
            self.end_headers()
            return
        n = int(self.headers.get("Content-Length", 0) or 0)
        req = json.loads(self.rfile.read(n).decode("utf-8")) if n else {}
        rows, stats = make_diff(req.get("a", "")[:300000], req.get("b", "")[:300000])
        self._json({"rows": rows[:5000], "stats": stats})


def main():
    hide_console()
    if not os.environ.get("EMBEDDED"):
        webbrowser.open(f"http://localhost:{PORT}")

    def watchdog():
        while True:
            time.sleep(3)
            if time.time() - last_heartbeat > HEARTBEAT_TIMEOUT_SEC:
                os._exit(0)

    threading.Thread(target=watchdog, daemon=True).start()
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()


if __name__ == "__main__":
    main()
