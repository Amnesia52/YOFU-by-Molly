using System.Collections.Concurrent;
using Mono.Cecil;

namespace Yofu.UnityMonoInspector;

/// <summary>
/// Этап 1: инспектор Unity Mono через Mono.Cecil (только чтение, без правки файлов игры).
/// </summary>
public sealed class UnityMonoInspector
{
    static readonly HashSet<string> PrimitiveTypeNames = new(StringComparer.Ordinal)
    {
        "System.Int32",
        "System.Int64",
        "System.Single",
        "System.Double",
        "System.Boolean",
        "System.String",
        "Int32",
        "Int64",
        "Single",
        "Double",
        "Boolean",
        "String",
        "int",
        "long",
        "float",
        "double",
        "bool",
        "string",
    };

    static readonly string[] HotKeywords =
    {
        "Player", "Game", "Data", "Stats", "Money", "Gold", "Save", "Manager", "Inventory",
    };

    static readonly string[] SkipNamespaces =
    {
        "UnityEngine",
        "UnityEditor",
        "Unity.",
        "System",
        "Microsoft",
        "Mono.",
        "TMPro",
        "DG.Tweening",
    };

    readonly List<UnityClassInfo> _classes = new();
    readonly object _gate = new();

    public IReadOnlyList<UnityClassInfo> Classes
    {
        get
        {
            lock (_gate) return _classes.ToList();
        }
    }

    public IReadOnlyList<UnityFieldInfo> AllFields
    {
        get
        {
            lock (_gate)
            {
                return _classes.SelectMany(c => c.Fields).ToList();
            }
        }
    }

    /// <summary>
    /// Автоопределение: UnityPlayer.dll + *_Data/Managed/Assembly-CSharp.dll (Mono)
    /// или GameAssembly.dll (IL2CPP — пока в разработке).
    /// </summary>
    public static UnityDetectResult DetectUnityMono(string exeDirectory)
    {
        if (string.IsNullOrWhiteSpace(exeDirectory) || !Directory.Exists(exeDirectory))
        {
            return new UnityDetectResult
            {
                Found = false,
                Message = "Папка приложения не найдена.",
            };
        }

        var root = Path.GetFullPath(exeDirectory);
        var player = Path.Combine(root, "UnityPlayer.dll");
        if (!File.Exists(player))
        {
            return new UnityDetectResult
            {
                Found = false,
                ExeDirectory = root,
                Message = "UnityPlayer.dll не найден — это не корень Unity-игры.",
            };
        }

        var dataDir = FindDataDirectory(root);
        if (dataDir is null)
        {
            return new UnityDetectResult
            {
                Found = false,
                ExeDirectory = root,
                Message = "Папка *_Data не найдена рядом с UnityPlayer.dll.",
            };
        }

        var managed = Path.Combine(dataDir, "Managed");
        var asmCSharp = Path.Combine(managed, "Assembly-CSharp.dll");
        var gameAssembly = Path.Combine(root, "GameAssembly.dll");
        if (!File.Exists(gameAssembly))
            gameAssembly = Path.Combine(dataDir, "GameAssembly.dll");

        if (File.Exists(asmCSharp))
        {
            return new UnityDetectResult
            {
                Found = true,
                Backend = UnityBackend.Mono,
                ExeDirectory = root,
                DataDirectory = dataDir,
                AssemblyPath = asmCSharp,
                Message = $"Unity Mono · {Path.GetFileName(dataDir)}/Managed/Assembly-CSharp.dll",
            };
        }

        if (File.Exists(gameAssembly))
        {
            return new UnityDetectResult
            {
                Found = true,
                Backend = UnityBackend.Il2Cpp,
                ExeDirectory = root,
                DataDirectory = dataDir,
                AssemblyPath = null,
                Il2CppPending = true,
                Message =
                    "Обнаружен IL2CPP (GameAssembly.dll). Ветка Mono не применима — IL2CPP в разработке.",
            };
        }

        return new UnityDetectResult
        {
            Found = false,
            ExeDirectory = root,
            DataDirectory = dataDir,
            Message =
                "Есть *_Data, но нет Managed/Assembly-CSharp.dll и GameAssembly.dll.",
        };
    }

    static string? FindDataDirectory(string root)
    {
        foreach (var dir in Directory.EnumerateDirectories(root, "*_Data"))
        {
            if (Directory.Exists(Path.Combine(dir, "Managed"))
                || File.Exists(Path.Combine(dir, "globalgamemanagers"))
                || File.Exists(Path.Combine(dir, "boot.config")))
            {
                return dir;
            }
        }

        // fallback: любая *_Data
        return Directory.EnumerateDirectories(root, "*_Data").FirstOrDefault();
    }

    /// <summary>
    /// Читает Assembly-CSharp.dll без блокировки запущенной игры
    /// (Immediate + ReadWrite=false).
    /// </summary>
    public Task<IReadOnlyList<UnityClassInfo>> ParseClassesAsync(string assemblyPath)
    {
        return Task.Run(() => ParseClasses(assemblyPath));
    }

    public IReadOnlyList<UnityClassInfo> ParseClasses(string assemblyPath)
    {
        if (string.IsNullOrWhiteSpace(assemblyPath) || !File.Exists(assemblyPath))
            throw new FileNotFoundException("Assembly-CSharp.dll не найден", assemblyPath);

        var resolver = new DefaultAssemblyResolver();
        var managedDir = Path.GetDirectoryName(Path.GetFullPath(assemblyPath));
        if (!string.IsNullOrEmpty(managedDir))
            resolver.AddSearchDirectory(managedDir);

        var rp = new ReaderParameters
        {
            ReadingMode = ReadingMode.Immediate,
            ReadWrite = false,
            InMemory = true,
            AssemblyResolver = resolver,
            ReadSymbols = false,
        };

        // Копия в память: игра может держать файл открытым
        using var fs = new FileStream(
            assemblyPath,
            FileMode.Open,
            FileAccess.Read,
            FileShare.ReadWrite | FileShare.Delete
        );
        using var ms = new MemoryStream();
        fs.CopyTo(ms);
        ms.Position = 0;

        using var module = ModuleDefinition.ReadModule(ms, rp);
        var parsed = new List<UnityClassInfo>();

        foreach (var type in module.Types)
            CollectType(type, parsed);

        lock (_gate)
        {
            _classes.Clear();
            _classes.AddRange(parsed);
        }

        return parsed;
    }

    void CollectType(TypeDefinition type, List<UnityClassInfo> sink)
    {
        if (type.HasNestedTypes)
        {
            foreach (var nested in type.NestedTypes)
                CollectType(nested, sink);
        }

        if (!IsUserType(type))
            return;

        var fields = new List<UnityFieldInfo>();
        var instanceOffset = 0;
        // Строго "" без точки — иначе bridge ищет ".ClassName"
        var ns = string.IsNullOrWhiteSpace(type.Namespace) ? "" : type.Namespace.Trim();
        var token = type.MetadataToken.ToUInt32();

        // Instance fields first for offset estimate (declaration order ≈ Mono layout for primitives)
        foreach (var field in type.Fields)
        {
            if (field.IsLiteral || field.IsSpecialName)
                continue;
            if (!IsPrimitiveFieldType(field.FieldType))
                continue;

            var size = SizeOfPrimitive(field.FieldType);
            var offset = field.IsStatic ? 0 : Align(instanceOffset, AlignmentOf(field.FieldType));
            if (!field.IsStatic)
                instanceOffset = offset + size;

            fields.Add(
                new UnityFieldInfo
                {
                    Namespace = ns,
                    ClassName = type.Name,
                    FieldName = field.Name,
                    FieldType = ShortTypeName(field.FieldType),
                    IsStatic = field.IsStatic,
                    FieldOffset = offset,
                    MetadataToken = token,
                }
            );
        }

        if (fields.Count == 0)
            return;

        sink.Add(
            new UnityClassInfo
            {
                Namespace = ns,
                ClassName = type.Name,
                MetadataToken = token,
                Fields = fields,
            }
        );
    }

    static bool IsUserType(TypeDefinition type)
    {
        if (type.IsInterface || type.IsEnum || type.IsPrimitive)
            return false;
        if (type.Name.StartsWith('<') || type.Name.Contains('>') || type.Name.Contains('$'))
            return false;
        if (type.FullName.Contains('<') || type.FullName.Contains('>'))
            return false;

        var ns = type.Namespace ?? "";
        foreach (var skip in SkipNamespaces)
        {
            if (ns.Equals(skip.TrimEnd('.'), StringComparison.Ordinal)
                || ns.StartsWith(skip, StringComparison.Ordinal))
                return false;
        }

        // compiler-generated
        if (type.CustomAttributes.Any(a =>
                a.AttributeType.FullName == "System.Runtime.CompilerServices.CompilerGeneratedAttribute"))
            return false;

        return true;
    }

    static bool IsPrimitiveFieldType(TypeReference tr)
    {
        if (tr.IsArray || tr.IsByReference || tr.IsPointer)
            return false;
        var name = tr.FullName;
        if (PrimitiveTypeNames.Contains(name))
            return true;
        // Element type for builtins
        return tr.MetadataType switch
        {
            MetadataType.Int32 or MetadataType.Int64 or MetadataType.Single or MetadataType.Double
                or MetadataType.Boolean or MetadataType.String => true,
            _ => false,
        };
    }

    static string ShortTypeName(TypeReference tr) =>
        tr.MetadataType switch
        {
            MetadataType.Int32 => "Int32",
            MetadataType.Int64 => "Int64",
            MetadataType.Single => "Single",
            MetadataType.Double => "Double",
            MetadataType.Boolean => "Boolean",
            MetadataType.String => "String",
            _ => tr.Name,
        };

    static int SizeOfPrimitive(TypeReference tr) =>
        tr.MetadataType switch
        {
            MetadataType.Boolean => 1,
            MetadataType.Int32 or MetadataType.Single => 4,
            MetadataType.Int64 or MetadataType.Double => 8,
            MetadataType.String => IntPtr.Size, // ref
            _ => 4,
        };

    static int AlignmentOf(TypeReference tr) =>
        tr.MetadataType switch
        {
            MetadataType.Boolean => 1,
            MetadataType.Int32 or MetadataType.Single => 4,
            MetadataType.Int64 or MetadataType.Double => 8,
            MetadataType.String => IntPtr.Size,
            _ => 4,
        };

    static int Align(int offset, int align)
    {
        if (align <= 1) return offset;
        var rem = offset % align;
        return rem == 0 ? offset : offset + (align - rem);
    }

    /// <summary>
    /// Быстрый поиск по имени класса/поля; классы с игровыми keywords поднимаются вверх.
    /// </summary>
    public IReadOnlyList<UnityFieldInfo> SearchFields(string query)
    {
        var q = (query ?? "").Trim();
        List<UnityFieldInfo> source;
        lock (_gate)
        {
            source = _classes.SelectMany(c => c.Fields).ToList();
        }

        IEnumerable<UnityFieldInfo> filtered = source;
        if (q.Length > 0)
        {
            filtered = source.Where(f =>
                f.ClassName.Contains(q, StringComparison.OrdinalIgnoreCase)
                || f.FieldName.Contains(q, StringComparison.OrdinalIgnoreCase)
                || f.FullClassName.Contains(q, StringComparison.OrdinalIgnoreCase)
                || f.Namespace.Contains(q, StringComparison.OrdinalIgnoreCase)
            );
        }

        return filtered
            .OrderByDescending(f => HotScore(f.ClassName) + HotScore(f.FieldName) + HotScore(f.Namespace))
            .ThenBy(f => f.FullClassName, StringComparer.OrdinalIgnoreCase)
            .ThenBy(f => f.FieldName, StringComparer.OrdinalIgnoreCase)
            .ToList();
    }

    static int HotScore(string name)
    {
        var score = 0;
        foreach (var kw in HotKeywords)
        {
            if (name.Contains(kw, StringComparison.OrdinalIgnoreCase))
                score += 10;
        }
        return score;
    }
}
