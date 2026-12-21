# StarScreen voice helper: Windows' built-in speech recognition and text-to-speech (System.Speech).
# Started by the bridge with --voice or --speech. Reads lines from the bridge on stdin:
#   MIC <device name>                           (listen to this input instead of the default; send before PHRASES)
#   PHRASES <wake>|<phrase 1>|<phrase 2>|...   (recognise "<wake> <phrase>")
#   SAY <text>                                  (speak)
#   VOICE <name fragment>                       (pick a voice)
# and writes lines for the bridge on stdout:
#   READY | NOREC <reason> | HEARD <phrase>|<confidence> | ERROR <text>
# With -ListMics it prints the audio inputs ("MIC <name>", one a line) and exits.
param([switch]$ListMics)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

# Audio inputs and capture from a chosen one (winmm waveIn), fed to the recogniser as a stream.
Add-Type -TypeDefinition @'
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

    // 16 kHz, 16-bit, mono from device `id` into the returned stream (Windows converts the rate).
    public static Stream Capture(int id) {
        var stream = new MicStream();
        var fmt = new WAVEFORMATEX { wFormatTag = 1, nChannels = 1, nSamplesPerSec = 16000, wBitsPerSample = 16, nBlockAlign = 2, nAvgBytesPerSec = 32000, cbSize = 0 };
        var ready = new AutoResetEvent(false);
        IntPtr h;
        const uint CALLBACK_EVENT = 0x00050000;
        int r = waveInOpen(out h, (uint)id, ref fmt, ready.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, CALLBACK_EVENT);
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
                    if (n > 0) { Marshal.Copy(w.lpData, buf, 0, n); stream.Push(buf, n); }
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
    public static void Play() {
        try {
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

// A stream the recogniser reads from: blocks until sound arrives, never ends.
public class MicStream : Stream {
    readonly Queue<byte[]> q = new Queue<byte[]>();
    byte[] cur; int pos;
    public void Push(byte[] b, int n) { var c = new byte[n]; Buffer.BlockCopy(b, 0, c, 0, n); lock (q) { q.Enqueue(c); if (q.Count > 100) q.Dequeue(); Monitor.PulseAll(q); } }
    public override int Read(byte[] buffer, int offset, int count) {
        lock (q) {
            while ((cur == null || pos >= cur.Length) && q.Count == 0) Monitor.Wait(q);
            if (cur == null || pos >= cur.Length) { cur = q.Dequeue(); pos = 0; }
        }
        int n = Math.Min(count, cur.Length - pos);
        Buffer.BlockCopy(cur, pos, buffer, offset, n);
        pos += n;
        return n;
    }
    public override bool CanRead { get { return true; } }
    public override bool CanSeek { get { return false; } }
    public override bool CanWrite { get { return false; } }
    public override long Length { get { return -1; } }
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

function Start-Recognizer($line) {
    $parts = $line.Substring(8).Split('|')
    $wake = $parts[0]
    $phrases = $parts[1..($parts.Length - 1)] | Where-Object { $_ -ne '' }
    try {
        $info = [System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers() | Select-Object -First 1
        if ($null -eq $info) { [Console]::Out.WriteLine('NOREC no speech recogniser is installed (Settings > Time & language > Speech)'); return $null }
        $r = New-Object System.Speech.Recognition.SpeechRecognitionEngine($info)
        $choices = New-Object System.Speech.Recognition.Choices
        foreach ($p in $phrases) { [void]$choices.Add($p) }
        $gb = New-Object System.Speech.Recognition.GrammarBuilder
        $gb.Culture = $info.Culture
        if ($wake -ne '') { $gb.Append($wake) }
        $gb.Append($choices)
        $r.LoadGrammar((New-Object System.Speech.Recognition.Grammar($gb)))
        $id = if ($mic -ne '') { [SpMic]::Find($mic) } else { -1 }
        if ($id -ge 0) {
            $fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
            $r.SetInputToAudioStream([SpMic]::Capture($id), $fmt)
            [Console]::Out.WriteLine("INFO listening to $mic")
        } else {
            if ($mic -ne '') { [Console]::Out.WriteLine("INFO '$mic' isn't plugged in: listening to the Windows default microphone") }
            $r.SetInputToDefaultAudioDevice()
        }
        Register-ObjectEvent -InputObject $r -EventName SpeechRecognized -SourceIdentifier Heard | Out-Null
        if ($wake -ne '') {
            # The chime as soon as the wake word is heard, before the command: the recogniser's guesses
            # while you're still talking, once per sentence.
            $script:wakeLower = $wake.ToLowerInvariant()
            Register-ObjectEvent -InputObject $r -EventName SpeechHypothesized -SourceIdentifier Guess | Out-Null
            Register-ObjectEvent -InputObject $r -EventName SpeechRecognitionRejected -SourceIdentifier Rejected | Out-Null
        }
        $r.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
        [Console]::Out.WriteLine('READY')
        return $r
    } catch {
        [Console]::Out.WriteLine("NOREC $($_.Exception.Message)")
        return $null
    }
}

$script:wakeLower = ''
$chimed = $false
$stdin = [Console]::In
$pending = $stdin.ReadLineAsync()
while ($true) {
    if ($pending.Wait(25)) {
        $line = $pending.Result
        if ($null -eq $line) { break }
        if ($line.StartsWith('MIC ')) { $mic = $line.Substring(4).Trim() }
        elseif ($line.StartsWith('PHRASES ')) { $rec = Start-Recognizer $line }
        elseif ($line.StartsWith('SAY ')) { $synth.SpeakAsyncCancelAll(); [void]$synth.SpeakAsync($line.Substring(4)) }
        elseif ($line.StartsWith('VOICE ')) {
            $want = $line.Substring(6)
            $v = $synth.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Name -like "*$want*" } | Select-Object -First 1
            if ($v) { $synth.SelectVoice($v.VoiceInfo.Name) }
        }
        $pending = $stdin.ReadLineAsync()
    }
    $g = Get-Event -SourceIdentifier Guess -ErrorAction SilentlyContinue
    foreach ($x in $g) {
        if (-not $chimed -and $x.SourceEventArgs.Result.Text.ToLowerInvariant().StartsWith($script:wakeLower)) {
            [SpChime]::Play(); $chimed = $true
        }
        Remove-Event -EventIdentifier $x.EventIdentifier
    }
    $j = Get-Event -SourceIdentifier Rejected -ErrorAction SilentlyContinue
    foreach ($x in $j) { $chimed = $false; Remove-Event -EventIdentifier $x.EventIdentifier }
    $e = Get-Event -SourceIdentifier Heard -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($e) { $chimed = $false }
    while ($e) {
        $res = $e.SourceEventArgs.Result
        [Console]::Out.WriteLine("HEARD $($res.Text)|$([math]::Round($res.Confidence, 2))")
        Remove-Event -EventIdentifier $e.EventIdentifier
        $e = Get-Event -SourceIdentifier Heard -ErrorAction SilentlyContinue | Select-Object -First 1
    }
}
