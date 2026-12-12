using System.Diagnostics;
using System.Text;
using System.Text.Json.Nodes;

namespace Pebble.Native;

// Run by Claude Code as hooks (JSON on stdin), and the `pebble` command for scripts. Both talk to Pebble's local
// server with its token. They never block an agent when Pebble is not running: every failure is a quiet exit 0.
static class Hooks
{
    static HttpClient Client(string token, TimeSpan timeout)
    {
        var http = new HttpClient { Timeout = timeout };
        http.DefaultRequestHeaders.Add("X-Pebble-Token", token);
        return http;
    }

    static async Task<string> Stdin()
    {
        using var r = new StreamReader(Console.OpenStandardInput(), Encoding.UTF8);
        return await r.ReadToEndAsync();
    }

    static void Stderr(string text)
    {
        var bytes = Encoding.UTF8.GetBytes(text + "\n");
        using var e = Console.OpenStandardError();
        e.Write(bytes);
    }

    /// <summary>
    /// `hook window --port P --token T` (SessionStart, UserPromptSubmit; async): tells Pebble which window runs this
    /// session (the terminal or editor among this hook's parents), for "jump to terminal".
    /// `hook reply --port P --token T` (Stop; asyncRewake): waits until you reply in the island; your text goes to
    /// stderr with exit 2, which wakes Claude with it. Exit 0: nothing to send.
    /// `hook relay --agent A --port P --token T [--reply continue]` (Gemini CLI, Cursor): passes the hook's JSON to Pebble
    /// with the agent's process id, then always prints what the agent expects back (`{}`, or `{"continue":true}`), also
    /// when Pebble is not running: an agent must never be blocked by Pebble.
    /// `hook status --port P --token T [--then-b64 B]` (Claude Code's status line): gives Pebble the usage for its ring;
    /// with --then-b64 it also runs your own status line command (base64, so no quoting can break it) and prints what
    /// that prints, so you keep your status line. Without it, prints Pebble's short line.
    /// </summary>
    public static async Task<int> Run(string kind, Dictionary<string, string> o)
    {
        var input = "";
        try { input = await Stdin(); } catch { }
        if (kind == "status") return await Status(input, o);
        if (kind == "relay")
        {
            await Relay(input, o);
            using var stdout = Console.OpenStandardOutput();
            stdout.Write(Encoding.UTF8.GetBytes(o.GetValueOrDefault("reply") == "continue" ? "{\"continue\":true}\n" : "{}\n"));
            return 0;
        }
        try
        {
            var sid = JsonNode.Parse(input)?["session_id"]?.GetValue<string>();
            if (string.IsNullOrEmpty(sid) || !o.TryGetValue("port", out var port) || !o.TryGetValue("token", out var token)) return 0;
            var url = $"http://127.0.0.1:{port}";
            if (kind == "window")
            {
                var (pid, hwnd) = Windows.WindowOfTree((uint)Environment.ProcessId, tryConsole: true);
                if (pid == 0) return 0;
                using var http = Client(token, TimeSpan.FromSeconds(3));
                var chain = new JsonArray();
                foreach (var a in Windows.Ancestors((uint)Environment.ProcessId).Skip(1)) chain.Add((JsonNode)JsonValue.Create(a));
                var body = new JsonObject { ["session_id"] = sid, ["pid"] = pid, ["hwnd"] = (long)hwnd, ["process"] = Windows.NameOf(pid), ["chain"] = chain }.ToJsonString();
                await http.PostAsync(url + "/window", new StringContent(body, Encoding.UTF8, "application/json"));
                return 0;
            }
            if (kind == "reply")
            {
                using var http = Client(token, TimeSpan.FromSeconds(1800));
                var answer = JsonNode.Parse(await http.GetStringAsync(url + "/wait?session=" + Uri.EscapeDataString(sid)))?["reply"]?.GetValue<string>();
                if (string.IsNullOrWhiteSpace(answer)) return 0;
                Stderr(answer);
                return 2;
            }
        }
        catch { /* Pebble closed, timed out, or answered elsewhere */ }
        return 0;
    }

    static async Task<int> Status(string input, Dictionary<string, string> o)
    {
        // your own status line runs at the same time as the report to Pebble: the line stays as quick as it was
        Task<string>? own = null;
        if (o.TryGetValue("then-b64", out var b64))
            try { own = RunOwn(Encoding.UTF8.GetString(Convert.FromBase64String(b64)), input); } catch { }
        var line = "";
        try
        {
            if (o.TryGetValue("port", out var port) && o.TryGetValue("token", out var token))
            {
                using var http = Client(token, TimeSpan.FromSeconds(2));
                var res = await http.PostAsync($"http://127.0.0.1:{port}/status", new StringContent(input, Encoding.UTF8, "application/json"));
                line = await res.Content.ReadAsStringAsync();
            }
        }
        catch { /* Pebble not running: your own line still shows */ }
        if (own != null) try { line = await own; } catch { line = ""; }
        using var stdout = Console.OpenStandardOutput();
        stdout.Write(Encoding.UTF8.GetBytes(line.TrimEnd() + "\n"));
        return 0;
    }

    /// <summary>Your own status line command, given the same JSON on stdin; what it prints.</summary>
    static async Task<string> RunOwn(string command, string input)
    {
        // commands written for bash (~, $VAR, .sh) run in Git Bash, the way Claude Code runs them; others in cmd
        var bashy = command.Contains('~') || command.Contains('$') || command.Contains(".sh");
        var psi = bashy ? new ProcessStartInfo("bash.exe") : new ProcessStartInfo("cmd.exe");
        if (bashy) { psi.ArgumentList.Add("-c"); psi.ArgumentList.Add(command); }
        else psi.Arguments = "/d /s /c \"" + command + "\"";
        psi.RedirectStandardInput = psi.RedirectStandardOutput = true;
        psi.UseShellExecute = false;
        psi.CreateNoWindow = true;
        psi.StandardOutputEncoding = Encoding.UTF8;
        using var p = Process.Start(psi)!;
        // read while writing: a command that never reads its stdin would otherwise block a big JSON (and its output)
        var output = p.StandardOutput.ReadToEndAsync();
        try { await p.StandardInput.WriteAsync(input); p.StandardInput.Close(); } catch (IOException) { /* it didn't want it */ }
        await output;
        await p.WaitForExitAsync();
        return output.Result;
    }

    static async Task Relay(string input, Dictionary<string, string> o)
    {
        try
        {
            if (!o.TryGetValue("port", out var port) || !o.TryGetValue("token", out var token) || !o.TryGetValue("agent", out var agent)) return;
            var body = JsonNode.Parse(input)?.AsObject();
            if (body == null) return;
            body["_pid"] = Windows.ParentOf((uint)Environment.ProcessId); // the agent (or the shell it started us from)
            using var http = Client(token, TimeSpan.FromSeconds(3));
            await http.PostAsync($"http://127.0.0.1:{port}/hook?agent={Uri.EscapeDataString(agent)}", new StringContent(body.ToJsonString(), Encoding.UTF8, "application/json"));
        }
        catch { /* Pebble not running: the agent goes on as if nothing happened */ }
    }

    /// <summary>
    /// `pebble notify "Build done" [--kind done|error|running] [--title CI]`
    /// `pebble ask "Ship it?" [--options Yes,No] [--title Deploy]`  → prints your answer (exit 1 when unanswered)
    /// Exit 2 when Pebble is not running.
    /// </summary>
    public static async Task<int> Cli(string[] args)
    {
        if (args.Length < 2 || (args[0] != "notify" && args[0] != "ask"))
        {
            Console.WriteLine("usage: pebble notify \"text\" [--kind done|error|running] [--title T]\n       pebble ask \"question\" [--options A,B] [--title T]");
            return 64;
        }
        var opts = Options(args.Skip(2).ToArray());
        if (Pebble() is not { } cfg) { Stderr("Pebble is not set up on this PC (start it once)."); return 2; }
        var (port, token) = cfg;
        try
        {
            if (args[0] == "notify") { await Notify(port, token, args[1], opts.GetValueOrDefault("kind", "done"), opts.GetValueOrDefault("title", "")); return 0; }
            var options = opts.GetValueOrDefault("options", "").Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            var answer = await Ask(port, token, args[1], options, opts.GetValueOrDefault("title", ""));
            if (string.IsNullOrEmpty(answer)) return 1;
            using var o = Console.OpenStandardOutput();
            o.Write(Encoding.UTF8.GetBytes(answer + "\n"));
            return 0;
        }
        catch (HttpRequestException e) when (e.StatusCode == null) { Stderr("Pebble is not running."); return 2; }
    }

    /// <summary>Pebble's port and token from %APPDATA%\Pebble (%APPDATA% first, as Electron and scripts see it), or the Store
    /// version's %USERPROFILE%\.pebble; null when neither has one.</summary>
    public static (int port, string token)? Pebble()
    {
        var appData = Environment.GetEnvironmentVariable("APPDATA") is { Length: > 0 } a ? a : Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        var dir = Path.Combine(appData, "Pebble");
        if (!File.Exists(Path.Combine(dir, "hook-token"))) dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".pebble");
        string token;
        try { token = File.ReadAllText(Path.Combine(dir, "hook-token")).Trim(); } catch { return null; }
        var port = 47901;
        try { port = JsonNode.Parse(File.ReadAllText(Path.Combine(dir, "settings.json")))?["server"]?["port"]?.GetValue<int>() ?? port; } catch { }
        return (port, token);
    }

    public static async Task Notify(int port, string token, string text, string kind, string title)
    {
        using var http = Client(token, TimeSpan.FromSeconds(5));
        var body = new JsonObject { ["text"] = text, ["kind"] = kind, ["title"] = title };
        (await http.PostAsync($"http://127.0.0.1:{port}/notify", new StringContent(body.ToJsonString(), Encoding.UTF8, "application/json"))).EnsureSuccessStatusCode();
    }

    /// <summary>Asks in the island and waits up to 10 minutes; null when nobody answered.</summary>
    public static async Task<string?> Ask(int port, string token, string question, IEnumerable<string> options, string title, CancellationToken ct = default)
    {
        using var wait = Client(token, TimeSpan.FromSeconds(600));
        var list = new JsonArray();
        foreach (var x in options) list.Add((JsonNode)JsonValue.Create(x));
        var ask = new JsonObject { ["question"] = question, ["options"] = list, ["title"] = title };
        var res = await wait.PostAsync($"http://127.0.0.1:{port}/ask", new StringContent(ask.ToJsonString(), Encoding.UTF8, "application/json"), ct);
        var answer = JsonNode.Parse(await res.Content.ReadAsStringAsync(ct))?["answer"]?.GetValue<string>();
        return string.IsNullOrEmpty(answer) ? null : answer;
    }

    /// <summary>"--port 1 -Title x" → {port: 1, title: x} (keys lower-case; -X and --x both work).</summary>
    public static Dictionary<string, string> Options(string[] args)
    {
        var o = new Dictionary<string, string>();
        for (int i = 0; i < args.Length; i++)
            if (args[i].StartsWith('-') && i + 1 < args.Length) o[args[i].TrimStart('-').ToLowerInvariant()] = args[++i];
        return o;
    }
}
