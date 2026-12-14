# UnityMonoInspector (этап 1 · Mono)

Read-only инспектор Unity **Mono** на [Mono.Cecil](https://github.com/jbevain/cecil). Файлы игры не изменяются.

## API

| Метод | Назначение |
|--------|------------|
| `DetectUnityMono(exeDirectory)` | `UnityPlayer.dll` + `*_Data/Managed/Assembly-CSharp.dll` или IL2CPP (`GameAssembly.dll`) |
| `ParseClassesAsync(assemblyPath)` | Классы и примитивные поля; `ReadingMode.Immediate`, `ReadWrite=false`, чтение через `FileShare.ReadWrite` |
| `SearchFields(query)` | Фильтр по классу/полю + boost Player/Game/Data/Stats/Money/Gold/Save/Manager/Inventory |

## Сборка sidecar для Tauri

```powershell
$env:DOTNET_ROOT = "C:\Program Files\dotnet"
cd UnityMonoInspector
dotnet publish -c Release -r win-x64 --self-contained false -o ..\src-tauri\binaries\unity-mono-inspector
```

CLI:

```text
UnityMonoInspector.exe detect <exeDirectory>
UnityMonoInspector.exe parse <Assembly-CSharp.dll>
UnityMonoInspector.exe search <Assembly-CSharp.dll> [query]
UnityMonoInspector.exe detect-parse <exeDirectory> [query]
```
