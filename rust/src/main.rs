#![windows_subsystem = "windows"]
// Diff Viewer (Rust) — сравнение двух текстов построчно с подсветкой различий.
// Веб-интерфейс: http://localhost:5060
// Закрыли вкладку — процесс сам завершается через ~15 секунд (heartbeat).
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

const PORT: u16 = 5062;
const MAX_INPUT: usize = 300_000;   // символов на текст
const MAX_ROWS: usize = 5_000;      // строк в ответе
const MAX_CELLS: u64 = 4_000_000;   // предел таблицы LCS (u32 на ячейку)
static LAST_BEAT: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn touch() { LAST_BEAT.store(now_secs(), Ordering::SeqCst); }

// ---------- diff ----------

#[derive(Clone, Copy, PartialEq)]
enum RowType { Same, Add, Del }

struct Row {
    typ: RowType,
    left: String,
    right: String,
    ln_l: String,
    ln_r: String,
}

/// Делит текст на строки (как Python splitlines по \n, без \r на конце).
fn split_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

/// Опкоды: (tag, i1, i2, j1, j2), tag ∈ {"equal","delete","insert","replace"}.
/// Точный LCS через ДП, если n*m <= MAX_CELLS; иначе наивное построчное сравнение.
fn opcodes(a: &[&str], b: &[&str]) -> Vec<(u8, usize, usize, usize, usize)> {
    let (n, m) = (a.len(), b.len());
    if n == 0 && m == 0 {
        return Vec::new();
    }
    if (n as u64) * (m as u64) > MAX_CELLS {
        // наивный режим: сравниваем по позициям, хвост — как replace/insert/delete
        let mut ops = Vec::new();
        let k = n.min(m);
        let mut i = 0;
        while i < k {
            if a[i] == b[i] {
                let mut j = i;
                while j < k && a[j] == b[j] { j += 1; }
                ops.push((0, i, j, i, j)); // equal
                i = j;
            } else {
                let mut j = i;
                while j < k && a[j] != b[j] { j += 1; }
                ops.push((3, i, j, i, j)); // replace
                i = j;
            }
        }
        if n > k { ops.push((1, k, n, m, m)); } // delete
        if m > k { ops.push((2, n, n, k, m)); } // insert
        return ops;
    }
    // LCS DP: dp[i][j] = LCS(a[i..], b[j..])
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if a[i] == b[j] {
                dp[(i + 1) * w + j + 1] + 1
            } else {
                dp[(i + 1) * w + j].max(dp[i * w + j + 1])
            };
        }
    }
    // восстановление опкодов
    let mut ops: Vec<(u8, usize, usize, usize, usize)> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut cur: Option<(u8, usize, usize, usize, usize)> = None;
    while i < n && j < m {
        let tag = if a[i] == b[j] {
            i += 1; j += 1;
            0u8
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            i += 1;
            1u8
        } else {
            j += 1;
            2u8
        };
        match &mut cur {
            Some(c) if c.0 == tag => { c.2 = i; c.4 = j; }
            _ => {
                if let Some(c) = cur.take() { ops.push(c); }
                cur = Some((tag, if tag == 2 { i } else { i - 1 }, i,
                               if tag == 1 { j } else { j - 1 }, j));
            }
        }
    }
    if let Some(c) = cur.take() { ops.push(c); }
    if i < n { ops.push((1, i, n, m, m)); }
    if j < m { ops.push((2, n, n, j, m)); }
    // слияние соседних delete+insert в replace не требуется для вывода,
    // но для совместимости со stats ничего не меняем
    ops
}

fn make_diff(a: &str, b: &str) -> (Vec<Row>, (usize, usize, usize)) {
    let la = split_lines(a);
    let lb = split_lines(b);
    let mut rows = Vec::new();
    let (mut added, mut removed, mut same) = (0usize, 0usize, 0usize);
    for (tag, i1, i2, j1, j2) in opcodes(&la, &lb) {
        match tag {
            0 => {
                for (x, y) in (i1..i2).zip(j1..j2) {
                    rows.push(Row { typ: RowType::Same, left: la[x].into(), right: lb[y].into(),
                                    ln_l: (x + 1).to_string(), ln_r: (y + 1).to_string() });
                    same += 1;
                }
            }
            t => {
                if t == 3 || t == 1 {
                    for x in i1..i2 {
                        rows.push(Row { typ: RowType::Del, left: la[x].into(), right: String::new(),
                                        ln_l: (x + 1).to_string(), ln_r: String::new() });
                        removed += 1;
                    }
                }
                if t == 3 || t == 2 {
                    for y in j1..j2 {
                        rows.push(Row { typ: RowType::Add, left: String::new(), right: lb[y].into(),
                                        ln_l: String::new(), ln_r: (y + 1).to_string() });
                        added += 1;
                    }
                }
            }
        }
    }
    (rows, (added, removed, same))
}

// ---------- JSON ----------

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Минимальный парсер плоского {"a":"...","b":"..."} с экранированием.
fn parse_ab(body: &[u8]) -> (String, String) {
    let s = String::from_utf8_lossy(body);
    let chars: Vec<char> = s.chars().collect();
    let mut pos = 0usize;
    let mut a = String::new();
    let mut b = String::new();
    let skip_ws = |chars: &[char], pos: &mut usize| {
        while *pos < chars.len() && chars[*pos].is_whitespace() { *pos += 1; }
    };
    let parse_string = |chars: &[char], pos: &mut usize| -> Option<String> {
        if *pos >= chars.len() || chars[*pos] != '"' { return None; }
        *pos += 1;
        let mut out = String::new();
        while *pos < chars.len() {
            match chars[*pos] {
                '"' => { *pos += 1; return Some(out); }
                '\\' => {
                    *pos += 1;
                    if *pos >= chars.len() { break; }
                    match chars[*pos] {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        '/' => out.push('/'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'u' => {
                            let hex: String = chars[*pos + 1..chars.len().min(*pos + 5)].iter().collect();
                            if let Ok(code) = u32::from_str_radix(&hex, 16) {
                                // суррогатная пара
                                if (0xD800..0xDC00).contains(&code) && chars.len() > *pos + 7
                                    && chars[*pos + 5] == '\\' && chars[*pos + 6] == 'u' {
                                    let hex2: String =
                                        chars[*pos + 7..chars.len().min(*pos + 11)].iter().collect();
                                    if let Ok(lo) = u32::from_str_radix(&hex2, 16) {
                                        if let Some(c) = char::from_u32(
                                            0x10000 + ((code - 0xD800) << 10) + (lo - 0xDC00)) {
                                            out.push(c);
                                            *pos += 10;
                                            continue;
                                        }
                                    }
                                }
                                if let Some(c) = char::from_u32(code) { out.push(c); }
                                *pos += 4;
                            }
                        }
                        _ => {}
                    }
                    *pos += 1;
                }
                c => { out.push(c); *pos += 1; }
            }
        }
        Some(out)
    };
    while pos < chars.len() {
        skip_ws(&chars, &mut pos);
        if pos >= chars.len() || chars[pos] != '"' { pos += 1; continue; }
        let key = match parse_string(&chars, &mut pos) { Some(k) => k, None => break };
        skip_ws(&chars, &mut pos);
        if pos >= chars.len() || chars[pos] != ':' { continue; }
        pos += 1;
        skip_ws(&chars, &mut pos);
        if let Some(val) = parse_string(&chars, &mut pos) {
            match key.as_str() {
                "a" => a = val,
                "b" => b = val,
                _ => {}
            }
        } else {
            // не строка (число/объект/null) — пропускаем до запятой/скобки
            while pos < chars.len() && !",}".contains(chars[pos]) { pos += 1; }
        }
    }
    (a.chars().take(MAX_INPUT).collect(), b.chars().take(MAX_INPUT).collect())
}

// ---------- HTTP ----------

fn read_request(stream: &mut TcpStream) -> (String, String, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let mut headers_end = None;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if headers_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") { headers_end = Some(pos); }
                }
                if let Some(pos) = headers_end {
                    let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                    let clen: usize = head.lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok()))
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + clen {
                        let line = head.lines().next().unwrap_or("").to_string();
                        let mut p = line.split_whitespace();
                        return (p.next().unwrap_or("").into(), p.next().unwrap_or("/").into(),
                                buf[pos + 4..pos + 4 + clen].to_vec());
                    }
                }
            }
            Err(_) => break,
        }
    }
    (String::new(), String::new(), Vec::new())
}

fn send(stream: &mut TcpStream, ctype: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n",
                       ctype, body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

const HTML: &str = include_str!("index.html");

fn main() {
    touch();
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn GetConsoleWindow() -> *mut core::ffi::c_void;
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
        }
        let w = GetConsoleWindow();
        if !w.is_null() { ShowWindow(w, 0); }
    }
    if std::env::var("EMBEDDED").is_err() {
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(400));
            let _ = Command::new("rundll32")
                .args(["url.dll,FileProtocolHandler", &format!("http://localhost:{}", PORT)])
                .spawn();
        });
    }
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(3));
        if now_secs().saturating_sub(LAST_BEAT.load(Ordering::SeqCst)) > 15 {
            std::process::exit(0);
        }
    });

    let listener = TcpListener::bind(("127.0.0.1", PORT)).expect("bind");
    for stream in listener.incoming() {
        let mut stream = match stream { Ok(s) => s, Err(_) => continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        thread::spawn(move || {
            let (method, path, body) = read_request(&mut stream);
            let path = path.split('?').next().unwrap_or("/").to_string();
            match (method.as_str(), path.as_str()) {
                ("GET", "/") => { touch(); send(&mut stream, "text/html; charset=utf-8", HTML.as_bytes()); }
                ("GET", "/api/heartbeat") => { touch(); send(&mut stream, "application/json", b"{\"ok\":true}"); }
                ("POST", "/api/diff") => {
                    let (a, b) = parse_ab(&body);
                    let (rows, (added, removed, same)) = make_diff(&a, &b);
                    let parts: Vec<String> = rows.iter().take(MAX_ROWS).map(|r| {
                        let t = match r.typ { RowType::Same => "same", RowType::Add => "add", RowType::Del => "del" };
                        let ln_l = if r.ln_l.is_empty() { "\"\"".into() } else { r.ln_l.clone() };
                        let ln_r = if r.ln_r.is_empty() { "\"\"".into() } else { r.ln_r.clone() };
                        format!("{{\"type\":\"{}\",\"left\":\"{}\",\"right\":\"{}\",\"ln_l\":{},\"ln_r\":{}}}",
                                t, json_esc(&r.left), json_esc(&r.right), ln_l, ln_r)
                    }).collect();
                    send(&mut stream, "application/json; charset=utf-8",
                         format!("{{\"rows\":[{}],\"stats\":{{\"added\":{},\"removed\":{},\"same\":{}}}}}",
                                 parts.join(","), added, removed, same).as_bytes());
                }
                _ => { let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"); }
            }
        });
    }
}
