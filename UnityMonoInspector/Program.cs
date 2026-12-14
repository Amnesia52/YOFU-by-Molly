using System.Text.Json;
using System.Text.Json.Serialization;
using Yofu.UnityMonoInspector;

var jsonOpts = new JsonSerializerOptions
{
    PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    WriteIndented = false,
};
jsonOpts.Converters.Add(new JsonStringEnumConverter(JsonNamingPolicy.CamelCase));

if (args.Length == 0)
{
    PrintHelp();
    return 1;
}

var cmd = args[0].ToLowerInvariant();
try
{
    switch (cmd)
    {
        case "detect":
        {
            var dir = args.ElementAtOrDefault(1)
                ?? throw new ArgumentException("detect <exeDirectory>");
            var r = UnityMonoInspector.DetectUnityMono(dir);
            Console.WriteLine(JsonSerializer.Serialize(r, jsonOpts));
            return r.Found ? 0 : 2;
        }
        case "parse":
        {
            var path = args.ElementAtOrDefault(1)
                ?? throw new ArgumentException("parse <Assembly-CSharp.dll>");
            var inspector = new UnityMonoInspector();
            var classes = await inspector.ParseClassesAsync(path);
            var payload = new
            {
                ok = true,
                assemblyPath = path,
                classCount = classes.Count,
                fieldCount = classes.Sum(c => c.Fields.Count),
                classes,
            };
            Console.WriteLine(JsonSerializer.Serialize(payload, jsonOpts));
            return 0;
        }
        case "search":
        {
            var path = args.ElementAtOrDefault(1)
                ?? throw new ArgumentException("search <Assembly-CSharp.dll> [query]");
            var query = args.ElementAtOrDefault(2) ?? "";
            var inspector = new UnityMonoInspector();
            await inspector.ParseClassesAsync(path);
            var fields = inspector.SearchFields(query);
            var payload = new
            {
                ok = true,
                query,
                count = fields.Count,
                fields,
            };
            Console.WriteLine(JsonSerializer.Serialize(payload, jsonOpts));
            return 0;
        }
        case "detect-parse":
        {
            // Один вызов из Tauri: detect + parse (+ optional search)
            var dir = args.ElementAtOrDefault(1)
                ?? throw new ArgumentException("detect-parse <exeDirectory> [query]");
            var query = args.ElementAtOrDefault(2) ?? "";
            var detect = UnityMonoInspector.DetectUnityMono(dir);
            if (!detect.Found || detect.Backend != UnityBackend.Mono || detect.AssemblyPath is null)
            {
                Console.WriteLine(
                    JsonSerializer.Serialize(
                        new { detect, classes = Array.Empty<object>(), fields = Array.Empty<object>() },
                        jsonOpts
                    )
                );
                return detect.Il2CppPending ? 3 : 2;
            }

            var inspector = new UnityMonoInspector();
            var classes = await inspector.ParseClassesAsync(detect.AssemblyPath);
            var fields = inspector.SearchFields(query);
            Console.WriteLine(
                JsonSerializer.Serialize(
                    new
                    {
                        detect,
                        classCount = classes.Count,
                        fieldCount = classes.Sum(c => c.Fields.Count),
                        classes,
                        fields,
                    },
                    jsonOpts
                )
            );
            return 0;
        }
        default:
            PrintHelp();
            return 1;
    }
}
catch (Exception ex)
{
    Console.WriteLine(
        JsonSerializer.Serialize(new { ok = false, error = ex.Message }, jsonOpts)
    );
    return 10;
}

static void PrintHelp()
{
    Console.Error.WriteLine(
        """
        UnityMonoInspector (Mono.Cecil, read-only)
          detect <exeDirectory>
          parse <Assembly-CSharp.dll>
          search <Assembly-CSharp.dll> [query]
          detect-parse <exeDirectory> [query]
        """
    );
}
