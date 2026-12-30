using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using Microsoft.Win32.SafeHandles;
using Windows.Devices.Enumeration;
using Windows.Gaming.Input;
using Windows.System.Power;

namespace Pebble.Native;

// The batteries of wireless accessories, from three places, without administrator rights:
//  - Bluetooth devices that tell Windows their battery (mice, keyboards, headphones of any brand; Windows' Settings shows
//    the same number)
//  - game controllers Windows knows (Xbox and others, through Windows.Gaming.Input)
//  - Razer wireless mice and keyboards through their receiver: the request Razer Synapse makes (a HID feature report,
//    documented by the OpenRazer project)
static partial class Accessories
{
    // DEVPKEY_Bluetooth_Battery (a byte, 0-100) and DEVPKEY_Device_FriendlyName, read from the device tree directly
    // (cfgmgr32): the AOT build cannot hand Windows' device API a list of properties to fetch
    [StructLayout(LayoutKind.Sequential)] struct DEVPROPKEY { public Guid fmtid; public uint pid; }
    static readonly DEVPROPKEY BT_BATTERY = new() { fmtid = new("104EA319-6EE2-4701-BD47-8DDBF425BBE5"), pid = 2 };
    static readonly DEVPROPKEY FRIENDLY_NAME = new() { fmtid = new("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 14 };
    static readonly DEVPROPKEY DESCRIPTION = new() { fmtid = new("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 2 };
    static readonly Guid HID = new("4d1e55b2-f16f-11cf-88cb-001111000030");

    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Get_Device_Interface_List_SizeW")] private static partial int ListSize(out uint length, in Guid cls, nint id, uint flags);
    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Get_Device_Interface_ListW")] private static unsafe partial int List(in Guid cls, nint id, char* buffer, uint length, uint flags);
    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Get_Device_ID_List_SizeW")] private static partial int IdListSize(out uint length, nint filter, uint flags);
    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Get_Device_ID_ListW")] private static unsafe partial int IdList(nint filter, char* buffer, uint length, uint flags);
    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Locate_DevNodeW", StringMarshalling = StringMarshalling.Utf16)] private static partial int Locate(out uint node, string id, uint flags);
    [LibraryImport("cfgmgr32.dll", EntryPoint = "CM_Get_DevNode_PropertyW")] private static unsafe partial int Property(uint node, in DEVPROPKEY key, out uint type, byte* buffer, ref uint size, uint flags);
    [LibraryImport("kernel32.dll", EntryPoint = "CreateFileW", StringMarshalling = StringMarshalling.Utf16, SetLastError = true)] private static partial SafeFileHandle CreateFile(string path, uint access, uint share, nint security, uint disposition, uint flags, nint template);
    [LibraryImport("hid.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool HidD_SetFeature(SafeFileHandle h, byte[] buffer, int length);
    [LibraryImport("hid.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool HidD_GetFeature(SafeFileHandle h, byte[] buffer, int length);
    [LibraryImport("hid.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool HidD_GetProductString(SafeFileHandle h, byte[] buffer, int length);
    [LibraryImport("hid.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool HidD_GetPreparsedData(SafeFileHandle h, out nint data);
    [LibraryImport("hid.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static partial bool HidD_FreePreparsedData(nint data);
    [LibraryImport("hid.dll")] private static partial int HidP_GetCaps(nint data, out HIDP_CAPS caps);
    [StructLayout(LayoutKind.Sequential)] unsafe struct HIDP_CAPS { public ushort usage, usagePage, input, output, feature; public fixed ushort reserved[17]; public fixed ushort counts[10]; }

    // a Razer receiver's path → the transaction id it answers to, and its last reading
    static readonly Dictionary<string, (byte tid, string name, int level, bool charging)> razer = new(StringComparer.OrdinalIgnoreCase);
    static readonly Lock gate = new();

    /// <summary>[{ name, kind: mouse|keyboard|headset|controller|device, level: 1-100, charging?: bool }]</summary>
    public static async Task<JsonArray> Read()
    {
        var list = new JsonArray();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Add(string name, string? kind, int level, bool? charging)
        {
            name = name.Trim();
            if (level is < 1 or > 100 || name.Length == 0 || !seen.Add(name)) return; // 0: asleep or not really there
            var o = new JsonObject { ["name"] = name, ["kind"] = kind ?? KindOf(name), ["level"] = level };
            if (charging is bool c) o["charging"] = c;
            list.Add((JsonNode)o);
        }

        lock (gate) foreach (var (name, level, charging) in Razer()) Add(name, null, level, charging);
        await logitechGate.WaitAsync();
        try { foreach (var (name, kind, level, charging) in await Logitech()) Add(name, kind, level, charging); }
        catch (Exception e) { Console.Error.WriteLine("logitech batteries: " + e.Message); }
        finally { logitechGate.Release(); }
        try
        {
            foreach (var c in RawGameController.RawGameControllers)
            {
                var b = c.TryGetBatteryReport();
                if (b?.FullChargeCapacityInMilliwattHours is int full && full > 0 && b.RemainingCapacityInMilliwattHours is int left)
                    Add(c.DisplayName, "controller", (int)Math.Round(left * 100.0 / full), b.Status == BatteryStatus.Charging);
            }
        }
        catch { /* no game controller support on this Windows */ }
        try { foreach (var (name, kind, level) in Bluetooth()) Add(name, kind, level, null); }
        catch (Exception e) { Console.Error.WriteLine("bluetooth batteries: " + e.Message); }
        return list;
    }

    /// <summary>Bluetooth devices present now that tell Windows their battery. Headphones tell it on their hands-free
    /// service ("Nothing Ear (a) Hands-Free AG"): the device it belongs to gives the name, and that service means headphones.</summary>
    static unsafe List<(string name, string? kind, int level)> Bluetooth()
    {
        var found = new List<(string, string?, int)>();
        const uint PRESENT = 0x100; // CM_GETIDLIST_FILTER_PRESENT
        if (IdListSize(out var length, 0, PRESENT) != 0 || length == 0) return found;
        var buffer = new char[length];
        fixed (char* b = buffer) if (IdList(0, b, length, PRESENT) != 0) return found;
        var ids = new string(buffer).Split('\0', StringSplitOptions.RemoveEmptyEntries);
        // each Bluetooth device's own node (BTHENUM\DEV_<address>) names it; its services carry the same address
        var devices = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var id in ids)
            if (id.StartsWith(@"BTHENUM\DEV_", StringComparison.OrdinalIgnoreCase) && id.Length > 24 && Locate(out var dev, id, 0) == 0 && (Text(dev, FRIENDLY_NAME) ?? Text(dev, DESCRIPTION)) is string n)
                devices[id.Substring(12, 12)] = n;
        foreach (var id in ids)
        {
            if (!id.StartsWith("BTH", StringComparison.OrdinalIgnoreCase) || Locate(out var node, id, 0) != 0) continue;
            byte level = 0; uint size = 1;
            if (Property(node, in BT_BATTERY, out _, &level, ref size, 0) != 0) continue;
            var service = id.StartsWith(@"BTHENUM\{", StringComparison.OrdinalIgnoreCase); // a service of the device, not the device
            var address = service ? System.Text.RegularExpressions.Regex.Match(id, @"&([0-9A-F]{12})_", System.Text.RegularExpressions.RegexOptions.IgnoreCase).Groups[1].Value : "";
            var name = (address.Length > 0 && devices.TryGetValue(address, out var device) ? device : null) ?? Text(node, FRIENDLY_NAME) ?? Text(node, DESCRIPTION);
            // hands-free, headset or audio sink services: headphones
            string? kind = service && (id.Contains("{0000111E", StringComparison.OrdinalIgnoreCase) || id.Contains("{00001108", StringComparison.OrdinalIgnoreCase) || id.Contains("{0000110B", StringComparison.OrdinalIgnoreCase)) ? "headset" : null;
            if (name != null) found.Add((name, kind, level));
        }
        return found;
    }

    static unsafe string? Text(uint node, DEVPROPKEY key)
    {
        var b = stackalloc byte[512]; uint size = 512;
        return Property(node, in key, out _, b, ref size, 0) == 0 && size >= 2 ? new string((char*)b, 0, (int)size / 2 - 1) : null;
    }

    /// <summary>Tells when an accessory connects: a Bluetooth device (classic or LE) or a game controller. The ones already
    /// connected when the watch starts are not told. { name, kind }</summary>
    public static Task Watch(CancellationToken stop, Action<JsonNode> emit)
    {
        // only connected Bluetooth devices (classic or LE): one joining the list has just connected
        var watcher = DeviceInformation.CreateWatcher(
            "System.Devices.Aep.IsConnected:=System.StructuredQueryType.Boolean#True AND (System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\")",
            null, DeviceInformationKind.AssociationEndpoint);
        var ready = false;
        var told = new Dictionary<string, long>(StringComparer.OrdinalIgnoreCase); // a device seen twice (Bluetooth and controller) is told once
        void Tell(string name, string? kind)
        {
            var now = Environment.TickCount64;
            lock (told) { if (told.TryGetValue(name, out var at) && now - at < 10_000) return; told[name] = now; }
            emit(new JsonObject { ["name"] = name, ["kind"] = kind ?? KindOf(name) });
        }
        watcher.Added += (_, d) => { if (ready && d.Name.Length > 0) Tell(d.Name, null); };
        watcher.Updated += (_, _) => { }; // Windows sends Added and Removed only while Updated has a handler
        watcher.Removed += (_, _) => { };
        watcher.EnumerationCompleted += (_, _) => ready = true;
        EventHandler<RawGameController> added = (_, c) => { if (ready) Tell(c.DisplayName, "controller"); };
        try { RawGameController.RawGameControllerAdded += added; } catch { /* no game controller support */ }
        watcher.Start();
        return Task.Run(async () =>
        {
            try { await Task.Delay(Timeout.Infinite, stop); } catch (OperationCanceledException) { }
            try { watcher.Stop(); } catch { }
            try { RawGameController.RawGameControllerAdded -= added; } catch { }
        });
    }

    /// <summary>The kind of accessory, from its name (the icon on the island).</summary>
    public static string KindOf(string name)
    {
        var n = name.ToLowerInvariant();
        if (Has(n, "mouse", "viper", "deathadder", "basilisk", "naga", "orochi", "cobra", "pro click", "mx master", "mx anywhere", "g pro", "g502", "g305", "g703", "g903", "superlight", "rival", "aerox", "prime", "harpoon", "dark core", "m65", "pulsefire", "xm1", "trackball", "magic mouse"))
            return "mouse";
        if (Has(n, "keyboard", "blackwidow", "huntsman", "deathstalker", "ornata", "pro type", "mx keys", "craft", "apex", "k70", "k95", "k100", "alloy", "magic keyboard", "keychron"))
            return "keyboard";
        if (Has(n, "headset", "headphone", "earbud", "buds", "airpods", "kraken", "barracuda", "blackshark", "nari", "arctis", "virtuoso", "void", "hyperx cloud", "wh-", "wf-", "bose", "jabra", "beats"))
            return "headset";
        if (Has(n, "controller", "gamepad", "dualsense", "dualshock", "xbox", "joy-con", "8bitdo"))
            return "controller";
        return "device";
    }
    static bool Has(string n, params string[] words) => words.Any(n.Contains);

    /// <summary>Razer receivers (vendor 1532), each asked for its battery and charging. A sleeping mouse or a
    /// busy receiver misses an answer now and then: its last reading stays while the receiver is plugged in.</summary>
    static List<(string name, int level, bool charging)> Razer()
    {
        var found = new List<(string, int, bool)>();
        foreach (var path in HidPaths())
        {
            var p = path.ToLowerInvariant();
            // the control interface: the first (mi_00), or the only one when a device has a single interface
            if (!p.Contains("vid_1532") || (p.Contains("&mi_") && !p.Contains("&mi_00"))) continue;
            try
            {
                using var h = CreateFile(path, 0, 3, 0, 3, 0, 0); // no read/write access: feature reports only, shared with Synapse
                if (h.IsInvalid) continue;
                foreach (var t in razer.TryGetValue(path, out var known) ? [known.tid] : new byte[] { 0x1F, 0x3F, 0xFF })
                {
                    var battery = Ask(h, t, 0x80);
                    if (battery < 0) continue;
                    if (battery == 0) break; // the device is asleep or off
                    var name = new byte[256];
                    var title = HidD_GetProductString(h, name, name.Length) ? System.Text.Encoding.Unicode.GetString(name).TrimEnd('\0') : "Razer";
                    razer[path] = (t, title, (int)Math.Round(battery * 100 / 255.0), Ask(h, t, 0x84) == 1);
                    break;
                }
                if (razer.TryGetValue(path, out var last)) found.Add((last.name, last.level, last.charging));
            }
            catch { /* the device went away */ }
        }
        return found;
    }

    static readonly SemaphoreSlim logitechGate = new(1, 1);

    /// <summary>Logitech devices through HID++ 2.0 (as Logitech's own software; documented by the Solaar project): each
    /// device paired to a Unifying, Bolt or Lightspeed receiver (slots 1-6), or connected by itself (Bluetooth, cable).
    /// Battery from the Unified Battery feature (0x1004), else Battery Status (0x1000); name and type from 0x0005.</summary>
    static async Task<List<(string name, string? kind, int level, bool charging)>> Logitech()
    {
        var found = new List<(string, string?, int, bool)>();
        foreach (var path in HidPaths())
        {
            var p = path.ToLowerInvariant();
            if (!p.Contains("vid_046d") && !p.Contains("vid&02046d")) continue;
            using var h = CreateFile(path, 0xC0000000, 3, 0, 3, 0x40000000, 0); // read and write, shared (with G Hub), overlapped
            if (h.IsInvalid || !LongReports(h)) continue; // HID++ long messages: vendor page 0xFF00, 20 bytes
            using var fs = new FileStream(h, FileAccess.ReadWrite, 0, true);
            var receiver = !p.Contains("vid&02046d");
            foreach (byte dev in receiver ? new byte[] { 1, 2, 3, 4, 5, 6, 0xFF } : [0xFF])
            {
                var unified = await Feature(fs, dev, 0x1004);
                if (unified < 0) continue; // nothing there, or switched off
                int level = -1; var charging = false;
                if (unified > 0 && await Hidpp(fs, dev, (byte)unified, 1) is byte[] u) { level = u[4]; charging = u[6] is 1 or 2; }
                else if (await Feature(fs, dev, 0x1000) is var status and > 0 && await Hidpp(fs, dev, (byte)status, 0) is byte[] b) { level = b[4]; charging = b[6] is 1 or 2 or 4; }
                if (level is < 1 or > 100) continue;
                string? name = null, kind = null;
                if (await Feature(fs, dev, 0x0005) is var named and > 0)
                {
                    if (await Hidpp(fs, dev, (byte)named, 0) is byte[] count)
                    {
                        var text = new System.Text.StringBuilder();
                        while (text.Length < count[4] && text.Length < 60 && await Hidpp(fs, dev, (byte)named, 1, (byte)text.Length) is byte[] part)
                        {
                            var chunk = System.Text.Encoding.UTF8.GetString(part, 4, 16).TrimEnd('\0');
                            if (chunk.Length == 0) break;
                            text.Append(chunk);
                        }
                        name = text.ToString()[..Math.Min(text.Length, count[4])].Trim();
                    }
                    if (await Hidpp(fs, dev, (byte)named, 2) is byte[] type) kind = type[4] switch { 0 => "keyboard", 3 or 4 or 5 => "mouse", 8 => "headset", _ => null };
                }
                name = string.IsNullOrEmpty(name) ? "Logitech" : name.StartsWith("Logitech", StringComparison.OrdinalIgnoreCase) || name.StartsWith("G ", StringComparison.Ordinal) || name.StartsWith("MX ", StringComparison.Ordinal) ? name : "Logitech " + name;
                found.Add((name, kind, level, charging));
            }
        }
        return found;
    }

    static bool LongReports(SafeFileHandle h)
    {
        if (!HidD_GetPreparsedData(h, out var data)) return false;
        try { return HidP_GetCaps(data, out var caps) == 0x110000 && caps.usagePage == 0xFF00 && caps.output == 20; } // HIDP_STATUS_SUCCESS
        finally { HidD_FreePreparsedData(data); }
    }

    /// <summary>The device's index for a HID++ feature: 0 when it does not have it, -1 when the device did not answer.</summary>
    static async Task<int> Feature(FileStream fs, byte dev, ushort feature) =>
        await Hidpp(fs, dev, 0x00, 0, (byte)(feature >> 8), (byte)feature) is byte[] r ? r[4] : -1;

    /// <summary>One HID++ 2.0 request (long message, software id 0xA): the answer, or null (an error, or nothing within 0.5 s).</summary>
    static async Task<byte[]?> Hidpp(FileStream fs, byte dev, byte feature, byte function, params byte[] args)
    {
        var m = new byte[20];
        m[0] = 0x11; m[1] = dev; m[2] = feature; m[3] = (byte)((function << 4) | 0x0A);
        args.CopyTo(m, 4);
        using var timeout = new CancellationTokenSource(500);
        try
        {
            await fs.WriteAsync(m, timeout.Token);
            var r = new byte[20];
            while (true)
            {
                if (await fs.ReadAsync(r, timeout.Token) < 7 || r[1] != dev) continue;
                if (r[2] == 0xFF && r[3] == feature && r[4] == m[3]) return null; // the device's error for this request
                if (r[2] == feature && r[3] == m[3]) return r;
                // anything else (the receiver's own news, other software's answers) is not ours
            }
        }
        catch (OperationCanceledException) { return null; }
        catch (IOException) { return null; }
    }

    /// <summary>One Razer request (class 0x07: power): its second argument, or -1 when the device did not answer it.</summary>
    static int Ask(SafeFileHandle h, byte tid, byte id)
    {
        var b = new byte[91]; // report id 0, then Razer's 90-byte report
        b[2] = tid; b[6] = 0x02; b[7] = 0x07; b[8] = id;
        byte crc = 0;
        for (var i = 3; i < 89; i++) crc ^= b[i];
        b[89] = crc;
        if (!HidD_SetFeature(h, b, b.Length)) return -1;
        Thread.Sleep(60); // the receiver needs a moment to ask the device
        var r = new byte[91];
        if (!HidD_GetFeature(h, r, r.Length)) return -1;
        return r[1] == 0x02 && r[7] == 0x07 && r[8] == id ? r[10] : -1; // status 2: done
    }

    static unsafe List<string> HidPaths()
    {
        var paths = new List<string>();
        if (ListSize(out var length, in HID, 0, 0) != 0 || length == 0) return paths;
        var buffer = new char[length];
        fixed (char* b = buffer) if (List(in HID, 0, b, length, 0) != 0) return paths;
        foreach (var p in new string(buffer).Split('\0', StringSplitOptions.RemoveEmptyEntries)) paths.Add(p);
        return paths;
    }
}
