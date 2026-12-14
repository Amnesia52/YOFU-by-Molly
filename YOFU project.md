# YOFU project

Десктопная `.exe`-версия YOFU: реальная работа с процессами/файлами, современный визуал, Orb-оверлей, избранное.

## Стек

| Слой | Язык | Роль |
|------|------|------|
| UI | TypeScript + React + Tailwind | Визуал |
| Shell | Rust (Tauri 2) | Окно, `.exe`, always-on-top |
| Native | Rust + Win32 | `OpenProcess` / `ReadProcessMemory` / `WriteProcessMemory` / файлы |

## Реализовано (без симуляции)

- Список реальных процессов Windows
- Attach к процессу или файлу сейва
- First / Next scan (exact, unknown, increased, decreased, changed, unchanged)
- Live-чтение и запись значений
- Freeze (фоновый цикл записи)
- Избранное с своими именами (диск)
- Оверлей поверх игры

## Запуск

```bash
cd "YOFU project"
npm install
npm run tauri dev
npm run tauri build
```

Для некоторых игр может понадобиться запуск YOFU от имени администратора.
