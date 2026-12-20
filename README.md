# Diff Viewer

Line-by-line comparison of two texts: added/removed lines with highlighting.

**Two implementations:** Python (`python/`) and Rust single-exe (`rust/`, see **Releases**).

## Features
- Line-by-line diff based on LCS (dynamic programming, like difflib.SequenceMatcher);
- Fast naive mode for texts that are too large (n×m > 4 million lines);
- Statistics: matching / added / removed;
- Limits: up to 300,000 characters per text, up to 5,000 lines in the response;
- Python version: no third-party dependencies — Python standard library only;
- Dark-themed web interface, everything runs locally (127.0.0.1);
- **Auto-shutdown**: close the tab — the app exits after ~15 seconds.

## Run

**Python** (port 5053): `python/Запуск.bat` or double-click `python/diff_viewer.py` → http://localhost:5053

**Rust** (port 5062): double-click `rust/diff_viewer.exe` (or download from **Releases**) → http://localhost:5062

Build from source:
```powershell
cd rust
cargo build --release --target x86_64-pc-windows-gnu
```

---

# Diff Viewer

Построчное сравнение двух текстов: добавленные/удалённые строки с подсветкой.

**Две реализации:** Python (`python/`) и Rust — один `.exe` (`rust/`, см. **Releases**).

## Особенности
- Построчный diff по LCS (динамическое программирование, как difflib.SequenceMatcher);
- При слишком больших текстах (n×m > 4 млн строк) — быстрый наивный режим;
- Статистика: совпадает / добавлено / удалено;
- Лимиты: до 300 000 символов на текст, до 5000 строк в ответе;
- Python-версия: без сторонних зависимостей — только стандартная библиотека Python;
- Веб-интерфейс в тёмном стиле, всё локально (127.0.0.1);
- **Автовыключение**: закрыли вкладку — программа завершится через ~15 секунд.

## Запуск

**Python** (порт 5053): `python/Запуск.bat` или двойной клик по `python/diff_viewer.py` → http://localhost:5053

**Rust** (порт 5062): двойной клик по `rust/diff_viewer.exe` (или скачайте из **Releases**) → http://localhost:5062

Сборка из исходников:
```powershell
cd rust
cargo build --release --target x86_64-pc-windows-gnu
```
