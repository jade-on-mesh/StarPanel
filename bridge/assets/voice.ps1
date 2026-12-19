# StarPanel voice helper: Windows' built-in speech recognition and text-to-speech (System.Speech).
# Started by the bridge with --voice or --speech. Reads lines from the bridge on stdin:
#   PHRASES <wake>|<phrase 1>|<phrase 2>|...   (recognise "<wake> <phrase>")
#   SAY <text>                                  (speak)
#   VOICE <name fragment>                       (pick a voice)
# and writes lines for the bridge on stdout:
#   READY | NOREC <reason> | HEARD <phrase>|<confidence> | ERROR <text>
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
$synth.Rate = 1
$rec = $null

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
        $r.SetInputToDefaultAudioDevice()
        Register-ObjectEvent -InputObject $r -EventName SpeechRecognized -SourceIdentifier Heard | Out-Null
        $r.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
        [Console]::Out.WriteLine('READY')
        return $r
    } catch {
        [Console]::Out.WriteLine("NOREC $($_.Exception.Message)")
        return $null
    }
}

$stdin = [Console]::In
$pending = $stdin.ReadLineAsync()
while ($true) {
    if ($pending.Wait(100)) {
        $line = $pending.Result
        if ($null -eq $line) { break }
        if ($line.StartsWith('PHRASES ')) { $rec = Start-Recognizer $line }
        elseif ($line.StartsWith('SAY ')) { $synth.SpeakAsyncCancelAll(); [void]$synth.SpeakAsync($line.Substring(4)) }
        elseif ($line.StartsWith('VOICE ')) {
            $want = $line.Substring(6)
            $v = $synth.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Name -like "*$want*" } | Select-Object -First 1
            if ($v) { $synth.SelectVoice($v.VoiceInfo.Name) }
        }
        $pending = $stdin.ReadLineAsync()
    }
    $e = Get-Event -SourceIdentifier Heard -ErrorAction SilentlyContinue | Select-Object -First 1
    while ($e) {
        $res = $e.SourceEventArgs.Result
        [Console]::Out.WriteLine("HEARD $($res.Text)|$([math]::Round($res.Confidence, 2))")
        Remove-Event -EventIdentifier $e.EventIdentifier
        $e = Get-Event -SourceIdentifier Heard -ErrorAction SilentlyContinue | Select-Object -First 1
    }
}
