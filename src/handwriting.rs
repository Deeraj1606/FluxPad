//! Offline Windows 10 & 11 Handwriting Recognizer bridge.
//! Uses Microsoft's built-in `Windows.UI.Input.Inking.InkRecognizerContainer` via a
//! persistent PowerShell host — zero external models, zero downloads, 100% offline!

use crate::core::Point;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Mutex, OnceLock},
};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null = [Windows.UI.Input.Inking.InkRecognizerContainer, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $null = [Windows.UI.Input.Inking.InkStrokeContainer, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $null = [Windows.UI.Input.Inking.InkStrokeBuilder, Windows.UI.Input.Inking, ContentType=WindowsRuntime]
    $null = [Windows.Foundation.Point, Windows.Foundation, ContentType=WindowsRuntime]
    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
    function Await($op, $t) {
        $netTask = $asTaskGeneric.MakeGenericMethod($t).Invoke($null, @($op))
        $netTask.Wait(-1) | Out-Null
        return $netTask.Result
    }
    $rec = New-Object Windows.UI.Input.Inking.InkRecognizerContainer
    $recs = $rec.GetRecognizers()
    if ($recs.Count -eq 0) { throw 'No Windows handwriting recognizer installed' }
    $preferred = $recs | Where-Object { $_.Name -match 'English' } | Select-Object -First 1
    if ($preferred) { $rec.SetDefaultRecognizer($preferred) }
    [Console]::WriteLine('READY ' + ($preferred.Name))
    while ($null -ne ($line = [Console]::ReadLine())) {
        try {
            $trim = $line.Trim()
            if ($trim.Length -eq 0) { [Console]::WriteLine('OK '); continue }
            $container = New-Object Windows.UI.Input.Inking.InkStrokeContainer
            $builder = New-Object Windows.UI.Input.Inking.InkStrokeBuilder
            $strokes = $trim.Split('|')
            foreach ($st in $strokes) {
                if ($st.Length -eq 0) { continue }
                $pts = New-Object 'System.Collections.Generic.List[Windows.Foundation.Point]'
                foreach ($pair in $st.Split(';')) {
                    $xy = $pair.Split(',')
                    if ($xy.Length -eq 2) {
                        $x = [double]::Parse($xy[0], [System.Globalization.CultureInfo]::InvariantCulture)
                        $y = [double]::Parse($xy[1], [System.Globalization.CultureInfo]::InvariantCulture)
                        $pts.Add((New-Object Windows.Foundation.Point($x, $y)))
                    }
                }
                if ($pts.Count -ge 2) {
                    $stroke = $builder.CreateStroke($pts)
                    $container.AddStroke($stroke)
                }
            }
            if ($container.GetStrokes().Count -eq 0) { [Console]::WriteLine('OK '); continue }
            $res = Await ($rec.RecognizeAsync($container, [Windows.UI.Input.Inking.InkRecognitionTarget]::All)) ([System.Collections.Generic.IReadOnlyList[Windows.UI.Input.Inking.InkRecognitionResult]])
            $words = @()
            foreach ($r in $res) {
                $cands = $r.GetTextCandidates()
                if ($cands.Count -gt 0) { $words += $cands[0] }
            }
            $joined = ($words -join ' ') -replace '[\r\n]', ' '
            [Console]::WriteLine('OK ' + $joined)
        } catch {
            [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' '))
        }
    }
} catch {
    [Console]::WriteLine('ERR ' + ($_.Exception.Message -replace '[\r\n]', ' '))
}
"#;

struct InkBridge {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    recognizer_name: String,
}

impl InkBridge {
    fn start() -> Result<Self, String> {
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("Missing ink stdin")?;
        let output = BufReader::new(child.stdout.take().ok_or("Missing ink stdout")?);
        let mut b = Self {
            child,
            input,
            output,
            recognizer_name: String::new(),
        };
        let mut line = String::new();
        b.output.read_line(&mut line).map_err(|e| e.to_string())?;
        let t = line.trim();
        if let Some(name) = t.strip_prefix("READY") {
            b.recognizer_name = name.trim().to_string();
            Ok(b)
        } else {
            Err(format!("Handwriting engine unavailable: {t}"))
        }
    }

    fn recognize(&mut self, encoded: &str) -> Result<String, String> {
        writeln!(self.input, "{encoded}")
            .and_then(|_| self.input.flush())
            .map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(|e| e.to_string())?;
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("OK ") {
            Ok(rest.trim().to_string())
        } else if t == "OK" {
            Ok(String::new())
        } else {
            Err(format!("Handwriting: {t}"))
        }
    }
}

impl Drop for InkBridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static INK: OnceLock<Mutex<Option<InkBridge>>> = OnceLock::new();

fn encode_strokes(strokes: &[Vec<Point>]) -> String {
    // Scale normalized 0..1 trackpad strokes to comfortable pixel dimensions (600 x 260)
    // so Microsoft's Ink recognizer accurately distinguishes letters, kerning, and word spaces.
    let mut parts = Vec::with_capacity(strokes.len());
    for s in strokes {
        if s.len() < 2 {
            continue;
        }
        let step = (s.len() / 80).max(1);
        let pts: Vec<String> = s
            .iter()
            .step_by(step)
            .map(|p| format!("{:.1},{:.1}", p.x * 640.0, p.y * 260.0))
            .collect();
        if pts.len() >= 2 {
            parts.push(pts.join(";"));
        }
    }
    parts.join("|")
}

pub fn recognize_strokes(strokes: &[Vec<Point>]) -> Result<String, String> {
    if strokes.is_empty() {
        return Ok(String::new());
    }
    let encoded = encode_strokes(strokes);
    if encoded.is_empty() {
        return Ok(String::new());
    }
    let slot = INK.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap();
    if guard.is_none() {
        *guard = Some(InkBridge::start()?);
    }
    let res = guard.as_mut().unwrap().recognize(&encoded);
    if res.is_err() {
        *guard = None;
    }
    res
}

pub fn recognizer_name() -> Option<String> {
    let slot = INK.get()?;
    slot.lock()
        .ok()
        .and_then(|g| g.as_ref().map(|b| b.recognizer_name.clone()))
}
