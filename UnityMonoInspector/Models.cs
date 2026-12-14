namespace Yofu.UnityMonoInspector;

public enum UnityBackend
{
    Unknown,
    Mono,
    Il2Cpp,
}

public sealed class UnityDetectResult
{
    public bool Found { get; init; }
    public UnityBackend Backend { get; init; } = UnityBackend.Unknown;
    public string? ExeDirectory { get; init; }
    public string? DataDirectory { get; init; }
    public string? AssemblyPath { get; init; }
    public string Message { get; init; } = "";
    public bool Il2CppPending { get; init; }
}

public sealed class UnityFieldInfo
{
    /// <summary>Пустая строка "", никогда не null и без ведущей точки.</summary>
    public string Namespace { get; init; } = "";
    public string ClassName { get; init; } = "";
    public string FieldName { get; init; } = "";
    public string FieldType { get; init; } = "";
    public bool IsStatic { get; init; }
    /// <summary>Примерное смещение поля в layout экземпляра (байты). Для static — 0.</summary>
    public int FieldOffset { get; init; }
    /// <summary>TypeDefinition.MetadataToken (например 0x02000015) для mono_class_get.</summary>
    public uint MetadataToken { get; init; }
    public string FullClassName =>
        string.IsNullOrEmpty(Namespace) ? ClassName : $"{Namespace}.{ClassName}";
}

public sealed class UnityClassInfo
{
    public string Namespace { get; init; } = "";
    public string ClassName { get; init; } = "";
    /// <summary>TypeDefinition.MetadataToken.ToUInt32()</summary>
    public uint MetadataToken { get; set; }
    public List<UnityFieldInfo> Fields { get; init; } = new();
    public string FullName =>
        string.IsNullOrEmpty(Namespace) ? ClassName : $"{Namespace}.{ClassName}";
}
