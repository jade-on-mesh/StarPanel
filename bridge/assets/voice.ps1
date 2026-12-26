# StarScreen voice helper: Windows' built-in speech recognition and text-to-speech (System.Speech).
# Started by the bridge with --voice or --speech. Reads lines from the bridge on stdin:
#   MIC <device name>                           (listen to this input instead of the default; send before PHRASES)
#   CHIME <wav file>                           (the acknowledgement sound; send before PHRASES)
#   AWAKE 1|0                                  (commands alone are heard, without the wake word, until AWAKE 0)
#   PAUSE [<phrase>|<phrase>...]               (stay silent except for these; PAUSE alone resumes)
#   CALL <phrase 1>|<phrase 2>|...             (the companion's name: always heard, never chimes; send before PHRASES)
#   QUIET <phrase 1>|<phrase 2>|...            (no chime for these: they answer in words; send before PHRASES)
#   PHRASES <wake>|<phrase 1>|<phrase 2>|...   (recognise "<wake> <phrase>")
#   SAY <text>                                  (speak)
#   VOICE <name fragment>                       (pick a voice)
#   VOLUME <0-100>                              (how loud)
# and writes lines for the bridge on stdout:
#   READY | NOREC <reason> | INFO <text> | HEARD <phrase>|<confidence> | MISSED <best guess>|<confidence>
#   | PROBLEM <NoSignal|TooSoft> | LEVEL <loudest 0-100 in the last 5 s>
# With -ListMics it prints the audio inputs ("MIC <name>", one a line) and exits.
param([switch]$ListMics)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

# Audio inputs and capture from a chosen one (winmm waveIn), fed to the recogniser as a stream.
Add-Type -AssemblyName System.Speech
$speechDll = [System.Speech.Recognition.SpeechRecognitionEngine].Assembly.Location
Add-Type -ReferencedAssemblies $speechDll -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class SpMic {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct WAVEINCAPS { public ushort wMid, wPid; public uint vDriverVersion; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string szPname; public uint dwFormats; public ushort wChannels, wReserved1; }
    [StructLayout(LayoutKind.Sequential)]
    struct WAVEFORMATEX { public ushort wFormatTag, nChannels; public uint nSamplesPerSec, nAvgBytesPerSec; public ushort nBlockAlign, wBitsPerSample, cbSize; }
    [StructLayout(LayoutKind.Sequential)]
    struct WAVEHDR { public IntPtr lpData; public uint dwBufferLength, dwBytesRecorded; public IntPtr dwUser; public uint dwFlags, dwLoops; public IntPtr lpNext, reserved; }

    [DllImport("winmm.dll")] static extern uint waveInGetNumDevs();
    [DllImport("winmm.dll", CharSet = CharSet.Unicode, EntryPoint = "waveInGetDevCapsW")] static extern int waveInGetDevCaps(UIntPtr id, ref WAVEINCAPS caps, uint size);
    [DllImport("winmm.dll")] static extern int waveInOpen(out IntPtr h, uint id, ref WAVEFORMATEX fmt, IntPtr cb, IntPtr inst, uint flags);
    [DllImport("winmm.dll")] static extern int waveInPrepareHeader(IntPtr h, IntPtr hdr, uint size);
    [DllImport("winmm.dll")] static extern int waveInAddBuffer(IntPtr h, IntPtr hdr, uint size);
    [DllImport("winmm.dll")] static extern int waveInStart(IntPtr h);

    public static string[] Names() {
        var list = new List<string>();
        uint n = waveInGetNumDevs();
        for (uint i = 0; i < n; i++) {
            var c = new WAVEINCAPS();
            if (waveInGetDevCaps((UIntPtr)i, ref c, (uint)Marshal.SizeOf(c)) == 0) list.Add(c.szPname);
        }
        return list.ToArray();
    }

    // The device whose name starts with (or equals) the one asked for; -1 = not found.
    public static int Find(string want) {
        var names = Names();
        for (int i = 0; i < names.Length; i++) if (string.Equals(names[i], want, StringComparison.OrdinalIgnoreCase)) return i;
        for (int i = 0; i < names.Length; i++) if (want.StartsWith(names[i], StringComparison.OrdinalIgnoreCase) || names[i].StartsWith(want, StringComparison.OrdinalIgnoreCase)) return i;
        return -1;
    }

    // What the capture got: bytes so far and the loudest sample since the last report.
    public static long Bytes;
    public static int Peak;

    // 16 kHz, 16-bit, mono sound that StarScreen captures itself (the way Vosk hears it) and sends
    // over 127.0.0.1: some headsets give this helper's own capture nothing but silence.
    public static Stream FromStarScreen(int port) {
        var stream = new MicStream();
        var client = new System.Net.Sockets.TcpClient();
        client.Connect(System.Net.IPAddress.Loopback, port);
        var ns = client.GetStream();
        var t = new Thread(() => {
            var buf = new byte[3200];
            try {
                while (true) {
                    int n = ns.Read(buf, 0, buf.Length);
                    if (n <= 0) break;
                    if ((n & 1) == 1) { int m = ns.Read(buf, n, 1); if (m > 0) n += m; }
                    stream.Push(buf, n);
                    Bytes += n;
                    for (int k = 0; k + 1 < n; k += 2) { int v = Math.Abs((int)BitConverter.ToInt16(buf, k)); if (v > Peak) Peak = v; }
                }
            } catch { }
        });
        t.IsBackground = true;
        t.Start();
        return stream;
    }

    // 16 kHz, 16-bit, mono from device `id` into the returned stream (Windows converts the rate).
    public static Stream Capture(int id) {
        var stream = new MicStream();
        var fmt = new WAVEFORMATEX { wFormatTag = 1, nChannels = 1, nSamplesPerSec = 16000, wBitsPerSample = 16, nBlockAlign = 2, nAvgBytesPerSec = 32000, cbSize = 0 };
        var ready = new AutoResetEvent(false);
        IntPtr h;
        const uint CALLBACK_EVENT = 0x00050000, WAVE_MAPPED = 0x0004;
        // Through the wave mapper, so Windows converts from the device's own format (often 48 kHz
        // stereo on USB and wireless headsets) rather than the device being asked for 16 kHz mono.
        int r = waveInOpen(out h, (uint)id, ref fmt, ready.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, CALLBACK_EVENT | WAVE_MAPPED);
        if (r != 0) r = waveInOpen(out h, (uint)id, ref fmt, ready.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, CALLBACK_EVENT);
        if (r != 0) throw new Exception("can't open the microphone (error " + r + ")");
        int hsz = Marshal.SizeOf(typeof(WAVEHDR));
        var hdrs = new IntPtr[4];
        for (int i = 0; i < hdrs.Length; i++) {
            var w = new WAVEHDR { lpData = Marshal.AllocHGlobal(3200), dwBufferLength = 3200 };
            hdrs[i] = Marshal.AllocHGlobal(hsz);
            Marshal.StructureToPtr(w, hdrs[i], false);
            waveInPrepareHeader(h, hdrs[i], (uint)hsz);
            waveInAddBuffer(h, hdrs[i], (uint)hsz);
        }
        waveInStart(h);
        var t = new Thread(() => {
            var buf = new byte[3200];
            while (true) {
                ready.WaitOne(250);
                foreach (var p in hdrs) {
                    var w = (WAVEHDR)Marshal.PtrToStructure(p, typeof(WAVEHDR));
                    if ((w.dwFlags & 1) == 0) continue;  // WHDR_DONE
                    int n = (int)w.dwBytesRecorded;
                    if (n > 0) {
                        Marshal.Copy(w.lpData, buf, 0, n);
                        stream.Push(buf, n);
                        Bytes += n;
                        for (int k = 0; k + 1 < n; k += 2) { int v = Math.Abs((int)BitConverter.ToInt16(buf, k)); if (v > Peak) Peak = v; }
                    }
                    w.dwFlags &= ~1u;   // not done: it goes back in the queue
                    Marshal.StructureToPtr(w, p, false);
                    waveInAddBuffer(h, p, (uint)hsz);
                }
            }
        });
        t.IsBackground = true;
        t.Start();
        return stream;
    }
}

// The acknowledgement chime: a short, soft two-note blip, made once and played from memory.
public static class SpChime {
    static System.Media.SoundPlayer player;
    // The acknowledgement sound StarScreen gives (a WAV file); the built-in blip without one.
    public static string Path = "";
    // When the microphone last heard speech: the sound waits until the speaker has stopped.
    static long lastLoud;
    public static void Level(int level) { if (level >= 8) lastLoud = DateTime.UtcNow.Ticks; }
    public static void Play() {
        System.Threading.ThreadPool.QueueUserWorkItem(_ => {
            var start = DateTime.UtcNow;
            while ((DateTime.UtcNow.Ticks - lastLoud) / TimeSpan.TicksPerMillisecond < 400
                   && (DateTime.UtcNow - start).TotalMilliseconds < 3000)
                Thread.Sleep(30);
            PlayNow();
        });
    }
    static void PlayNow() {
        try {
            if (player == null && Path.Length > 0 && File.Exists(Path)) {
                player = new System.Media.SoundPlayer(Path);
                player.Load();
            }
            if (player == null) {
                const int rate = 22050;
                int n1 = rate * 45 / 1000, n2 = rate * 60 / 1000, n = n1 + n2;
                var ms = new MemoryStream();
                var w = new BinaryWriter(ms);
                w.Write(new char[] { 'R', 'I', 'F', 'F' }); w.Write(36 + n * 2);
                w.Write(new char[] { 'W', 'A', 'V', 'E', 'f', 'm', 't', ' ' }); w.Write(16);
                w.Write((short)1); w.Write((short)1); w.Write(rate); w.Write(rate * 2); w.Write((short)2); w.Write((short)16);
                w.Write(new char[] { 'd', 'a', 't', 'a' }); w.Write(n * 2);
                for (int i = 0; i < n; i++) {
                    bool first = i < n1;
                    int k = first ? i : i - n1, len = first ? n1 : n2;
                    double f = first ? 1320.0 : 1760.0;
                    double env = Math.Min(1.0, Math.Min(k / (rate * 0.004), (len - k) / (rate * 0.012)));
                    w.Write((short)(Math.Sin(2 * Math.PI * f * k / rate) * env * 6500));
                }
                ms.Position = 0;
                player = new System.Media.SoundPlayer(ms);
                player.Load();
            }
            player.Play();  // returns at once; the sound plays on its own
        } catch { }
    }
}

// The recogniser, with its events handled here (not through PowerShell's event queue) and every
// line written straight to the bridge.
public static class SpRec {
    static readonly object gate = new object();
    static System.Speech.Recognition.SpeechRecognitionEngine rec;
    static string wakeLower = "";
    static bool chimed;
    // Commands that answer in words instead of the chime (the voice companion's "Yes?").
    public static string[] Quiet = new string[0];
    // After "stop listening": only this phrase chimes (empty = listening normally).
    public static string PausedFor = "";
    static void ChimeUnlessQuiet(string phrase) {
        string p = phrase.ToLowerInvariant().Trim();
        if (wakeLower.Length > 0 && p.StartsWith(wakeLower + " ")) p = p.Substring(wakeLower.Length + 1);
        if (PausedFor.Length > 0) { if (Array.IndexOf(PausedFor.Split('|'), p) >= 0) SpChime.Play(); return; }
        if (Array.IndexOf(Quiet, p) < 0) SpChime.Play();
    }
    static int levelPeak;
    static System.Speech.Recognition.Grammar wakeOnly, cmdOnly, callOnly;
    public static string[] Calls = new string[0];
    static System.Threading.Timer window;

    // After the wake word alone: the commands alone are heard for 6 seconds.
    // Once the wake word has been heard this session, commands alone are heard until the game closes.
    public static bool Awake;
    public static void SetAwake(bool on) {
        Awake = on;
        if (on) { if (cmdOnly != null) cmdOnly.Enabled = true; if (window != null) window.Dispose(); window = null; }
        else CloseWindow();
    }
    static void OpenWindow() {
        if (cmdOnly == null) return;
        if (Awake) { cmdOnly.Enabled = true; return; }
        cmdOnly.Enabled = true;
        if (window != null) window.Dispose();
        window = new System.Threading.Timer(_ => CloseWindow(), null, 6000, System.Threading.Timeout.Infinite);
    }
    static void CloseWindow() {
        if (Awake) return;
        if (cmdOnly != null && cmdOnly.Enabled) cmdOnly.Enabled = false;
    }
    public static void Say(string line) { lock (gate) { Console.Out.WriteLine(line); Console.Out.Flush(); } }

    // The recogniser Windows is set to (Settings > Time & language > Speech), else one for the
    // display language, else the first one installed.
    static System.Speech.Recognition.SpeechRecognitionEngine Make() {
        try { return new System.Speech.Recognition.SpeechRecognitionEngine(); } catch { }
        var all = System.Speech.Recognition.SpeechRecognitionEngine.InstalledRecognizers();
        foreach (var r in all) if (r.Culture.Name == System.Globalization.CultureInfo.CurrentUICulture.Name) return new System.Speech.Recognition.SpeechRecognitionEngine(r);
        foreach (var r in all) if (r.Culture.TwoLetterISOLanguageName == "en") return new System.Speech.Recognition.SpeechRecognitionEngine(r);
        if (all.Count > 0) return new System.Speech.Recognition.SpeechRecognitionEngine(all[0]);
        return null;
    }

    public static string Start(string wake, string[] phrases, string mic, int audioPort) {
        var all = System.Speech.Recognition.SpeechRecognitionEngine.InstalledRecognizers();
        var names = new List<string>();
        foreach (var r in all) names.Add(r.Description + " [" + r.Culture.Name + "]");
        Say("INFO speech recognisers installed: " + (names.Count == 0 ? "none" : string.Join("; ", names.ToArray())));
        rec = Make();
        if (rec == null) return "no speech recogniser is installed (Settings > Time & language > Speech, add a speech language)";
        Say("INFO using " + rec.RecognizerInfo.Description + " [" + rec.RecognizerInfo.Culture.Name + "]");
        // Three grammars: the wake word with a command ("computer gear down"), the wake word alone
        // (a tone, then the command within a few seconds), and the commands alone, switched on only
        // in those few seconds so nothing else you say sets them off.
        var culture = rec.RecognizerInfo.Culture;
        var choices = new System.Speech.Recognition.Choices();
        foreach (var p in phrases) if (p.Length > 0) choices.Add(p);
        var gb = new System.Speech.Recognition.GrammarBuilder();
        gb.Culture = culture;
        if (wake.Length > 0) gb.Append(wake);
        gb.Append(choices);
        var full = new System.Speech.Recognition.Grammar(gb);
        full.Name = "full";
        rec.LoadGrammar(full);
        if (wake.Length > 0) {
            var wb = new System.Speech.Recognition.GrammarBuilder(wake);
            wb.Culture = culture;
            wakeOnly = new System.Speech.Recognition.Grammar(wb);
            wakeOnly.Name = "wake";
            rec.LoadGrammar(wakeOnly);
            var cb = new System.Speech.Recognition.GrammarBuilder(choices);
            cb.Culture = culture;
            cmdOnly = new System.Speech.Recognition.Grammar(cb);
            cmdOnly.Name = "cmd";
            cmdOnly.Enabled = false;
            rec.LoadGrammar(cmdOnly);
        }
        if (Calls.Length > 0) {
            var callChoices = new System.Speech.Recognition.Choices();
            foreach (var callPhrase in Calls) if (callPhrase.Length > 0) callChoices.Add(callPhrase);
            var callBuilder = new System.Speech.Recognition.GrammarBuilder();
            callBuilder.Culture = culture;
            if (wake.Length > 0) callBuilder.Append(wake, 0, 1);
            callBuilder.Append(callChoices);
            callOnly = new System.Speech.Recognition.Grammar(callBuilder);
            callOnly.Name = "call";
            rec.LoadGrammar(callOnly);
            // Her name and a command in one breath: "nova, play the radio".
            var withBuilder = new System.Speech.Recognition.GrammarBuilder();
            withBuilder.Culture = culture;
            withBuilder.Append(callChoices);
            withBuilder.Append(choices);
            var callWith = new System.Speech.Recognition.Grammar(withBuilder);
            callWith.Name = "callwith";
            rec.LoadGrammar(callWith);
        }
        int id = mic.Length > 0 ? SpMic.Find(mic) : -1;
        string micName = id >= 0 ? SpMic.Names()[id] : (mic.Length > 0 ? mic : "the default microphone");
        bool fed = false;
        if (audioPort > 0) {
            try {
                var fmt0 = new System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, System.Speech.AudioFormat.AudioBitsPerSample.Sixteen, System.Speech.AudioFormat.AudioChannel.Mono);
                rec.SetInputToAudioStream(SpMic.FromStarScreen(audioPort), fmt0);
                Say("INFO listening to " + micName + " (captured by StarScreen)");
                fed = true;
            } catch (Exception ex) {
                Say("INFO StarScreen's capture didn't connect (" + ex.Message + "): capturing here");
            }
        }
        if (fed) {
        } else if (id >= 0) {
            var fmt = new System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, System.Speech.AudioFormat.AudioBitsPerSample.Sixteen, System.Speech.AudioFormat.AudioChannel.Mono);
            rec.SetInputToAudioStream(SpMic.Capture(id), fmt);
            Say("INFO listening to " + SpMic.Names()[id]);
        } else {
            if (mic.Length > 0) Say("INFO '" + mic + "' isn't plugged in: listening to the Windows default microphone");
            rec.SetInputToDefaultAudioDevice();
            Say("INFO listening to the Windows default microphone (Settings > System > Sound > Input)");
        }
        wakeLower = wake.ToLowerInvariant();
        string wakeText = wake;
        rec.SpeechRecognized += (s, e) => {
            string conf = e.Result.Confidence.ToString("0.00", System.Globalization.CultureInfo.InvariantCulture);
            string g = e.Result.Grammar != null ? e.Result.Grammar.Name : "full";
            if (g == "wake") {
                if (PausedFor.Length == 0) SpChime.Play();
                chimed = false;
                Say("WAKE");
                OpenWindow();
                return;
            }
            chimed = false;
            if (g == "call") {
                if (PausedFor.Length > 0) return;
                CloseWindow();
                string calledText = e.Result.Text;
                if (wakeLower.Length > 0 && calledText.ToLowerInvariant().StartsWith(wakeLower + " ")) calledText = calledText.Substring(wakeLower.Length + 1);
                Say("HEARD " + calledText + "|" + conf);
                return;
            }
            if (g == "callwith" && PausedFor.Length > 0) return;
            if (g == "cmd") { CloseWindow(); ChimeUnlessQuiet(e.Result.Text); Say("HEARD " + wakeText + " " + e.Result.Text + "|" + conf); return; }
            CloseWindow();
            ChimeUnlessQuiet(e.Result.Text);
            Say("HEARD " + e.Result.Text + "|" + conf);
        };
        rec.SpeechHypothesized += (s, e) => {
            if (!chimed && wakeLower.Length > 0 && e.Result.Text.ToLowerInvariant().StartsWith(wakeLower)) { chimed = true; Say("WAKE"); }
        };
        rec.SpeechRecognitionRejected += (s, e) => {
            chimed = false;
            var best = e.Result != null && e.Result.Alternates.Count > 0 ? e.Result.Alternates[0] : null;
            if (best != null && best.Text.Length > 0)
                Say("MISSED " + best.Text + "|" + best.Confidence.ToString("0.00", System.Globalization.CultureInfo.InvariantCulture));
        };
        rec.AudioSignalProblemOccurred += (s, e) => {
            if (e.AudioSignalProblem == System.Speech.Recognition.AudioSignalProblem.NoSignal || e.AudioSignalProblem == System.Speech.Recognition.AudioSignalProblem.TooSoft)
                Say("PROBLEM " + e.AudioSignalProblem);
        };
        rec.AudioLevelUpdated += (s, e) => { SpChime.Level(e.AudioLevel); if (e.AudioLevel > levelPeak) levelPeak = e.AudioLevel; };
        bool named = id >= 0 || fed;
        var t = new Thread(() => {
            long lastBytes = 0;
            while (true) {
                Thread.Sleep(5000);
                int lvl = levelPeak;
                if (named) {
                    // The microphone's own sound, as captured, whatever the recogniser makes of it.
                    int raw = (int)Math.Min(100, Math.Sqrt(SpMic.Peak / 32767.0) * 100);
                    long b = SpMic.Bytes;
                    if (b == lastBytes) Say("INFO no sound data from " + micName + " (Windows gives StarScreen nothing from it)");
                    else if (SpMic.Peak == 0) Say("INFO " + micName + " sends silence: check Windows' microphone privacy settings and that it isn't muted");
                    lastBytes = b;
                    SpMic.Peak = 0;
                    if (raw > lvl) lvl = raw;
                }
                Say("LEVEL " + lvl);
                levelPeak = 0;
            }
        });
        t.IsBackground = true;
        t.Start();
        rec.RecognizeAsync(System.Speech.Recognition.RecognizeMode.Multiple);
        return null;
    }
}

// A stream the recogniser reads from: blocks until sound arrives, never ends.
public class MicStream : Stream {
    readonly Queue<byte[]> q = new Queue<byte[]>();
    byte[] cur; int pos;
    public void Push(byte[] b, int n) { var c = new byte[n]; Buffer.BlockCopy(b, 0, c, 0, n); lock (q) { q.Enqueue(c); if (q.Count > 100) q.Dequeue(); Monitor.PulseAll(q); } }
    // Always the whole amount asked for: the recogniser takes a short read as the end of the sound
    // and stops listening for good (it started, then never heard a word).
    public override int Read(byte[] buffer, int offset, int count) {
        int done = 0;
        while (done < count) {
            lock (q) {
                while ((cur == null || pos >= cur.Length) && q.Count == 0) Monitor.Wait(q);
                if (cur == null || pos >= cur.Length) { cur = q.Dequeue(); pos = 0; }
            }
            int n = Math.Min(count - done, cur.Length - pos);
            Buffer.BlockCopy(cur, pos, buffer, offset + done, n);
            pos += n;
            done += n;
        }
        return done;
    }
    public override bool CanRead { get { return true; } }
    public override bool CanSeek { get { return false; } }
    public override bool CanWrite { get { return false; } }
    public override long Length { get { return long.MaxValue; } }
    public override long Position { get { return 0; } set { } }
    public override void Flush() { }
    public override long Seek(long o, SeekOrigin s) { return 0; }
    public override void SetLength(long v) { }
    public override void Write(byte[] b, int o, int c) { }
}
'@

if ($ListMics) {
    foreach ($n in [SpMic]::Names()) { [Console]::Out.WriteLine("MIC $n") }
    exit 0
}

Add-Type -AssemblyName System.Speech
$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
$synth.Rate = 1
$rec = $null
$mic = ''
$audioPort = 0

function Start-Recognizer($line) {
    $parts = $line.Substring(8).Split('|')
    $wake = $parts[0]
    $phrases = [string[]]@($parts[1..($parts.Length - 1)] | Where-Object { $_ -ne '' })
    try {
        $err = [SpRec]::Start($wake, $phrases, $mic, $audioPort)
        if ($err) { [SpRec]::Say("NOREC $err"); return $null }
        [SpRec]::Say('READY')
        return $true
    } catch {
        [SpRec]::Say("NOREC $($_.Exception.Message)")
        return $null
    }
}

$stdin = [Console]::In
while ($true) {
    $line = $stdin.ReadLine()
    if ($null -eq $line) { break }
    if ($line.StartsWith('MIC ')) { $mic = $line.Substring(4).Trim() }
    elseif ($line.StartsWith('AUDIO ')) { $p = 0; if ([int]::TryParse($line.Substring(6).Trim(), [ref]$p)) { $audioPort = $p } }
    elseif ($line.StartsWith('CHIME ')) { [SpChime]::Path = $line.Substring(6).Trim() }
    elseif ($line.StartsWith('AWAKE ')) { [SpRec]::SetAwake($line.Substring(6).Trim() -eq '1') }
    elseif ($line.StartsWith('PAUSE')) { [SpRec]::PausedFor = $line.Substring(5).Trim().ToLowerInvariant() }
    elseif ($line.StartsWith('CALL ')) { [SpRec]::Calls = $line.Substring(5).ToLowerInvariant().Split('|') }
    elseif ($line.StartsWith('QUIET ')) { [SpRec]::Quiet = $line.Substring(6).ToLowerInvariant().Split('|') }
    elseif ($line.StartsWith('PHRASES ')) { $rec = Start-Recognizer $line }
    elseif ($line.StartsWith('SAY ')) { $synth.SpeakAsyncCancelAll(); [void]$synth.SpeakAsync($line.Substring(4)) }
    elseif ($line.StartsWith('VOLUME ')) { $vol = 0; if ([int]::TryParse($line.Substring(7).Trim(), [ref]$vol)) { $synth.Volume = [Math]::Max(0, [Math]::Min(100, $vol)) } }
    elseif ($line.StartsWith('VOICE ')) {
        $want = $line.Substring(6)
        $v = $synth.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Name -like "*$want*" } | Select-Object -First 1
        if ($v) { $synth.SelectVoice($v.VoiceInfo.Name) }
    }
}
